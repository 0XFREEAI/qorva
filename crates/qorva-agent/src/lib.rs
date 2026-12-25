//! Durable QORVA host. Only trusted operators can access the ledger.
//! A model is confined to a bounded intent proposal, never an operator command.
mod audit;
mod budget;
mod model;
mod transition;
use budget::Budget;
pub use model::{
    Action, Command, Intent, Operation, Outcome, Phase, Policy, Receipt, Scope, Statement, Wire,
};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Debug)]
pub enum Error {
    Rejected(&'static str),
    Storage(rusqlite::Error),
    Json(serde_json::Error),
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Storage(e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}
pub type Result<T> = std::result::Result<T, Error>;
fn ensure(ok: bool, code: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::Rejected(code))
    }
}

pub const INPUT_LIMIT: usize = 8192;
pub fn decode(bytes: &[u8]) -> Result<Command> {
    ensure(bytes.len() <= INPUT_LIMIT, "input_limit")?;
    let cmd: Command = serde_json::from_slice(bytes)?;
    ensure(
        serde_json::from_slice::<Value>(bytes)? == serde_json::to_value(&cmd)?,
        "noncanonical_fields",
    )?;
    Ok(cmd)
}
pub fn propose(path: &Path, bytes: &[u8]) -> Result<Value> {
    let request = decode(bytes)?;
    ensure(matches!(request, Command::Propose { .. }), "proposal_only")?;
    execute(path, request)
}

pub fn execute(path: &Path, request: Command) -> Result<Value> {
    transact(path, request, || {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Rejected("clock"))?;
        i64::try_from(now.as_secs()).map_err(|_| Error::Rejected("clock"))
    })
}

fn transact(
    path: &Path,
    request: Command,
    mut clock: impl FnMut() -> Result<i64>,
) -> Result<Value> {
    let init = matches!(request, Command::Init { .. });
    ensure(
        path != Path::new(":memory:") && !path.as_os_str().is_empty(),
        "persistent_path_required",
    )?;
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE;
    if init {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let mut db = Connection::open_with_flags(path, flags)?;
    db.busy_timeout(Duration::from_secs(10))?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;",
    )?;
    let mode: String = db.query_row(
        if init {
            "PRAGMA journal_mode=WAL"
        } else {
            "PRAGMA journal_mode"
        },
        [],
        |r| r.get(0),
    )?;
    ensure(mode == "wal", "wal_required")?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut now = clock()?;
    ensure((1..=model::MAX).contains(&now), "clock")?;
    let result = if let Command::Init { policy } = request {
        policy.check()?;
        let count: i64 = tx.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
        ensure(count == 0, "ledger_exists")?;
        tx.execute_batch(include_str!("schema.sql"))?;
        tx.execute(
            "INSERT INTO settings VALUES(1,?1,?2)",
            params![serde_json::to_string(&policy)?, now],
        )?;
        json!({"schema":1,"policy_id":policy.id()?})
    } else {
        let (config, last): (String, i64) = tx.query_row(
            "SELECT policy,clock FROM settings WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let p: Policy = serde_json::from_str(&config)?;
        p.check()?;
        ensure(now >= last, "clock_rollback")?;
        ensure(
            last > 0 && config == serde_json::to_string(&p)?,
            "ledger_settings",
        )?;
        if matches!(
            request,
            Command::Audit {}
                | Command::Budget {}
                | Command::Authorize { .. }
                | Command::Reserve { .. }
                | Command::Tick { .. }
        ) {
            let count = audit::reconcile(&tx, &p, last)?;
            // Replaying a long ledger can cross an expiry or accounting boundary.
            let checked_at = clock()?;
            ensure((now..=model::MAX).contains(&checked_at), "clock_rollback")?;
            now = checked_at;
            if matches!(request, Command::Audit {}) {
                return Ok(
                    json!({"schema":1,"policy_id":p.id()?,"events":count,"consistent":true}),
                );
            }
        }
        tx.execute("UPDATE settings SET clock=?1", [now])?;
        apply(&tx, &p, &request, now)?
    };
    #[cfg(test)]
    crash_point("before_commit");
    tx.commit()?;
    #[cfg(test)]
    crash_point("after_commit");
    Ok(result)
}

fn load(db: &Connection, id: &str) -> Result<Option<Operation>> {
    let body: Option<String> = db
        .query_row("SELECT body FROM operations WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(body.map(|s| serde_json::from_str(&s)).transpose()?)
}

fn apply(db: &Connection, p: &Policy, cmd: &Command, now: i64) -> Result<Value> {
    let period = now / p.period_seconds;
    let balance = Budget::read(db, p, period)?;
    let id = match cmd {
        Command::Propose { intent } => {
            intent.admit(p)?;
            intent.id(p)?
        }
        Command::Authorize { statement, proof } => {
            statement.verify(p, proof)?;
            statement.id.clone()
        }
        Command::Tick { id } => return tick(db, p, id, now),
        Command::Validate { id }
        | Command::Reserve { id }
        | Command::Expire { id }
        | Command::Get { id }
        | Command::History { id }
        | Command::Uncertain { id, .. } => id.clone(),
        Command::Budget {} => return Ok(json!({"schema":1,"budget":balance})),
        Command::Pending { after } => {
            ensure(*after >= 0, "cursor")?;
            let mut query=db.prepare("SELECT number,body FROM operations WHERE closed=0 AND number>?1 ORDER BY number LIMIT 32")?;
            let mut rows = query.query([after])?;
            let mut pending = Vec::new();
            while let Some(r) = rows.next()? {
                let op: Operation = serde_json::from_str(&r.get::<_, String>(1)?)?;
                pending.push(json!({"cursor":r.get::<_,i64>(0)?,"operation":op}));
            }
            return Ok(json!({"schema":1,"pending":pending}));
        }
        Command::Audit {} => return Err(Error::Rejected("audit_only")),
        Command::Init { .. } => return Err(Error::Rejected("init_only")),
    };
    model::bytes::<32>(&id)?;
    let prior = load(db, &id)?;
    let encoded = serde_json::to_string(cmd)?;
    let mut changed = false;
    let mut op = if let Some(mut existing) = prior {
        existing.intent.admit(p)?;
        ensure(
            existing.id == id && existing.intent.id(p)? == id,
            "ledger_binding",
        )?;
        if matches!(cmd, Command::History { .. }) {
            return history(db, &id);
        }
        if !matches!(cmd, Command::Get { .. }) {
            let seen: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM events WHERE id=?1 AND request=?2)",
                params![id, encoded],
                |r| r.get(0),
            )?;
            if !seen {
                ensure(!existing.phase.terminal(), "terminal")?;
                existing.advance(db, cmd, &balance, now)?;
                changed = true;
            }
        }
        existing
    } else if let Command::Propose { intent } = cmd {
        ensure(
            intent.expires_at > now && intent.expires_at <= now + 86400,
            "expiry",
        )?;
        changed = true;
        Operation {
            id: id.clone(),
            intent: *intent.clone(),
            phase: Phase::Proposed,
            period: None,
            attempt: 0,
            submitted_at: None,
            wire: None,
            retry_until: None,
            receipt: None,
            sequence: 0,
        }
    } else {
        return Err(Error::Rejected("unknown_id"));
    };

    if changed {
        op.sequence += 1;
        db.execute(
            "INSERT INTO operations(id,body,closed) VALUES(?1,?2,?3)
          ON CONFLICT(id) DO UPDATE SET body=excluded.body,closed=excluded.closed",
            params![id, serde_json::to_string(&op)?, op.phase.terminal()],
        )?;
        db.execute(
            "INSERT INTO events VALUES(?1,?2,?3,?4,?5)",
            params![
                id,
                op.sequence,
                now,
                encoded,
                serde_json::to_string(&op.phase)?
            ],
        )?;
    }
    let broadcast = changed && op.phase == Phase::Submitted;
    Ok(
        json!({"schema":1,"changed":changed,"broadcast":broadcast,"operation":op,"budget":Budget::read(db,p,period)?}),
    )
}

// A trusted scheduler drives one operation, bounded to two local transitions.
// Never sign or access the network while holding a database transaction.
fn tick(db: &Connection, p: &Policy, id: &str, now: i64) -> Result<Value> {
    use Phase::*;
    let id = id.to_owned();
    let mut op = load(db, &id)?.ok_or(Error::Rejected("unknown_id"))?;
    let start = op.sequence;
    let mut next = "closed";
    for _ in 0..=2 {
        let cmd = match op.phase {
            Finalized | Failed => break,
            _ if op.intent.expires_at <= now && op.attempt == 0 => {
                Command::Expire { id: id.clone() }
            }
            Proposed => Command::Validate { id: id.clone() },
            Validated => Command::Reserve { id: id.clone() },
            Submitted => Command::Uncertain {
                id: id.clone(),
                attempt: op.attempt,
            },
            phase => {
                next = match phase {
                    Reserved => "request_approval",
                    Approved => "request_signature",
                    Signed => "request_submission",
                    RetryReady
                        if now < op.intent.expires_at
                            && op.retry_until.is_some_and(|t| now < t) =>
                    {
                        "request_retry"
                    }
                    _ => "reconcile",
                };
                break;
            }
        };
        apply(db, p, &cmd, now)?;
        op = load(db, &id)?.ok_or(Error::Rejected("unknown_id"))?;
    }
    let mut out = apply(db, p, &Command::Get { id }, now)?;
    out["changed"] = json!(op.sequence != start);
    out["next"] = json!(next);
    Ok(out)
}

fn history(db: &Connection, id: &str) -> Result<Value> {
    let mut query = db.prepare(
        "SELECT sequence,at,request,phase FROM events WHERE id=?1 ORDER BY sequence DESC LIMIT 64",
    )?;
    let mut rows = query.query([id])?;
    let mut events = Vec::new();
    while let Some(r) = rows.next()? {
        let request: Value = serde_json::from_str(&r.get::<_, String>(2)?)?;
        let phase: Phase = serde_json::from_str(&r.get::<_, String>(3)?)?;
        events.push(json!({"sequence":r.get::<_,i64>(0)?,"at":r.get::<_,i64>(1)?,"request":request,"phase":phase}));
    }
    Ok(json!({"schema":1,"id":id,"events":events}))
}

#[cfg(test)]
fn crash_point(point: &str) {
    if std::env::var("QORVA_TEST_CRASH").as_deref() == Ok(point) {
        std::process::exit(86)
    }
}
#[cfg(test)]
mod tests;
