use qorva::vault::{Balances, Context, Grant, Operation, Policy, Receipt, Stage, Transfer, Vault};
use qorva::{compile, Diagnostic, Limits, Program};

const DEMO: &str = include_str!("../../../examples/vault.qorva");
const POLICY: Policy = Policy {
    principal: 42,
    source: 1,
    destination: 2,
    asset: 7,
    version: 1,
    domain: 10,
    budget: 60,
};
const CONTEXT: Context = Context {
    principal: 42,
    slot: 50,
};
fn vault() -> Vault {
    Vault::new(POLICY, 100, 0).unwrap()
}
fn grant(v: &Vault) -> Grant {
    v.issue(Operation::Transfer, 40, 100)
}
fn entry(body: &str) -> Program {
    compile(&format!(
        "module test fn main(c:Cap)->Result effects(read,write,move,spend) {{ {body} }}"
    ))
    .unwrap()
}
fn pay(amount: i64) -> Program {
    entry(&format!("ok(deposit(withdraw(c,1,7,{amount}),2))"))
}
fn execute(v: &mut Vault, p: &Program) -> Result<Receipt, Diagnostic> {
    v.execute(p, grant(v), CONTEXT, Limits::default())
}
fn snapshot(v: &Vault) -> (Balances, Vec<Transfer>) {
    (v.balances(), v.events().to_vec())
}
fn denied(v: &mut Vault, p: &Program, g: Grant, context: Context, code: &str) {
    let before = snapshot(v);
    let d = v.execute(p, g, context, Limits::default()).unwrap_err();
    assert_eq!(d.code, code, "{d:?}");
    assert_eq!(snapshot(v), before);
}

#[test]
fn real_guest_commits_with_matched_event_and_no_ambient_authority() {
    let mut v = vault();
    let p = compile(DEMO).unwrap();
    let receipt = execute(&mut v, &p).unwrap();
    assert_eq!(receipt.value, 25);
    assert_eq!(
        receipt.balances,
        Balances {
            source: 75,
            destination: 25,
            remaining: 35
        }
    );
    assert_eq!(
        v.events(),
        &[Transfer {
            source: 1,
            destination: 2,
            asset: 7,
            amount: 25,
            principal: 42,
            version: 1,
            domain: 10,
            epoch: 0
        }]
    );
    assert_eq!(receipt.event, Some(v.events()[0]));
    let before = snapshot(&v);
    let empty = execute(&mut v, &entry("ok(999)")).unwrap();
    assert_eq!(empty.event, None);
    assert_eq!(snapshot(&v), before);
    let scalar = compile("module t fn main()->Int{42}").unwrap();
    assert_eq!(execute(&mut v, &scalar).unwrap_err().code, "R_PROFILE");
    assert_eq!(snapshot(&v), before);
}

#[test]
fn move_across_helpers_branches_match_and_loop_return() {
    for body in [
        "let other=c let a=withdraw(other,1,7,25) let b=a ok(deposit(b,2))",
        "let a=if true {withdraw(c,1,7,25)} else {withdraw(c,1,7,2)} ok(deposit(a,2))",
        "let a=withdraw(c,1,7,25) if false {return ok(deposit(a,2))} ok(deposit(a,2))",
        "let a=withdraw(c,1,7,25) repeat 2 {return ok(deposit(a,2))} ok(deposit(a,2))",
        "let a=withdraw(c,1,7,25) match err(2){ok(x){ok(deposit(a,x))}err(e){ok(deposit(a,e))}}",
        "let a=withdraw(c,1,7,25) let n=deposit(a,2) match err(n){ok(x){err(x)} err(e){ok(e)}}",
        "let a=withdraw(c,1,7,25) let b = false && if true {return ok(deposit(a,2))} else {return ok(deposit(a,2))} ok(deposit(a,2))",
    ]{
        let mut v=vault();
        assert_eq!(execute(&mut v,&entry(body)).unwrap().value,25);
        assert_eq!(v.balances().destination,25);
    }
    let p=compile("module t fn pass(c:Cap)->Cap{c} fn id(a:Asset)->Asset{return a} fn main(c:Cap)->Result effects(read,write,move,spend){ok(deposit(id(withdraw(pass(c),1,7,25)),2))}").unwrap();
    assert_eq!(execute(&mut vault(), &p).unwrap().value, 25);
}

#[test]
fn reject_foreign_expired_revoked_or_stale_authority() {
    let mut v = vault();
    let p = pay(25);
    let cases = [
        (grant(&vault()), CONTEXT, "R_ISSUER"),
        (
            grant(&v),
            Context {
                principal: 9,
                ..CONTEXT
            },
            "R_PRINCIPAL",
        ),
        (
            grant(&v),
            Context {
                slot: 100,
                ..CONTEXT
            },
            "R_EXPIRED",
        ),
        (
            grant(&v),
            Context {
                slot: 101,
                ..CONTEXT
            },
            "R_EXPIRED",
        ),
        (v.issue(Operation::Inspect, 40, 100), CONTEXT, "R_OPERATION"),
        (v.issue(Operation::Transfer, 24, 100), CONTEXT, "R_AMOUNT"),
    ];
    for (g, ctx, code) in cases {
        denied(&mut v, &p, g, ctx, code);
    }
    let stale = grant(&v);
    v.revoke_all().unwrap();
    denied(&mut v, &p, stale, CONTEXT, "R_REVOKED");
    let stale = grant(&v);
    assert!(v.advance_version(1).is_err());
    v.advance_version(2).unwrap();
    denied(&mut v, &p, stale, CONTEXT, "R_POLICY");
    let event = v
        .execute(
            &p,
            v.issue(Operation::Transfer, 25, 51),
            CONTEXT,
            Limits::default(),
        )
        .unwrap()
        .event
        .unwrap();
    assert_eq!((event.epoch, event.version), (1, 2));
}

#[test]
fn forbidden_source_asset_destination_and_amount() {
    let mut v = vault();
    for (p, code) in [
        (entry("ok(deposit(withdraw(c,9,7,2),2))"), "R_SOURCE"),
        (entry("ok(deposit(withdraw(c,1,8,2),2))"), "R_ASSET"),
        (
            compile(include_str!("../../../conformance/wrong_destination.qorva")).unwrap(),
            "R_DESTINATION",
        ),
        (entry("ok(deposit(withdraw(c,1,7,2),1))"), "R_DESTINATION"),
        (pay(0), "R_AMOUNT"),
        (pay(-1), "R_AMOUNT"),
        (pay(41), "R_AMOUNT"),
        (pay(i64::MIN), "R_AMOUNT"),
        (pay(i64::MAX), "R_AMOUNT"),
    ] {
        let g = grant(&v);
        denied(&mut v, &p, g, CONTEXT, code);
    }
}

#[test]
fn cumulative_limit_survives_fresh_grants() {
    let mut v = vault();
    let outstanding = grant(&v);
    execute(&mut v, &pay(40)).unwrap();
    denied(&mut v, &pay(21), outstanding, CONTEXT, "R_BUDGET");
    execute(&mut v, &pay(20)).unwrap();
    assert_eq!(execute(&mut v, &pay(1)).unwrap_err().code, "R_BUDGET");
    assert_eq!(
        v.balances(),
        Balances {
            source: 40,
            destination: 60,
            remaining: 0
        }
    );
    assert_eq!(v.events().len(), 2);
}

#[test]
fn every_mutation_can_be_cancelled_without_losing_previous_commits() {
    let p = compile(DEMO).unwrap();
    let stages = [
        Stage::BudgetReserved,
        Stage::Debited,
        Stage::Credited,
        Stage::EventStaged,
        Stage::BeforeCommit,
    ];
    let mut v = vault();
    execute(&mut v, &pay(10)).unwrap();
    let before = snapshot(&v);
    for (i, stop) in stages.iter().enumerate() {
        let mut visited = vec![];
        let d = v
            .execute_with_cancel(&p, grant(&v), CONTEXT, Limits::default(), |stage| {
                visited.push(stage);
                stage == *stop
            })
            .unwrap_err();
        assert_eq!(d.code, "R_CANCELLED");
        assert_eq!(visited, stages[..=i]);
        assert_eq!(snapshot(&v), before);
    }
    let r = execute(&mut v, &p).unwrap();
    assert_eq!(
        r.balances,
        Balances {
            source: 65,
            destination: 35,
            remaining: 25
        }
    );
    assert_eq!(v.events().len(), 2);
}

#[test]
fn top_level_error_traps_and_resource_exhaustion_never_publish() {
    let mut v = vault();
    execute(&mut v, &pay(5)).unwrap();
    for (p, code) in [
        (
            compile(include_str!("../../../conformance/rollback.qorva")).unwrap(),
            "G_ERR",
        ),
        (
            entry("let a=withdraw(c,1,7,4) ok(deposit(a,1/0))"),
            "R_ZERO",
        ),
        (entry("deposit(withdraw(c,1,7,4),2) ok(1/0)"), "R_ZERO"),
        (
            entry("deposit(withdraw(c,1,7,4),2) ok(9223372036854775807+1)"),
            "R_OVERFLOW",
        ),
        (
            entry("deposit(withdraw(c,1,7,4),2) repeat -1 {} ok(4)"),
            "R_ITERATIONS",
        ),
    ] {
        let g = grant(&v);
        denied(&mut v, &p, g, CONTEXT, code);
    }
    let p = entry("deposit(withdraw(c,1,7,4),2) repeat 100 {} ok(4)");
    let before = snapshot(&v);
    let mut staged = false;
    let d = v
        .execute_with_cancel(
            &p,
            grant(&v),
            CONTEXT,
            Limits {
                steps: 40,
                ..Limits::default()
            },
            |s| {
                staged |= s == Stage::EventStaged;
                false
            },
        )
        .unwrap_err();
    assert!(staged);
    assert_eq!(d.code, "R_FUEL");
    assert_eq!(snapshot(&v), before);
}

#[test]
fn invalid_genesis_insufficient_balance_and_destination_overflow() {
    assert!(Vault::new(POLICY, -1, 0).is_err());
    assert!(Vault::new(POLICY, 1, -1).is_err());
    assert!(Vault::new(
        Policy {
            budget: -1,
            ..POLICY
        },
        1,
        0
    )
    .is_err());
    assert!(Vault::new(
        Policy {
            destination: 1,
            ..POLICY
        },
        1,
        0
    )
    .is_err());
    for (source, dest, code) in [(2, 0, "R_FUNDS"), (100, i64::MAX, "R_OVERFLOW")] {
        let mut v = Vault::new(POLICY, source, dest).unwrap();
        let g = grant(&v);
        denied(&mut v, &pay(3), g, CONTEXT, code);
    }
    let mut v = Vault::new(
        Policy {
            budget: i64::MAX,
            ..POLICY
        },
        i64::MAX,
        0,
    )
    .unwrap();
    let g = v.issue(Operation::Transfer, i64::MAX, 100);
    let r = v
        .execute(&pay(i64::MAX), g, CONTEXT, Limits::default())
        .unwrap();
    assert_eq!(
        r.balances,
        Balances {
            source: 0,
            destination: i64::MAX,
            remaining: 0
        }
    );
}

#[test]
fn deterministic_conservation_against_independent_balance_model() {
    let programs: Vec<_> = (-2..=12).map(pay).collect();
    for initial in 0..=15 {
        for budget in 0..=15 {
            let mut v = Vault::new(Policy { budget, ..POLICY }, initial, 11).unwrap();
            let mut sent = 0;
            let mut count = 0;
            for i in 0..30 {
                let amount = (i * 7 + initial + budget) % 15 - 2;
                let g = v.issue(Operation::Transfer, 8, 100);
                let result = v.execute(
                    &programs[(amount + 2) as usize],
                    g,
                    CONTEXT,
                    Limits::default(),
                );
                let allowed = (1..=8).contains(&amount) && sent + amount <= initial.min(budget);
                assert_eq!(result.is_ok(), allowed);
                if allowed {
                    sent += amount;
                    count += 1;
                }
                assert_eq!(
                    v.balances(),
                    Balances {
                        source: initial - sent,
                        destination: 11 + sent,
                        remaining: budget - sent
                    }
                );
                assert_eq!(v.balances().total(), i128::from(initial) + 11);
                assert_eq!(v.events().len(), count);
                assert_eq!(v.events().iter().map(|e| e.amount).sum::<i64>(), sent);
            }
        }
    }
}

#[test]
fn non_demo_policy_drives_real_guest_and_depth_traps_rollback() {
    let policy = Policy {
        source: 11,
        destination: 12,
        asset: 55,
        principal: 888,
        domain: 33,
        version: 17,
        budget: 500,
    };
    let mut v = Vault::new(policy, 500, 20).unwrap();
    let context = Context {
        principal: 888,
        slot: 77,
    };
    let p=compile("module t fn finish()->Result{ok(30)} fn main(c:Cap)->Result effects(read,write,move,spend){deposit(withdraw(c,11,55,30),12) finish()}").unwrap();
    let start = snapshot(&v);
    let d = v
        .execute(
            &p,
            grant(&v),
            context,
            Limits {
                call_depth: 1,
                ..Limits::default()
            },
        )
        .unwrap_err();
    assert_eq!(d.code, "R_DEPTH");
    assert_eq!(start, snapshot(&v));
    let r = v
        .execute(&p, grant(&v), context, Limits::default())
        .unwrap();
    assert_eq!(
        r.balances,
        Balances {
            source: 470,
            destination: 50,
            remaining: 470
        }
    );
    assert_eq!(
        r.event.unwrap(),
        Transfer {
            source: 11,
            destination: 12,
            asset: 55,
            amount: 30,
            principal: 888,
            version: 17,
            domain: 33,
            epoch: 0
        }
    );
}
