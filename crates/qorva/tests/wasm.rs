use qorva::{
    compile,
    policy::verify,
    wasm::{self, Budget, Profile},
};
use serde_json::{json, Value};
const EXAMPLE: &str = include_str!("../../../examples/vault.qorva");
const GUARDED: &str = include_str!("../../../examples/guarded.qorva");
const POLICY: &[u8] = include_bytes!("../../../examples/treasury.json");

fn compare(source: &str, profile: Profile<'_>) -> Value {
    let p = compile(source).unwrap();
    let a = wasm::build(&p, profile).unwrap();
    assert_eq!(&a.bytes()[..4], b"\0asm");
    a.differential(&[]).unwrap()["wasm"].clone()
}

#[test]
fn scalar_examples() {
    for (src, value) in [
        (include_str!("../../../examples/hello.qorva"), json!(42)),
        (include_str!("../../../examples/boolean.qorva"), json!(true)),
        (include_str!("../../../examples/bounded.qorva"), json!(42)),
    ] {
        assert_eq!(compare(src, Profile::Scalar)["value"], value);
    }
}
#[test]
fn vault_commits_and_rollbacks() {
    let paid = compare(EXAMPLE, Profile::Fixture);
    assert_eq!(paid["balances"]["remaining"], 35);
    assert_eq!(paid["events"][0]["amount"], 25);
    for (src, code) in [
        (include_str!("../../../conformance/rollback.qorva"), "G_ERR"),
        (
            include_str!("../../../conformance/wrong_destination.qorva"),
            "R_DESTINATION",
        ),
    ] {
        let failed = compare(src, Profile::Fixture);
        assert_eq!(failed["code"], code);
        assert_eq!(failed["balances"]["source"], 100);
        assert_eq!(failed["events"], json!([]));
    }
}

#[test]
fn guarded_calls_require_live_approvals() {
    let p = compile(GUARDED).unwrap();
    let r = verify(&p, POLICY).unwrap();
    let a = wasm::build(&p, Profile::Guarded(&r)).unwrap();
    assert_eq!(
        a.differential(&["guardian", "backup"]).unwrap()["wasm"]["value"],
        25
    );
    for votes in [vec![], vec!["owner"]] {
        assert_eq!(a.differential(&votes).unwrap()["wasm"]["code"], "R_GUARD");
    }
    assert!(a.execute(&["owner", "owner"], Budget::default()).is_err());
    assert!(wasm::build(&p, Profile::Fixture).is_err());
}

fn scalar(body: &str) -> Value {
    compare(
        &format!("module t fn main()->Int {{ {body} }}"),
        Profile::Scalar,
    )
}
fn vault(body: &str) -> Value {
    compare(
        &format!("module t fn main(c:Cap)->Result effects(read,write,move,spend) {{ {body} }}"),
        Profile::Fixture,
    )
}
#[test]
fn checked_math_and_evaluation_order() {
    for (body, code) in [
        ("9223372036854775807 + 1", "R_OVERFLOW"),
        ("-9223372036854775808 - 1", "R_OVERFLOW"),
        ("0 - -9223372036854775808", "R_OVERFLOW"),
        ("-(-9223372036854775808)", "R_OVERFLOW"),
        ("-1 * -9223372036854775808", "R_OVERFLOW"),
        ("-9223372036854775808 * -1", "R_OVERFLOW"),
        ("3037000500 * 3037000500", "R_OVERFLOW"),
        ("-9223372036854775808 / -1", "R_OVERFLOW"),
        ("-9223372036854775808 % -1", "R_OVERFLOW"),
        ("1 / 0 + (9223372036854775807 + 1)", "R_ZERO"),
        ("9223372036854775807 + 1 + 1/0", "R_OVERFLOW"),
        ("repeat -1 {} 42", "R_ITERATIONS"),
        ("repeat 10001 {} 42", "R_ITERATIONS"),
        ("repeat 10000 { repeat 10000 {} } 42", "R_FUEL"),
    ] {
        assert_eq!(scalar(body)["code"], code, "{body}");
    }
    for (body, want) in [
        ("0 * -9223372036854775808", 0),
        ("-9223372036854775808 * 1", i64::MIN),
        ("-7 / 3 + -7 % 3", -3),
        ("let mut x=4 x + if true {x=9 x} else {x}", 13),
        ("let mut a=0 repeat 3 {repeat 4 { a=a+2 }} a", 24),
        ("let mut a=0 repeat 3 {let a=8 a;} a", 0),
        ("let mut n=4 let mut i=0 repeat n{n=0 i=i+1} i", 4),
        ("if false && 1/0==0 {0} else {42}", 42),
        ("if true || 1/0==0 {42} else {0}", 42),
        (
            "if !false && 1!=2 && 2>=2 && 1<=3 && 3>2 && 1<2 {42}else{1}",
            42,
        ),
        ("1 + if true {return 42} else {1}", 42),
        ("if true {return 42} else {return 0}", 42),
        ("match err(39){ok(n){0}err(n){n+3}}", 42),
    ] {
        assert_eq!(scalar(body)["value"], want, "{body}");
    }
}

#[test]
fn nested_match_arguments_and_early_returns() {
    for s in [
        "module t fn route(a:Result,b:Int)->Result {match a {ok(v){err(v+b)} err(e){ok(e)}}} fn main()->Int{match route(ok(40),2){ok(x){0}err(n){n}}}",
        "module t fn f(n:Int)->Int{repeat 3 {if n==2{return 40}} 0} fn main()->Int{let mut i=0 repeat 150 {i=f(2)} i+2}",
        "module t fn f(a:Int,b:Int)->Int{a+b} fn main()->Int{f(1,if false {1} else {return 42})}",
    ]{assert_eq!(compare(s,Profile::Scalar)["value"],42);}
}

#[test]
fn asset_moves_and_failures_after_mutation() {
    for body in [
        "let a=if true{withdraw(c,1,7,25)}else{withdraw(c,1,7,1)} ok(deposit(a,2))",
        "let a=withdraw(c,1,7,25) repeat 2{return ok(deposit(a,2))} ok(deposit(a,2))",
        "let a=withdraw(c,1,7,25) match err(2){ok(x){ok(deposit(a,x))}err(e){ok(deposit(a,e))}}",
        "let a=withdraw(c,1,7,25) let n=deposit(a,2) match err(n){ok(x){err(x)}err(x){ok(x)}}",
    ] {
        assert_eq!(vault(body)["balances"]["source"], 75);
    }
    for (body, code) in [
        ("deposit(withdraw(c,1,7,1),2) ok(1/0)", "R_ZERO"),
        ("let a=withdraw(c,1,7,25) ok(deposit(a,1/0))", "R_ZERO"),
        (
            "deposit(withdraw(c,1,7,1),2) ok(9223372036854775807+1)",
            "R_OVERFLOW",
        ),
        (
            "deposit(withdraw(c,1,7,1),2) repeat -1{} ok(1)",
            "R_ITERATIONS",
        ),
        ("ok(deposit(withdraw(c,1,7,41),2))", "R_AMOUNT"),
        ("ok(deposit(withdraw(c,1,8,1),2))", "R_ASSET"),
        ("ok(deposit(withdraw(c,3,7,1),2))", "R_SOURCE"),
    ] {
        let r = vault(body);
        assert_eq!(r["code"], code);
        assert_eq!(r["events"], json!([]));
        assert_eq!(
            r["balances"],
            json!({"source":100,"destination":0,"remaining":60})
        );
    }
}

#[test]
fn host_quota_fuel_and_cancellation_fail_closed() {
    let p = compile(EXAMPLE).unwrap();
    let a = wasm::build(&p, Profile::Fixture).unwrap();
    for (budget, expected) in [
        (
            Budget {
                host_calls: 1,
                ..Budget::default()
            },
            "W_QUOTA",
        ),
        (
            Budget {
                fuel: 1,
                ..Budget::default()
            },
            "W_FUEL",
        ),
        (
            Budget {
                fuel: u64::MAX,
                ..Budget::default()
            },
            "W_LIMIT",
        ),
    ] {
        assert_eq!(a.execute(&[], budget).unwrap_err().code, expected);
    }
    let aborted = a
        .execute(
            &[],
            Budget {
                cancel_before_commit: true,
                ..Budget::default()
            },
        )
        .unwrap();
    assert_eq!(aborted["code"], "R_CANCELLED");
    assert_eq!(aborted["events"], json!([]));
    assert_eq!(aborted["balances"]["source"], 100);
    assert_eq!(a.execute(&[], Budget::default()).unwrap()["value"], 25);
}

#[test]
fn verify_artifacts_and_reject_substitutes() {
    let p = compile("module t fn main()->Int{42}").unwrap();
    let a = wasm::build(&p, Profile::Scalar).unwrap();
    let q = compile("module t fn main()->Int{43}").unwrap();
    let b = wasm::build(&q, Profile::Scalar).unwrap();
    let ir = a.qir().encode();
    let manifest = a.manifest().to_string();
    a.validate_files(&ir, a.bytes(), manifest.as_bytes())
        .unwrap();
    assert_eq!(a.bytes(), wasm::build(&p, Profile::Scalar).unwrap().bytes());
    assert_eq!(
        a.validate_files(&ir, b.bytes(), manifest.as_bytes())
            .unwrap_err()
            .code,
        "W_BINDING"
    );
    assert_eq!(
        a.validate_files(&ir, a.bytes(), b"{}").unwrap_err().code,
        "W_BINDING"
    );
    assert_eq!(
        a.validate_files(&ir, &a.bytes()[..7], manifest.as_bytes())
            .unwrap_err()
            .code,
        "W_INVALID"
    );
    // A valid Wasm memory section is forbidden even when its minimum is zero.
    assert_eq!(
        a.validate_files(&ir, b"\0asm\x01\0\0\0\x05\x03\x01\0\0", manifest.as_bytes())
            .unwrap_err()
            .code,
        "W_PROFILE"
    );
    assert!(a
        .validate_files(&b.qir().encode(), a.bytes(), manifest.as_bytes())
        .is_err());
    assert!(wasm::build(&p, Profile::Fixture).is_err());
}

#[test]
fn guarded_artifacts_reject_stale_or_failing_review() {
    let p = compile(GUARDED).unwrap();
    let r = verify(&p, POLICY).unwrap();
    let other = compile(&GUARDED.replace("7, 25", "7, 26")).unwrap();
    assert!(wasm::build(&other, Profile::Guarded(&r)).is_err());
    let weak = verify(&p, include_bytes!("../../../conformance/weak_quorum.json")).unwrap();
    assert!(wasm::build(&p, Profile::Guarded(&weak)).is_err());
    let missing = compile(include_str!("../../../conformance/missing_guard.qorva")).unwrap();
    assert_eq!(qorva::qir::lower(&missing).unwrap_err().code, "Q_GUARD");
}

#[test]
fn bounded_differential_arithmetic_corpus() {
    // Each module evaluates 25 nonconstant i64 expressions through Wasmtime.
    for n in -4..=4 {
        let mut s = format!("let mut total=0 let n={n} ");
        for k in -12..=12 {
            s.push_str(&format!("total=total+(n*({k})-n+({k}))%7 "));
        }
        s.push_str("total");
        assert_eq!(scalar(&s)["status"], "returned");
    }
}

#[test]
fn profile_forbids_foreign_imports_and_floats() {
    let p = compile(EXAMPLE).unwrap();
    let a = wasm::build(&p, Profile::Fixture).unwrap();
    let mut altered = a.bytes().to_vec();
    let start = altered.windows(5).position(|w| w == b"qorva").unwrap();
    altered[start..start + 5].copy_from_slice(b"other");
    for (bytes, code) in [
        (altered.as_slice(), "W_PROFILE"),
        (&b"\0asm\x01\0\0\0"[..], "W_PROFILE"),
        (
            &b"\0asm\x01\0\0\0\x01\x05\x01\x60\x00\x01\x7d"[..],
            "W_INVALID",
        ),
    ] {
        assert_eq!(
            a.validate_files(
                &a.qir().encode(),
                bytes,
                a.manifest().to_string().as_bytes()
            )
            .unwrap_err()
            .code,
            code
        );
    }
}

#[test]
fn combined_expression_depth_across_calls() {
    for count in [8, 12] {
        let mut src = String::from("module t fn main()->Int{f0()}");
        for i in 0..count {
            let next = if i + 1 == count {
                String::from("0")
            } else {
                format!("f{}()", i + 1)
            };
            src.push_str(&format!(
                "fn f{i}()->Int{{{}{next}{}}}",
                "1+(".repeat(12),
                ")".repeat(12)
            ));
        }
        let outcome = compare(&src, Profile::Scalar);
        if count == 8 {
            assert_eq!(outcome["value"], 96);
        } else {
            assert_eq!(outcome["code"], "R_DEPTH");
        }
    }
}
