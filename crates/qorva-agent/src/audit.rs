//! Verify projections against ordered event replay while holding the same writer lock.
//! This detects inconsistent storage. It cannot identify a consistent snapshot rollback.
use super::{apply, decode, ensure, Command, Connection, Policy, Result};

pub(super) fn reconcile(db: &Connection, p: &Policy, last: i64) -> Result<u64> {
    let shadow = Connection::open_in_memory()?;
    shadow.execute_batch(include_str!("schema.sql"))?;
    let mut query = db.prepare("SELECT at,request FROM events ORDER BY rowid")?;
    let mut rows = query.query([])?;
    let mut previous = 1;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let at: i64 = row.get(0)?;
        ensure((previous..=last).contains(&at), "ledger_clock")?;
        let cmd = decode(
            row.get_ref(1)?
                .as_bytes()
                .map_err(|_| super::Error::Rejected("ledger_request"))?,
        )?;
        ensure(
            matches!(
                cmd,
                Command::Propose { .. }
                    | Command::Validate { .. }
                    | Command::Reserve { .. }
                    | Command::Expire { .. }
                    | Command::Uncertain { .. }
                    | Command::Authorize { .. }
            ),
            "ledger_request",
        )?;
        // No transport or signer exists in apply. Discard every replayed permit.
        ensure(
            apply(&shadow, p, &cmd, at)?["changed"] == true,
            "ledger_event",
        )?;
        previous = at;
        count += 1;
    }
    for sql in [
        "SELECT id,sequence,at,request,phase FROM events ORDER BY rowid",
        "SELECT number,id,body,closed FROM operations ORDER BY number",
        "SELECT nonce,id FROM nonces ORDER BY nonce",
        "SELECT signature,id FROM signatures ORDER BY signature",
        "SELECT period,reserved,settled,held_fees,paid_fees FROM budgets ORDER BY period",
    ] {
        let mut stored = db.prepare(sql)?;
        let mut expected = shadow.prepare(sql)?;
        let columns = expected.column_count();
        let mut left = stored.query([])?;
        let mut right = expected.query([])?;
        while let Some(a) = left.next()? {
            let b = right
                .next()?
                .ok_or(super::Error::Rejected("ledger_extra_row"))?;
            for i in 0..columns {
                ensure(a.get_ref(i)? == b.get_ref(i)?, "ledger_mismatch")?;
            }
        }
        ensure(right.next()?.is_none(), "ledger_missing_row")?;
    }
    Ok(count)
}
