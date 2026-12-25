use qorva::{
    compile,
    policy::{verify, Finding, Review, Status::*},
    run,
    vault::{Context, Operation, Policy, Vault},
    Limits,
};
use serde_json::{json, Value};

const SOURCE: &str = include_str!("../../../examples/guarded.qorva");
const POLICY: &[u8] = include_bytes!("../../../examples/treasury.json");
const WEAK: &[u8] = include_bytes!("../../../conformance/weak_quorum.json");
const MISSING: &str = include_str!("../../../conformance/missing_guard.qorva");

fn model() -> Value {
    serde_json::from_slice(POLICY).unwrap()
}
fn property<'a>(r: &'a Review<'_>, scenario: &str, name: &str) -> &'a Finding {
    r.findings()
        .iter()
        .find(|f| f.scenario.as_deref() == Some(scenario) && f.property == name)
        .unwrap()
}
fn assert_invalid(bytes: &[u8], code: &str) {
    let p = compile(SOURCE).unwrap();
    let Err(d) = verify(&p, bytes) else {
        panic!("malformed input accepted")
    };
    assert_eq!(d.code, code);
}

#[test]
fn covered_program_requires_both_host_admission_and_real_votes() {
    let p = compile(SOURCE).unwrap();
    let r = verify(&p, POLICY).unwrap();
    assert!(r.passed());
    assert_eq!(r.findings().len(), 8);
    assert_eq!(r.findings()[1].property, "revocation");
    let receipt = r.simulate(&["guardian", "backup"], true).unwrap();
    assert_eq!(receipt.balances.destination, 25);
    assert_eq!(receipt.event.unwrap().amount, 25);
    for (votes, host, code) in [
        (vec!["owner", "guardian"], false, "E_ADMISSION"),
        (vec![], true, "R_GUARD"),
        (vec!["owner"], true, "R_GUARD"),
        (vec!["owner", "owner"], true, "E_VOTE"),
        (vec!["owner", "typo"], true, "E_POLICY"),
    ] {
        assert_eq!(r.simulate(&votes, host).unwrap_err().code, code);
    }
    assert_eq!(
        property(&r, "owner_offline", "availability").trace[1]["domain"],
        "guardian"
    );
    assert_eq!(property(&r, "owner_controlled", "integrity").explored, 2);
}

#[test]
fn legacy_apis_cannot_bypass_function_guards() {
    let p = compile(SOURCE).unwrap();
    let spec: Policy = serde_json::from_value(model()["vault"].clone()).unwrap();
    let mut v = Vault::new(spec, 100, 0).unwrap();
    let g = v.issue(Operation::Transfer, 40, 100);
    let d = v
        .execute(
            &p,
            g,
            Context {
                principal: 42,
                slot: 50,
            },
            Limits::default(),
        )
        .unwrap_err();
    assert_eq!(d.code, "R_AUTH_REQUIRED");
    assert_eq!(v.balances().source, 100);
    assert!(v.events().is_empty());
    let p = compile("module t fn main()->Int guard(treasury,participant){42}").unwrap();
    assert_eq!(
        run(&p, Limits::default()).unwrap_err().code,
        "R_AUTH_REQUIRED"
    );
    assert_eq!(
        verify(&p, POLICY).unwrap().findings()[0].status,
        Unsupported
    );
}

#[test]
fn inventory_binds_entry_helper_and_static_operation_spans() {
    let p = compile(SOURCE).unwrap();
    let r = verify(&p, POLICY).unwrap();
    let abi = r.abi();
    assert_eq!(abi["functions"][0]["guard"]["rule"], "quorum");
    assert_eq!(
        abi["functions"][1]["inferred_effects"],
        json!(["read", "write", "move", "spend"])
    );
    let ops = abi["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 4);
    for kind in ["entry", "guarded_call", "withdraw", "deposit"] {
        let op = ops.iter().find(|o| o["kind"] == kind).unwrap();
        let start = op["span"]["start"].as_u64().unwrap() as usize;
        let end = op["span"]["end"].as_u64().unwrap() as usize;
        if kind == "withdraw" || kind == "deposit" {
            assert!(SOURCE[start..end].starts_with(kind));
            assert_eq!(op["function"], 0);
        }
    }
    assert!(abi["qir"].is_null());
}

#[test]
fn missing_helper_entry_and_dead_operation_fail_coverage() {
    for (source, count) in [
        (MISSING.to_string(), 2),
        (SOURCE.replace("guard(treasury, participant)", ""), 1),
        (include_str!("../../../examples/vault.qorva").to_string(), 3),
        (
            format!("{SOURCE} fn dead(a:Asset)->Int effects(read,write,move){{deposit(a,2)}}"),
            1,
        ),
    ] {
        let p = compile(&source).unwrap();
        let r = verify(&p, POLICY).unwrap();
        assert!(!r.passed());
        let f = &r.findings()[0];
        assert_eq!(f.status, Violated);
        assert_eq!(f.trace.as_array().unwrap().len(), count);
        assert_eq!(f.trace[0]["code"], "missing_guard");
        assert!(r.findings()[1..].iter().all(|f| f.status == Unknown));
        assert_eq!(
            r.simulate(&["owner", "guardian"], true).unwrap_err().code,
            "E_ADMISSION"
        );
    }
}

#[test]
fn unresolved_names_and_absent_transitions_are_inconclusive() {
    for s in [
        SOURCE.replace("quorum", "undefined"),
        SOURCE.replace("treasury", "other"),
        "module t fn main(c:Cap)->Result guard(treasury,quorum){ok(25)}".to_owned(),
    ] {
        let p = compile(&s).unwrap();
        let r = verify(&p, POLICY).unwrap();
        assert_eq!(r.findings()[0].status, Unknown);
        assert!(!r.passed());
    }
}

#[test]
fn shortest_counterexample_is_a_real_committed_transfer_and_replays() {
    let p = compile(SOURCE).unwrap();
    let r = verify(&p, WEAK).unwrap();
    let f = property(&r, "owner_controlled", "integrity");
    assert_eq!(f.status, Violated);
    assert_eq!(f.explored, 2);
    assert_eq!(f.trace.as_array().unwrap().len(), 3);
    assert_eq!(f.trace[1]["domain"], "owner");
    assert_eq!(f.trace[2]["receipt"]["event"]["amount"], 25);
    assert_eq!(f.trace[2]["receipt"]["balances"]["source"], 75);
    assert_eq!(
        r.simulate(&["owner", "guardian"], true).unwrap_err().code,
        "E_ADMISSION"
    );
    let p2 = compile(SOURCE).unwrap();
    let again = verify(&p2, WEAK).unwrap();
    again.replay(&r.report()).unwrap();
    assert_eq!(again.report(), r.report());
}

#[test]
fn changing_executed_behavior_changes_the_result_without_changing_policy() {
    for (s, code) in [
        (
            SOURCE.replace("ok(deposit(funds, 2))", "deposit(funds,2) err(91)"),
            "G_ERR",
        ),
        (SOURCE.replace("funds, 2", "funds, 3"), "R_DESTINATION"),
        (SOURCE.replace("7, 25", "7, 41"), "R_AMOUNT"),
        (
            SOURCE.replace("ok(deposit(funds, 2))", "deposit(funds,2) ok(1/0)"),
            "R_ZERO",
        ),
    ] {
        let p = compile(&s).unwrap();
        let r = verify(&p, WEAK).unwrap();
        assert_eq!(
            property(&r, "owner_controlled", "integrity").status,
            Checked
        );
        let f = property(&r, "normal", "availability");
        assert_eq!(f.status, Violated);
        assert_eq!(f.explored, 8);
        assert_eq!(f.trace[4]["code"], code);
    }
    let p = compile(&SOURCE.replace("    pay(c)", "    if false {return pay(c)} ok(25)")).unwrap();
    let r = verify(&p, POLICY).unwrap();
    assert_eq!(property(&r, "normal", "availability").status, Violated);
}

#[test]
fn exhausting_either_bound_never_establishes_safety() {
    let p = compile(SOURCE).unwrap();
    let mut m = model();
    m["state_bound"] = json!(1);
    let r = verify(&p, m.to_string().as_bytes()).unwrap();
    let f = property(&r, "owner_controlled", "integrity");
    assert_eq!(f.status, Unknown);
    assert_eq!((f.explored, f.bound), (1, 1));
    assert_eq!(property(&r, "normal", "integrity").status, Checked);
    assert!(!r.passed());
    for body in ["repeat 1025 {}", "repeat 1024 {let x=1+1}"] {
        let p = compile(&SOURCE.replace("let funds", &format!("{body} let funds"))).unwrap();
        let r = verify(&p, WEAK).unwrap();
        assert_eq!(
            property(&r, "owner_controlled", "integrity").status,
            Unknown
        );
        assert_eq!(property(&r, "normal", "availability").status, Unknown);
    }
}

#[test]
fn unspecified_missing_and_unsupported_fail_closed() {
    let p = compile(SOURCE).unwrap();
    for omit in [true, false] {
        let mut m = model();
        let ds = &mut m["scenarios"][0]["decisions"];
        if omit {
            ds.as_array_mut().unwrap().pop();
        } else {
            ds[1]["state"] = json!("unspecified");
        }
        let r = verify(&p, m.to_string().as_bytes()).unwrap();
        assert_eq!(property(&r, "normal", "integrity").status, Unknown);
        assert_eq!(property(&r, "normal", "availability").status, Unknown);
        assert!(!r.passed());
    }
    for key in ["/target", "/rules/0/kind"] {
        let mut m = model();
        *m.pointer_mut(key).unwrap() = json!("custom");
        let r = verify(&p, m.to_string().as_bytes()).unwrap();
        assert!(r.findings().iter().all(|f| f.status == Unsupported));
        assert!(!r.passed());
    }
}

#[test]
fn malformed_policies_duplicate_votes_and_empty_guards_are_rejected() {
    for (key, val) in [
        ("/state_bound", json!(0)),
        ("/state_bound", json!(257)),
        ("/domains", json!([])),
        ("/rules", json!([])),
        ("/scenarios", json!([])),
        ("/rules/0/domains", json!([])),
        ("/rules/1/domains", json!(["owner", "owner"])),
        ("/rules/1/threshold", json!(0)),
        ("/rules/1/threshold", json!(4)),
        ("/rules/1/threshold", Value::Null),
        ("/domains/1/id", json!("owner")),
        ("/rules/1/name", json!("participant")),
        ("/scenarios/0/decisions/0/domain", json!("backup")),
        ("/scenarios/0/name", json!("owner_offline")),
        ("/rules/0/domains", json!(["nonexistent"])),
        ("/vault/version", json!(0)),
        ("/initial/source", json!(-1)),
        ("/vault/destination", json!(1)),
        ("/domains/0", json!(["owner", 42])),
    ] {
        let mut m = model();
        *m.pointer_mut(key).unwrap() = val;
        assert_invalid(m.to_string().as_bytes(), "E_POLICY");
    }
    let mut m = model();
    m["typo"] = json!(true);
    assert_invalid(m.to_string().as_bytes(), "E_POLICY");
    let mut m = model();
    m["schema_version"] = json!(2);
    assert_invalid(m.to_string().as_bytes(), "E_SCHEMA");
    let duplicate = String::from_utf8_lossy(POLICY).replacen('{', "{\"name\":\"dup\",", 1);
    assert_invalid(duplicate.as_bytes(), "E_POLICY");
    assert_invalid(&vec![b' '; 65537], "E_POLICY");
}

#[test]
fn report_rejects_stale_source_policy_executable_dependency_and_properties() {
    let p = compile(SOURCE).unwrap();
    let r = verify(&p, POLICY).unwrap();
    let report = r.report();
    for field in [
        "schema_version",
        "program_sha256",
        "source_sha256",
        "host_executable_sha256",
        "lockfile_sha256",
        "profile_sha256",
        "policy_sha256",
    ] {
        let mut altered: Value = serde_json::from_str(&report).unwrap();
        altered["security_abi"][field] = json!("different");
        assert_eq!(r.replay(&altered.to_string()).unwrap_err().code, "E_REPLAY");
    }
    assert!(r.replay(&report.replace("CHECKED", "VIOLATED")).is_err());
    let p2 = compile(&format!("{SOURCE} // different source")).unwrap();
    assert!(verify(&p2, POLICY).unwrap().replay(&report).is_err());
    assert!(verify(&p, WEAK).unwrap().replay(&report).is_err());
    assert!(verify(&p, model().to_string().as_bytes())
        .unwrap()
        .replay(&report)
        .is_err());
}

#[test]
fn finite_search_agrees_with_vote_count_oracle_for_every_three_domain_assignment() {
    let p = compile(SOURCE).unwrap();
    for (kind, required) in [("all", 3), ("any", 1), ("threshold", 2)] {
        for assignment in 0..27 {
            let mut m = model();
            m["rules"][1]["kind"] = json!(kind);
            if kind != "threshold" {
                m["rules"][1].as_object_mut().unwrap().remove("threshold");
            }
            m["scenarios"].as_array_mut().unwrap().truncate(1);
            let mut n = assignment;
            let (mut honest, mut attacker) = (0, 0);
            for decision in m["scenarios"][0]["decisions"].as_array_mut().unwrap() {
                let state = match n % 3 {
                    0 => {
                        honest += 1;
                        "trusted"
                    }
                    1 => {
                        attacker += 1;
                        "adversary_controlled"
                    }
                    _ => "unavailable",
                };
                decision["state"] = json!(state);
                n /= 3;
            }
            let r = verify(&p, m.to_string().as_bytes()).unwrap();
            assert_eq!(
                property(&r, "normal", "integrity").status,
                if attacker >= required {
                    Violated
                } else {
                    Checked
                }
            );
            assert_eq!(
                property(&r, "normal", "availability").status,
                if honest >= required {
                    Checked
                } else {
                    Violated
                }
            );
            assert_eq!(r.passed(), attacker < required && honest >= required);
        }
    }
}
