use super::*;
use ed25519_dalek::{Signer, SigningKey};
use std::{
    fmt::Write,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

const NOW: i64 = 12000;
const APPROVER: u8 = 1;
const SIGNER: u8 = 2;
const SUBMITTER: u8 = 3;
const OBSERVER: u8 = 4;
struct Ledger(PathBuf);
impl Drop for Ledger {
    fn drop(&mut self) {
        fs::remove_dir_all(self.0.parent().unwrap()).unwrap();
    }
}
fn hex(data: &[u8]) -> String {
    let mut text = String::new();
    for b in data {
        write!(text, "{b:02x}").unwrap();
    }
    text
}
fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}
fn public(n: u8) -> String {
    hex(&key(n).verifying_key().to_bytes())
}
fn policy() -> Policy {
    Policy {
        schema: 1,
        scope: Scope {
            principal: 42,
            operation: "vault_transfer".into(),
            chain: "11".repeat(32),
            program: "22".repeat(32),
            source: "33".repeat(32),
            asset: "44".repeat(32),
            destination: "55".repeat(32),
            artifact: "66".repeat(32),
            unit: "spl_raw".into(),
            policy_version: 1,
        },
        period_seconds: 60,
        limit: 60,
        fee_limit_lamports: 40,
        transfer_amount: 25,
        max_fee_lamports: 20,
        compute_units: 200000,
        approver: public(APPROVER),
        signer: public(SIGNER),
        submitter: public(SUBMITTER),
        observer: public(OBSERVER),
    }
}
fn intent(nonce: i64) -> Intent {
    Intent {
        schema: 1,
        scope: policy().scope,
        nonce,
        expires_at: NOW + 100,
        amount: 25,
        compute_units: 200000,
        fee_cap_lamports: 20,
    }
}
fn auth(id: &str, role: u8, action: Action) -> Command {
    let statement = Statement {
        id: id.into(),
        action,
    };
    let proof = hex(&key(role).sign(&statement.message().unwrap()).to_bytes());
    Command::Authorize { statement, proof }
}
fn wire() -> Wire {
    Wire {
        tx_signature: "77".repeat(64),
        wire_sha256: "88".repeat(32),
        last_valid_height: 100,
    }
}
fn receipt() -> Receipt {
    Receipt {
        tx_signature: wire().tx_signature,
        outcome: Outcome::Paid,
        finalized_slot: 42,
        vault_nonce: 1,
        amount: 25,
        fee_lamports: 15,
    }
}
fn settle(id: &str) -> Command {
    auth(id, OBSERVER, Action::Settle { receipt: receipt() })
}
fn dispatch(id: &str, attempt: u32) -> Command {
    auth(
        id,
        SUBMITTER,
        Action::Dispatch {
            wire_sha256: wire().wire_sha256,
            attempt,
        },
    )
}
fn absent(id: &str, attempt: u32, at: i64, nonce: i64, height: i64) -> Command {
    auth(
        id,
        OBSERVER,
        Action::Absent {
            tx_signature: wire().tx_signature,
            attempt,
            vault_nonce: nonce,
            block_height: height,
            observed_at: at,
        },
    )
}
fn uncertain(id: &str, attempt: u32) -> Command {
    Command::Uncertain {
        id: id.into(),
        attempt,
    }
}
fn proposed(i: Intent) -> Command {
    Command::Propose {
        intent: Box::new(i),
    }
}
fn reserve(id: &str) -> Command {
    Command::Reserve { id: id.into() }
}
fn init(p: Policy) -> Command {
    Command::Init {
        policy: Box::new(p),
    }
}
fn flow(id: &str) -> Vec<Command> {
    vec![
        proposed(intent(1)),
        Command::Validate { id: id.into() },
        reserve(id),
        auth(id, APPROVER, Action::Approve {}),
        auth(id, SIGNER, Action::Signed { wire: wire() }),
        dispatch(id, 1),
        uncertain(id, 1),
        absent(id, 1, NOW, 0, 99),
        dispatch(id, 2),
        uncertain(id, 2),
        settle(id),
    ]
}
fn first() -> String {
    intent(1).id(&policy()).unwrap()
}
impl Ledger {
    fn empty() -> Self {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qorva-m8-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir.join("host.sqlite"))
    }
    fn new() -> Self {
        let db = Self::empty();
        db.ok(init(policy()));
        db
    }
    fn at(&self, c: Command, t: i64) -> Result<Value> {
        transact(&self.0, c, || Ok(t))
    }
    fn ok(&self, c: Command) -> Value {
        self.at(c, NOW).unwrap()
    }
    fn deny(&self, c: Command) {
        assert!(matches!(self.at(c, NOW), Err(Error::Rejected(_))))
    }
    fn step(&self, n: usize) -> String {
        let id = first();
        for cmd in flow(&id).into_iter().take(n) {
            self.ok(cmd);
        }
        id
    }
    fn valid(&self, n: i64) -> String {
        let r = self.ok(proposed(intent(n)));
        let id = r["operation"]["id"].as_str().unwrap().to_owned();
        self.ok(Command::Validate { id: id.clone() });
        id
    }
    fn budget(&self) -> Value {
        self.ok(Command::Budget {})["budget"].clone()
    }
}

#[test]
fn complete_flow_and_every_duplicate_are_idempotent() {
    let db = Ledger::new();
    let id = first();
    for (n, c) in flow(&id).into_iter().enumerate() {
        let dup = decode(&serde_json::to_vec(&c).unwrap()).unwrap();
        let r = db.ok(c);
        assert_eq!(r["broadcast"], n == 5 || n == 8);
        let again = db.ok(dup);
        assert_eq!(again["changed"], false);
        assert_eq!(again["broadcast"], false);
        assert_eq!(r["operation"], again["operation"]);
    }
    assert_eq!(
        db.budget(),
        json!({"period":200,"reserved":0,"held_fees":0,"settled":25,"paid_fees":15,"available":35,"available_fees":25})
    );
    assert_eq!(
        db.ok(Command::History { id })["events"]
            .as_array()
            .unwrap()
            .len(),
        11
    );
    assert_eq!(db.ok(Command::Pending { after: 0 })["pending"], json!([]));
}
#[test]
fn scope_and_numeric_boundary_are_strict() {
    let db = Ledger::new();
    let original = serde_json::to_value(intent(1)).unwrap();
    for name in original["scope"].as_object().unwrap().keys() {
        let mut value = original.clone();
        let field = &mut value["scope"][name];
        *field = if field.is_number() {
            json!(9)
        } else {
            json!("99".repeat(32))
        };
        db.deny(proposed(serde_json::from_value(value).unwrap()));
    }
    for (k, v) in [
        ("amount", 0),
        ("amount", -1),
        ("amount", 26),
        ("nonce", 0),
        ("schema", 2),
        ("nonce", model::MAX + 1),
        ("compute_units", 1),
        ("fee_cap_lamports", 21),
        ("expires_at", NOW),
        ("expires_at", NOW + 86401),
    ] {
        let mut value = original.clone();
        value[k] = json!(v);
        db.deny(proposed(serde_json::from_value(value).unwrap()));
    }
    let data = serde_json::to_string(&proposed(intent(1))).unwrap();
    for field in [
        "1.0",
        "2.5e1",
        "\"25\"",
        "true",
        "null",
        "25,\"amount\":25",
        "25,\"extra\":1",
    ] {
        assert!(decode(
            data.replace("\"amount\":25", &format!("\"amount\":{field}"))
                .as_bytes()
        )
        .is_err());
    }
    assert!(decode(&vec![0; INPUT_LIMIT + 1]).is_err());
    assert!(decode(br#"{"command":"budget","unused":1}"#).is_err());
    assert!(propose(&db.0, br#"{"command":"budget"}"#).is_err());
    assert!(propose(&db.0, br#"{"command":"reserve","id":"1"}"#).is_err());
}
#[test]
fn policy_and_storage_fail_closed() {
    let db = Ledger::empty();
    assert!(db.at(Command::Budget {}, NOW).is_err());
    let mut p = policy();
    p.approver = p.submitter.clone();
    db.deny(init(p));
    let mut p = policy();
    p.signer = "00".repeat(32);
    db.deny(init(p));
    let mut p = policy();
    p.transfer_amount = 0;
    db.deny(init(p));
    db.ok(init(policy()));
    db.deny(init(policy()));
    assert!(db.at(Command::Budget {}, NOW - 1).is_err());
    assert!(transact(Path::new(":memory:"), init(policy()), || Ok(NOW)).is_err());
}
#[test]
fn spend_authority_is_separate_and_bound() {
    let db = Ledger::new();
    let id = db.step(2);
    db.deny(auth(&id, APPROVER, Action::Approve {}));
    db.ok(reserve(&id));
    db.deny(auth(&id, SUBMITTER, Action::Approve {}));
    db.deny(auth(&id, SIGNER, Action::Signed { wire: wire() }));
    let mut forged = auth(&id, APPROVER, Action::Approve {});
    if let Command::Authorize { statement, .. } = &mut forged {
        statement.action = Action::Cancel {};
    }
    db.deny(forged);
    db.ok(auth(&id, APPROVER, Action::Approve {}));
    db.deny(auth(&id, APPROVER, Action::Signed { wire: wire() }));
    db.ok(auth(&id, SIGNER, Action::Signed { wire: wire() }));
    db.deny(auth(
        &id,
        SIGNER,
        Action::Dispatch {
            wire_sha256: wire().wire_sha256,
            attempt: 1,
        },
    ));
    db.deny(auth(
        &id,
        SUBMITTER,
        Action::Dispatch {
            wire_sha256: "aa".repeat(32),
            attempt: 1,
        },
    ));
    db.deny(settle(&id));
    db.ok(dispatch(&id, 1));
    db.deny(auth(&id, SUBMITTER, Action::Settle { receipt: receipt() }));
    assert_eq!(db.budget()["reserved"], 25);
}
#[test]
fn concurrent_reservations_bound_aggregate_and_duplicate_requests() {
    let db = Ledger::new();
    let ids: Vec<_> = (1..=10).map(|n| db.valid(n)).collect();
    let results = thread::scope(|s| {
        let handles: Vec<_> = ids
            .iter()
            .cycle()
            .take(20)
            .map(|id| s.spawn(|| db.at(reserve(id), NOW)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        results
            .iter()
            .filter(|r| r.as_ref().is_ok_and(|r| r["changed"] == true))
            .count(),
        2
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(Error::Rejected("budget_exceeded"))))
            .count(),
        16
    );
    assert_eq!(db.budget()["reserved"], 50);
    assert_eq!(db.budget()["held_fees"], 40);
}
#[test]
fn fee_budget_alone_can_stop_new_reservations() {
    let db = Ledger::empty();
    let mut p = policy();
    p.limit = 1000;
    db.ok(init(p));
    for n in 1..=2 {
        db.ok(reserve(&db.valid(n)));
    }
    db.deny(reserve(&db.valid(3)));
    assert_eq!(db.budget()["available"], 950);
}
#[test]
fn competing_same_nonce_and_reused_signature_fail() {
    let db = Ledger::new();
    let id = db.step(5);
    let mut divergent = intent(1);
    divergent.expires_at += 1;
    let other = divergent.id(&policy()).unwrap();
    assert_ne!(other, id);
    db.ok(proposed(divergent));
    db.ok(Command::Validate { id: other.clone() });
    db.deny(reserve(&other));
    let second = db.valid(2);
    db.ok(reserve(&second));
    db.ok(auth(&second, APPROVER, Action::Approve {}));
    db.deny(auth(&second, SIGNER, Action::Signed { wire: wire() }));
}
#[test]
fn timeout_and_rollover_keep_holds_until_late_receipt() {
    let db = Ledger::new();
    let id = db.step(7);
    let late = NOW + 120;
    assert!(db.at(Command::Expire { id: id.clone() }, late).is_err());
    assert!(db.at(auth(&id, APPROVER, Action::Cancel {}), late).is_err());
    let r = db.at(Command::Budget {}, late).unwrap();
    assert_eq!(r["budget"]["available"], 35);
    assert_eq!(r["budget"]["available_fees"], 20);
    let final_row = db.at(settle(&id), late).unwrap();
    assert_eq!(final_row["budget"]["settled"], 0);
    assert_eq!(final_row["budget"]["available"], 60);
    let sql = Connection::open(&db.0).unwrap();
    let row: (i64, i64) = sql
        .query_row(
            "SELECT settled,paid_fees FROM budgets WHERE period=200",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(row, (25, 15));
}
#[test]
fn cancellation_and_expiry_release_only_unsent_holds() {
    for n in 1..=5 {
        let db = Ledger::new();
        let id = db.step(n);
        db.deny(Command::Expire { id: id.clone() });
        let expired = db
            .at(Command::Expire { id: id.clone() }, NOW + 100)
            .unwrap();
        assert_eq!(expired["operation"]["phase"], "failed");
        assert_eq!(expired["budget"]["available"], 60);
        assert!(db.at(dispatch(&id, 1), NOW + 100).is_err());
    }
    let db = Ledger::new();
    let id = db.step(5);
    db.ok(auth(&id, APPROVER, Action::Cancel {}));
    db.deny(dispatch(&id, 1));
    assert_eq!(db.budget()["reserved"], 0);
}
#[test]
fn retry_requires_fresh_absence_same_wire_and_unchanged_replay_state() {
    let db = Ledger::new();
    let id = db.step(7);
    db.deny(dispatch(&id, 2));
    for c in [
        absent(&id, 1, NOW, 1, 99),
        absent(&id, 1, NOW, 0, 101),
        absent(&id, 2, NOW, 0, 1),
        absent(&id, 1, NOW - 10, 0, 10),
        absent(&id, 1, NOW + 1, 0, 99),
    ] {
        db.deny(c);
    }
    db.ok(absent(&id, 1, NOW, 0, 100));
    assert!(db.at(dispatch(&id, 2), NOW + 10).is_err());
    db.at(absent(&id, 1, NOW + 11, 0, 100), NOW + 11).unwrap();
    db.at(dispatch(&id, 2), NOW + 11).unwrap();
    db.at(absent(&id, 2, NOW + 12, 0, 100), NOW + 12).unwrap();
    db.at(dispatch(&id, 3), NOW + 12).unwrap();
    assert!(db.at(absent(&id, 3, NOW + 12, 0, 100), NOW + 12).is_err());
    assert_eq!(
        db.at(settle(&id), NOW + 12).unwrap()["operation"]["phase"],
        "finalized"
    );
}
#[test]
fn conflicting_delayed_receipts_cannot_double_settle() {
    let db = Ledger::new();
    let id = db.step(7);
    for bad in [
        Receipt {
            amount: 24,
            ..receipt()
        },
        Receipt {
            vault_nonce: 2,
            ..receipt()
        },
        Receipt {
            fee_lamports: 21,
            ..receipt()
        },
        Receipt {
            fee_lamports: -1,
            ..receipt()
        },
        Receipt {
            tx_signature: "aa".repeat(64),
            ..receipt()
        },
        Receipt {
            finalized_slot: 0,
            ..receipt()
        },
    ] {
        db.deny(auth(&id, OBSERVER, Action::Settle { receipt: bad }));
    }
    assert_eq!(db.budget()["reserved"], 25);
    let failed = Receipt {
        outcome: Outcome::Rejected,
        amount: 0,
        vault_nonce: 0,
        ..receipt()
    };
    for _ in 0..2 {
        db.ok(auth(
            &id,
            OBSERVER,
            Action::Settle {
                receipt: failed.clone(),
            },
        ));
    }
    db.deny(settle(&id));
    assert_eq!(db.budget()["available"], 60);
    assert_eq!(db.budget()["paid_fees"], 15);
}

// Invoke the same test binary in a separate process. The crash hook is
// compiled out of both debug and release operator binaries.
#[test]
fn process_death_at_every_commit_boundary() {
    if let Some(path) = std::env::var_os("QORVA_CHILD_LEDGER") {
        let input = std::env::var("QORVA_CHILD_CMD").unwrap();
        let cmd = decode(input.as_bytes()).unwrap();
        transact(Path::new(&path), cmd, || Ok(NOW)).unwrap();
        panic!("crash point was missed");
    }
    let id = first();
    for failed in [false, true] {
        let mut steps = flow(&id);
        if failed {
            steps.truncate(7);
            steps.push(auth(
                &id,
                OBSERVER,
                Action::Settle {
                    receipt: Receipt {
                        outcome: Outcome::Rejected,
                        amount: 0,
                        vault_nonce: 0,
                        ..receipt()
                    },
                },
            ));
        }
        steps.insert(0, init(policy()));
        let db = Ledger::empty();
        for (n, c) in steps.into_iter().enumerate() {
            let input = serde_json::to_string(&c).unwrap();
            let run = |point: &str| {
                let result = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "tests::process_death_at_every_commit_boundary"])
                    .env("QORVA_CHILD_LEDGER", &db.0)
                    .env("QORVA_CHILD_CMD", &input)
                    .env("QORVA_TEST_CRASH", point)
                    .output()
                    .unwrap();
                assert_eq!(
                    result.status.code(),
                    Some(86),
                    "step {n} {point} {result:?}"
                );
            };
            let snapshot = || (db.ok(Command::Pending { after: 0 }), db.budget());
            let prior = (n > 0).then(snapshot);
            run("before_commit");
            if let Some(old) = prior {
                assert_eq!(old, snapshot());
            }
            run("after_commit");
            if n == 0 {
                db.deny(c);
                continue;
            }
            let replay = db.ok(c);
            assert_eq!(replay["changed"], false);
            assert_eq!(replay["broadcast"], false);
            assert_eq!(replay["operation"]["sequence"], n);
            let held = (3..if failed { 8 } else { 11 }).contains(&n);
            assert_eq!(replay["budget"]["reserved"], if held { 25 } else { 0 });
            assert_eq!(replay["budget"]["held_fees"], if held { 20 } else { 0 });
        }
        assert_eq!(db.budget()["paid_fees"], 15);
        assert_eq!(db.budget()["settled"], if failed { 0 } else { 25 });
        assert_eq!(db.ok(Command::Pending { after: 0 })["pending"], json!([]));
        let db = Connection::open(&db.0).unwrap();
        let check: String = db
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(check, "ok");
    }
}
#[test]
fn racing_settlement_and_retry_never_reopen_a_final_state() {
    let db = Ledger::new();
    let id = db.step(8);
    thread::scope(|s| {
        let retry = s.spawn(|| db.at(dispatch(&id, 2), NOW));
        let paid = s.spawn(|| db.ok(settle(&id)));
        let second = s.spawn(|| db.ok(settle(&id)));
        let result = retry.join().unwrap();
        assert!(result.is_ok() || matches!(result, Err(Error::Rejected("terminal"))));
        assert_ne!(
            paid.join().unwrap()["changed"],
            second.join().unwrap()["changed"]
        );
    });
    assert_eq!(db.budget()["settled"], 25);
    assert_eq!(db.budget()["paid_fees"], 15);
    assert_eq!(db.budget()["reserved"], 0);
    let final_row = db.ok(Command::Get { id });
    assert_eq!(final_row["operation"]["phase"], "finalized");
}

#[test]
fn scheduler_advances_only_local_work_and_recovers_lost_dispatch() {
    let db = Ledger::new();
    let id = db.step(1);
    let tick = || Command::Tick { id: id.clone() };
    let first = db.ok(tick());
    assert_eq!(first["changed"], true);
    assert_eq!(first["next"], "request_approval");
    assert_eq!(db.ok(tick())["changed"], false);
    db.ok(auth(&id, APPROVER, Action::Approve {}));
    assert_eq!(db.ok(tick())["next"], "request_signature");
    db.ok(auth(&id, SIGNER, Action::Signed { wire: wire() }));
    assert_eq!(db.ok(tick())["next"], "request_submission");
    db.ok(dispatch(&id, 1));
    let interrupted = db.ok(tick());
    assert_eq!(interrupted["next"], "reconcile");
    assert_eq!(interrupted["broadcast"], false);
    assert_eq!(interrupted["operation"]["phase"], "reconciliation_required");
    db.deny(absent(&id, 1, NOW - 1, 0, 90));
    db.ok(absent(&id, 1, NOW, 0, 90));
    assert_eq!(db.ok(tick())["next"], "request_retry");
    assert_eq!(db.at(tick(), NOW + 11).unwrap()["next"], "reconcile");
    assert_eq!(db.at(tick(), NOW + 120).unwrap()["budget"]["reserved"], 25);
    db.at(settle(&id), NOW + 120).unwrap();
    assert_eq!(db.at(tick(), NOW + 120).unwrap()["next"], "closed");
}
#[test]
fn scheduler_expires_unsubmitted_without_touching_another_operation() {
    let db = Ledger::new();
    let id = db.step(3);
    db.ok(reserve(&db.valid(2)));
    let row = db.at(Command::Tick { id }, NOW + 100).unwrap();
    assert_eq!(row["next"], "closed");
    assert_eq!(row["budget"]["reserved"], 25);
    assert_eq!(row["operation"]["phase"], "failed");
}

#[test]
fn replay_published_localnet_authorizations_in_an_empty_ledger() {
    let sample: Value =
        serde_json::from_str(include_str!("../../../docs/evidence/m8-localnet.json")).unwrap();
    replay_evidence(&sample);
    let current: Value =
        serde_json::from_str(include_str!("../../../docs/evidence/m9-localnet.json")).unwrap();
    replay_evidence(&current["vaults"]["agent"]);
}

fn replay_evidence(sample: &Value) {
    let db = Ledger::empty();
    let events = sample["events"].as_array().unwrap();
    let p: Policy = serde_json::from_value(sample["policy"].clone()).unwrap();
    assert_eq!(p.id().unwrap(), sample["policy_id"]);
    db.at(init(p), events[0]["at"].as_i64().unwrap()).unwrap();
    let mut permits = 0;
    for (position, event) in events.iter().enumerate() {
        let request = decode(&serde_json::to_vec(&event["request"]).unwrap()).unwrap();
        let row = db.at(request, event["at"].as_i64().unwrap()).unwrap();
        assert_eq!(row["operation"]["phase"], event["phase"]);
        assert_eq!(row["operation"]["sequence"], position + 1);
        assert_eq!(row["operation"]["id"], sample["operation"]["id"]);
        if row["broadcast"] == true {
            permits += 1;
        }
        if position + 1 == events.len() {
            assert_eq!(row["operation"], sample["operation"]);
            assert_eq!(row["budget"], sample["budget"]);
            assert_eq!(row["operation"]["phase"], "finalized");
        }
    }
    assert_eq!(permits, 2);
    assert_eq!(events.len(), 11);
    let audit = db
        .at(
            Command::Audit {},
            events.last().unwrap()["at"].as_i64().unwrap(),
        )
        .unwrap();
    assert_eq!(audit["events"], 11);
}

#[test]
fn reconciliation_never_reissues_permits_or_advances_clock() {
    let db = Ledger::new();
    let id = db.step(11);
    let report = db
        .at(decode(br#"{"command":"audit"}"#).unwrap(), NOW + 30)
        .unwrap();
    assert_eq!(report["events"], 11);
    assert_eq!(report["consistent"], true);
    assert!(report.get("broadcast").is_none());
    assert_eq!(db.ok(settle(&id))["changed"], false);
    assert_eq!(db.ok(Command::Audit {}), report);
}

#[test]
fn inconsistent_ledger_stops_dispatch_and_reservation() {
    for sql in [
        "UPDATE budgets SET reserved=0",
        "UPDATE budgets SET held_fees=9223372036854775807",
        "DELETE FROM signatures",
        "DELETE FROM nonces",
        "UPDATE operations SET closed=1",
        "UPDATE events SET phase='null' WHERE sequence=3",
        "UPDATE events SET at=0 WHERE sequence=2",
        "DELETE FROM events WHERE sequence=4",
        "UPDATE events SET request='{}' WHERE sequence=5",
    ] {
        let db = Ledger::new();
        let id = db.step(5);
        let other = db.valid(2);
        let conn = Connection::open(&db.0).unwrap();
        conn.execute_batch(sql).unwrap();
        for c in [
            Command::Audit {},
            Command::Budget {},
            dispatch(&id, 1),
            reserve(&other),
            Command::Tick { id: other.clone() },
        ] {
            assert!(db.at(c, NOW).is_err(), "{sql}");
        }
        assert_eq!(load(&conn, &id).unwrap().unwrap().attempt, 0);
    }
}

#[test]
fn expiry_is_rechecked_after_reconciliation() {
    let db = Ledger::new();
    let id = db.step(5);
    let mut readings = [NOW, NOW + 101].into_iter();
    assert!(transact(&db.0, dispatch(&id, 1), || Ok(readings.next().unwrap())).is_err());
    assert_eq!(db.ok(Command::Get { id })["operation"]["attempt"], 0);
}
