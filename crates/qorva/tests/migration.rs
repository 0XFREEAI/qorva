use qorva::{
    compile,
    migration::{compare, ManagedVault},
    policy::{verify, Review, Status},
    vault::Balances,
    Diagnostic, Program,
};
use serde_json::{json, Value};
const SRC: &str = include_str!("../../../examples/guarded.qorva");
const ONE: &[u8] = include_bytes!("../../../examples/treasury.json");
const TWO: &[u8] = include_bytes!("../../../examples/treasury-v2.json");
const EXPANDED: &[u8] = include_bytes!("../../../conformance/expanded-v2.json");
const GOV: &[&str] = &["guardian", "backup"];

fn pair(p: &Program) -> (Review<'_>, Review<'_>) {
    (verify(p, ONE).unwrap(), verify(p, TWO).unwrap())
}
fn open<'a>(r: &'a Review<'a>) -> ManagedVault<'a> {
    ManagedVault::open("vault-7", r, GOV, true).unwrap()
}
fn edit<'a>(p: &'a Program, bytes: &[u8], path: &str, value: Value) -> Review<'a> {
    let mut m: Value = serde_json::from_slice(bytes).unwrap();
    *m.pointer_mut(path).unwrap() = value;
    verify(p, m.to_string().as_bytes()).unwrap()
}
fn rejected<T>(result: Result<T, Diagnostic>, code: &str) {
    match result {
        Ok(_) => panic!("expected {code}"),
        Err(d) => assert_eq!(d.code, code, "{d:?}"),
    }
}

#[test]
fn migrate_used_vault_preserves_all_assets_events_and_remaining_allowance() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let mut v = open(&a);
    let old = v.issue_transfer();
    v.transfer(v.issue_transfer(), &["owner", "guardian"])
        .unwrap();
    let before = v.snapshot();
    let events = v.events().to_vec();
    let plan = v.propose(&b, 80).unwrap();
    assert_eq!(plan.intent().before, before);
    let approval = v.approve(&plan, &["backup", "guardian"]).unwrap();
    assert_eq!(v.snapshot(), before);
    v.advance_to(79).unwrap();
    let receipt = v.execute(&plan, &approval).unwrap();
    let after = v.snapshot();
    assert_eq!(receipt.after, after);
    assert_eq!(receipt.executed_at, 79);
    assert_eq!(receipt.commitment, plan.commitment());
    assert_eq!(
        after.balances,
        Balances {
            source: 75,
            destination: 25,
            remaining: 35
        }
    );
    assert_eq!(before.balances, after.balances);
    assert_eq!(before.events_sha256, after.events_sha256);
    assert_eq!(events, v.events());
    assert_eq!(
        (after.epoch, after.last_nonce, after.policy.version),
        (1, 1, 2)
    );
    assert_eq!(after.artifact, plan.intent().target);
    rejected(v.transfer(old, GOV), "R_POLICY");
    rejected(v.transfer(v.issue_transfer(), &["owner"]), "R_GUARD");
    assert_eq!(v.snapshot(), after);
    let paid = v.transfer(v.issue_transfer(), GOV).unwrap();
    assert_eq!(paid.balances.remaining, 10);
    assert_eq!(v.events()[0].version, 1);
    assert_eq!((v.events()[1].version, v.events()[1].epoch), (2, 1));
    rejected(v.transfer(v.issue_transfer(), GOV), "R_BUDGET");
    assert_eq!(v.snapshot().balances.total(), 100);
}

#[test]
fn exact_versions_replay_and_competing_proposals() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let c = edit(&p, TWO, "/vault/version", json!(3));
    let alternative = edit(&p, TWO, "/initial/grant_limit", json!(29));
    let mut v = open(&a);
    rejected(v.propose(&a, 80), "E_VERSION");
    rejected(v.propose(&c, 80), "E_VERSION");
    let plan = v.propose(&b, 80).unwrap();
    let competitor = v.propose(&alternative, 80).unwrap();
    let first = v.approve(&plan, GOV).unwrap();
    let second = v.approve(&competitor, GOV).unwrap();
    rejected(v.execute(&plan, &second), "E_APPROVAL");
    v.execute(&plan, &first).unwrap();
    let after = v.snapshot();
    rejected(v.execute(&plan, &first), "E_NONCE");
    rejected(v.execute(&competitor, &second), "E_NONCE");
    rejected(v.approve(&plan, GOV), "E_NONCE");
    rejected(v.propose(&a, 80), "E_VERSION");
    assert_eq!(v.snapshot(), after);
    let next = v.propose(&c, 80).unwrap();
    rejected(v.execute(&next, &first), "E_APPROVAL");
    let approval = v.approve(&next, GOV).unwrap();
    v.execute(&next, &approval).unwrap();
    assert_eq!(v.snapshot().last_nonce, 2);
    assert_eq!(v.snapshot().policy.version, 3);
}

#[test]
fn same_label_same_inputs_cannot_share_live_authority() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let mut v = open(&a);
    let other = open(&a);
    let plan = v.propose(&b, 80).unwrap();
    let foreign = other.propose(&b, 80).unwrap();
    assert_eq!(plan.commitment(), foreign.commitment());
    let approval = other.approve(&foreign, GOV).unwrap();
    rejected(v.execute(&foreign, &approval), "E_INSTANCE");
    rejected(v.approve(&foreign, GOV), "E_INSTANCE");
    rejected(v.execute(&plan, &approval), "E_APPROVAL");
    assert_eq!(v.snapshot(), other.snapshot());
}

#[test]
fn exact_artifact_and_expiry_bindings_survive_semantically_equivalent_substitution() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let q = compile(&format!("{SRC}\n// reviewed separately")).unwrap();
    let other_program = verify(&q, TWO).unwrap();
    let other_policy = verify(&p, &[TWO, b" "].concat()).unwrap();
    let mut v = open(&a);
    let plan = v.propose(&b, 80).unwrap();
    let approval = v.approve(&plan, GOV).unwrap();
    for replacement in [
        v.propose(&other_program, 80).unwrap(),
        v.propose(&other_policy, 80).unwrap(),
        v.propose(&b, 81).unwrap(),
    ] {
        assert_ne!(replacement.commitment(), plan.commitment());
        rejected(v.execute(&replacement, &approval), "E_APPROVAL");
    }
    assert_eq!(v.snapshot(), plan.intent().before);
}

#[test]
fn deadline_is_exclusive_and_clock_cannot_roll_back() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let mut v = open(&a);
    for deadline in [0, 49, 50, 101, u64::MAX] {
        rejected(v.propose(&b, deadline), "E_EXPIRED");
    }
    let plan = v.propose(&b, 100).unwrap();
    let approval = v.approve(&plan, GOV).unwrap();
    v.advance_to(100).unwrap();
    rejected(v.advance_to(99), "E_CLOCK");
    rejected(v.approve(&plan, GOV), "E_EXPIRED");
    rejected(v.execute(&plan, &approval), "E_EXPIRED");
    assert_eq!(v.snapshot(), plan.intent().before);
}

#[test]
fn pending_then_settled_obligation_still_invalidates_old_consent() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let mut v = open(&a);
    let plan = v.propose(&b, 80).unwrap();
    let approval = v.approve(&plan, GOV).unwrap();
    v.obligation(7, true).unwrap();
    rejected(v.obligation(7, true), "E_OBLIGATION");
    rejected(v.obligation(8, false), "E_OBLIGATION");
    rejected(v.propose(&b, 80), "E_PENDING");
    rejected(v.execute(&plan, &approval), "E_PENDING");
    v.obligation(7, false).unwrap();
    rejected(v.execute(&plan, &approval), "E_STALE");
    let fresh = v.propose(&b, 80).unwrap();
    rejected(v.execute(&fresh, &approval), "E_APPROVAL");
    assert_eq!(v.snapshot().last_nonce, 0);
}

#[test]
fn payment_after_approval_invalidates_snapshot_without_undoing_payment() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let mut v = open(&a);
    let plan = v.propose(&b, 80).unwrap();
    let approval = v.approve(&plan, GOV).unwrap();
    v.transfer(v.issue_transfer(), GOV).unwrap();
    let paid = v.snapshot();
    rejected(v.approve(&plan, GOV), "E_STALE");
    rejected(v.execute(&plan, &approval), "E_STALE");
    let fresh = v.propose(&b, 80).unwrap();
    rejected(v.execute(&fresh, &approval), "E_APPROVAL");
    assert_eq!(paid, v.snapshot());
}

#[test]
fn untrusted_duplicate_or_revoked_governors_never_approve() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    rejected(ManagedVault::open("test", &a, GOV, false), "E_ADMISSION");
    for members in [vec!["owner", "guardian"], vec!["guardian"], vec![]] {
        rejected(
            ManagedVault::open("test", &a, &members, true),
            "E_GOVERNANCE",
        );
    }
    for principal in [42, 44] {
        let aliased = edit(&p, ONE, "/domains/1/principal", json!(principal));
        rejected(
            ManagedVault::open("test", &aliased, GOV, true),
            "E_GOVERNANCE",
        );
    }
    let mut v = open(&a);
    let plan = v.propose(&b, 80).unwrap();
    for (votes, code) in [
        (vec!["owner", "guardian"], "E_GOVERNANCE"),
        (vec!["backup"], "E_GOVERNANCE"),
        (vec!["guardian", "backup", "owner"], "E_GOVERNANCE"),
        (vec!["guardian", "guardian"], "E_VOTE"),
        (vec!["guardian", "none"], "E_POLICY"),
    ] {
        rejected(v.approve(&plan, &votes), code);
    }
    let approval = v.approve(&plan, GOV).unwrap();
    v.revoke("guardian").unwrap();
    rejected(v.approve(&plan, GOV), "E_REVOKED");
    rejected(v.propose(&b, 80), "E_REVOKED");
    rejected(v.execute(&plan, &approval), "E_REVOKED");
    rejected(v.transfer(v.issue_transfer(), GOV), "E_REVOKED");
    assert_eq!(v.snapshot().last_nonce, 0);
}

#[test]
fn revoked_payment_domain_is_not_restored_by_migration() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let mut v = open(&a);
    v.revoke("owner").unwrap();
    let plan = v.propose(&b, 80).unwrap();
    let approval = v.approve(&plan, GOV).unwrap();
    v.execute(&plan, &approval).unwrap();
    assert_eq!(v.snapshot().revoked, 1);
    rejected(
        v.transfer(v.issue_transfer(), &["owner", "backup"]),
        "E_REVOKED",
    );
    v.transfer(v.issue_transfer(), GOV).unwrap();
}

#[test]
fn cancellation_before_publication_does_not_consume_nonce_or_revoke_grants() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let mut v = open(&a);
    let grant = v.issue_transfer();
    let plan = v.propose(&b, 80).unwrap();
    let approval = v.approve(&plan, GOV).unwrap();
    rejected(
        v.execute_with_cancel(&plan, &approval, || true),
        "R_CANCELLED",
    );
    assert_eq!(v.snapshot(), plan.intent().before);
    v.transfer(grant, GOV).unwrap();
    let plan = v.propose(&b, 80).unwrap();
    let approval = v.approve(&plan, GOV).unwrap();
    rejected(
        v.execute_with_cancel(&plan, &approval, || true),
        "R_CANCELLED",
    );
    v.execute(&plan, &approval).unwrap();
    assert_eq!(v.snapshot().last_nonce, 1);
}

#[test]
fn individually_passing_target_can_expand_power() {
    let p = compile(SRC).unwrap();
    let (a, b) = pair(&p);
    let expanded = verify(&p, EXPANDED).unwrap();
    assert!(a.passed() && b.passed() && expanded.passed());
    let narrow = compare(&a, &b);
    assert_eq!(narrow.status, Status::Checked);
    assert_eq!(narrow.masks_checked, 8);
    assert_eq!(narrow.narrowed.len(), 4);
    assert!(narrow.expanded.is_empty());
    let d = compare(&a, &expanded);
    assert_eq!(d.status, Status::Violated);
    assert_eq!(d.masks_checked, 8);
    assert_eq!(d.expanded.len(), 2);
    assert_eq!(d.expanded[0]["votes"], json!(["guardian"]));
    assert_eq!(d.expanded[1]["votes"], json!(["backup"]));
    let v = open(&a);
    rejected(v.propose(&expanded, 80), "E_EXPANSION");
    for r in [
        edit(&p, TWO, "/initial/grant_limit", json!(41)),
        edit(&p, TWO, "/initial/expires_at", json!(101)),
    ] {
        rejected(v.propose(&r, 80), "E_EXPANSION");
    }
}

#[test]
fn incompatible_state_trust_program_and_review_fail_closed() {
    let p = compile(SRC).unwrap();
    let (a, _) = pair(&p);
    let v = open(&a);
    let before = v.snapshot();
    for (path, value) in [
        ("/vault/principal", json!(99)),
        ("/vault/domain", json!(11)),
        ("/domains/0/principal", json!(99)),
        ("/initial/source", json!(200)),
        ("/initial/destination", json!(50)),
        ("/initial/slot", json!(49)),
        ("/scenarios/2/decisions/0/state", json!("trusted")),
        ("/state_bound", json!(20)),
    ] {
        let target = edit(&p, TWO, path, value);
        assert!(target.passed(), "{path}");
        rejected(v.propose(&target, 80), "E_IDENTITY");
    }
    for path in ["/vault/asset", "/vault/source", "/vault/destination"] {
        let target = edit(&p, TWO, path, json!(99));
        assert!(compare(&a, &target).blockers.contains(&"E_IDENTITY"));
        rejected(v.propose(&target, 80), "E_REVIEW");
    }
    let bad = edit(&p, TWO, "/state_bound", json!(1));
    rejected(v.propose(&bad, 80), "E_REVIEW");
    for budget in [50, 61] {
        rejected(
            v.propose(&edit(&p, TWO, "/vault/budget", json!(budget)), 80),
            "E_BUDGET",
        );
    }
    let q = compile(&SRC.replace("7, 25", "7, 26")).unwrap();
    let changed = verify(&q, TWO).unwrap();
    assert!(changed.passed());
    assert_eq!(compare(&a, &changed).status, Status::Unknown);
    rejected(v.propose(&changed, 80), "E_PROGRAM");
    assert_eq!(v.snapshot(), before);
}

#[test]
fn preservation_across_amounts_and_nonzero_genesis_destinations() {
    for amount in [1, 2, 5, 13, 24, 25, 29, 30] {
        let p = compile(&SRC.replace("7, 25", &format!("7, {amount}"))).unwrap();
        for destination in [0, 10, 1000, i64::MAX - 60] {
            let a = edit(&p, ONE, "/initial/destination", json!(destination));
            let b = edit(&p, TWO, "/initial/destination", json!(destination));
            let mut v = open(&a);
            for _ in 0..(60 / amount).min(4) {
                v.transfer(v.issue_transfer(), GOV).unwrap();
            }
            let before = v.snapshot();
            let plan = v.propose(&b, 80).unwrap();
            let approval = v.approve(&plan, GOV).unwrap();
            let receipt = v.execute(&plan, &approval).unwrap();
            assert_eq!(receipt.after.balances, before.balances);
            assert_eq!(
                receipt.after.balances.total(),
                100 + i128::from(destination)
            );
            assert_eq!(receipt.after.events_sha256, before.events_sha256);
        }
    }
}

#[test]
fn independent_review_failure_does_not_hide_a_known_guard_expansion() {
    let p = compile(SRC).unwrap();
    let (a, _) = pair(&p);
    let weakened = edit(&p, ONE, "/rules/1/threshold", json!(1));
    let d = compare(&a, &weakened);
    assert!(d.blockers.contains(&"E_REVIEW"));
    assert!(d.blockers.contains(&"E_VERSION"));
    assert!(d.blockers.contains(&"E_EXPANSION"));
    assert_eq!(d.expanded.len(), 3);
    let changed = compile(&SRC.replace("treasury, quorum", "treasury, participant")).unwrap();
    let r = verify(&changed, TWO).unwrap();
    let incompatible = compare(&a, &r);
    assert_eq!(incompatible.status, Status::Unknown);
    assert!(incompatible.blockers.contains(&"E_PROGRAM"));
    assert_eq!(incompatible.function_changes[0]["name"], "pay");
    assert_eq!(
        incompatible.function_changes[0]["before"]["guard"]["rule"],
        "quorum"
    );
    assert_eq!(
        incompatible.function_changes[0]["after"]["guard"]["rule"],
        "participant"
    );
}

#[test]
fn version_cannot_wrap_and_smaller_grant_deadline_is_enforced() {
    let p = compile(SRC).unwrap();
    let (a, _) = pair(&p);
    let max = edit(&p, ONE, "/vault/version", json!(u64::MAX));
    let v = open(&max);
    rejected(v.propose(&a, 99), "E_VERSION");
    let short = edit(&p, TWO, "/initial/expires_at", json!(70));
    let mut v = open(&a);
    rejected(v.propose(&short, 71), "E_EXPIRED");
    let plan = v.propose(&short, 70).unwrap();
    let approval = v.approve(&plan, GOV).unwrap();
    v.execute(&plan, &approval).unwrap();
    v.advance_to(70).unwrap();
    rejected(v.transfer(v.issue_transfer(), GOV), "R_EXPIRED");
}
