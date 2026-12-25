use qorva::{
    compile,
    policy::verify,
    qir,
    solana::{self, Bundle},
    Diagnostic,
};
use serde_json::{json, Value};
const GUARDED: &str = include_str!("../../../examples/guarded.qorva");
const SCHEDULED: &str = include_str!("../../../examples/solana.qorva");
const POLICY: &[u8] = include_bytes!("../../../examples/treasury.json");

fn mapping() -> Value {
    json!({"schema_version":1,"program":vec![1u8;32],"source":vec![2u8;32],
        "destination":vec![3u8;32],"mint":vec![4u8;32],"beneficiary":vec![5u8;32],
        "decimals":0,"voters":[{"domain":"owner","key":vec![6u8;32]},
        {"domain":"guardian","key":vec![7u8;32]},{"domain":"backup","key":vec![8u8;32]}]})
}
fn build(src: &str, policy: &[u8], d: Value) -> Result<Bundle, Diagnostic> {
    let p = compile(src)?;
    let review = verify(&p, policy)?;
    solana::build(
        &p,
        &review,
        &qir::lower(&p)?.encode(),
        d.to_string().as_bytes(),
    )
}
#[test]
fn typed_code_is_derived_from_the_reviewed_graph() {
    let a = build(GUARDED, POLICY, mapping()).unwrap();
    assert_eq!(
        a.manifest["identity"]["guard_truth_tables"],
        json!([232, 254])
    );
    assert_eq!(a.manifest["identity"]["approval_mask_table"], 232);
    assert!(a.rust.contains("_plan.guard(0b11101000)?;"));
    assert!(a.rust.contains("25i64;"));
    let b = build(&GUARDED.replace("7, 25", "7, 26"), POLICY, mapping()).unwrap();
    assert!(b.rust.contains("26i64;"));
    assert_ne!(a.manifest["binding_sha256"], b.manifest["binding_sha256"]);
    let scheduled = build(SCHEDULED, POLICY, mapping()).unwrap();
    for fragment in ["checked_add(", "for _ in 0..", " = if _r", " = match _r"] {
        assert!(scheduled.rust.contains(fragment), "{fragment}");
    }
}
#[test]
fn rejects_wrong_review_corrupt_qir_and_weak_policy() {
    let p = compile(GUARDED).unwrap();
    let other = compile(GUARDED).unwrap();
    let bytes = qir::lower(&p).unwrap().encode();
    let review = verify(&p, POLICY).unwrap();
    let d = mapping().to_string();
    assert_eq!(
        solana::build(&other, &review, &bytes, d.as_bytes())
            .err()
            .unwrap()
            .code,
        "E_ADMISSION"
    );
    let changed = String::from_utf8(bytes)
        .unwrap()
        .replace("\"Int\":25", "\"Int\":26");
    assert_eq!(
        solana::build(&p, &review, changed.as_bytes(), d.as_bytes())
            .err()
            .unwrap()
            .code,
        "Q_BINDING"
    );
    assert_eq!(
        build(
            GUARDED,
            include_bytes!("../../../conformance/weak_quorum.json"),
            mapping()
        )
        .err()
        .unwrap()
        .code,
        "E_ADMISSION"
    );
}
#[test]
fn rejects_unsupported_control_flow_before_emission() {
    for input in [
        SCHEDULED
            .replace("repeat 4", "repeat 17")
            .replace("== 20", "== 85")
            .replace("{ units }", "{ 20 }"),
        SCHEDULED.replace("repeat 4", "let count=4 repeat count"),
        SCHEDULED.replace("units = units + 5", "repeat 1 {units = units + 5}"),
        format!("{GUARDED} fn unused()->Int{{42}}"),
    ] {
        assert_eq!(
            build(&input, POLICY, mapping()).err().unwrap().code,
            "S_SUBSET"
        );
    }
}
#[test]
fn deployment_is_bound_and_malformed_roles_are_rejected() {
    let a = build(GUARDED, POLICY, mapping()).unwrap();
    let mut d = mapping();
    d["mint"] = json!(vec![22; 32]);
    let b = build(GUARDED, POLICY, d).unwrap();
    assert_ne!(a.manifest["binding_sha256"], b.manifest["binding_sha256"]);
    for field in ["source", "beneficiary", "mint", "program"] {
        let mut d = mapping();
        d[field] = d["destination"].clone();
        assert_eq!(build(GUARDED, POLICY, d).err().unwrap().code, "S_DEPLOY");
    }
    let mut d = mapping();
    d["voters"][1]["key"] = d["voters"][0]["key"].clone();
    assert_eq!(build(GUARDED, POLICY, d).err().unwrap().code, "S_DEPLOY");
    let mut d = mapping();
    d["voters"][2]["domain"] = json!("owner");
    assert_eq!(build(GUARDED, POLICY, d).err().unwrap().code, "S_DEPLOY");
    let mut d = mapping();
    d["unrecognized"] = json!(true);
    assert_eq!(build(GUARDED, POLICY, d).err().unwrap().code, "S_DEPLOY");
}

#[test]
fn retirement_is_opt_in_and_bound_to_one_distinct_key() {
    let mut d = mapping();
    let legacy = build(GUARDED, POLICY, d.clone()).unwrap();
    assert!(legacy.manifest["identity"]["schema"]["instructions"]["retire"].is_null());
    d["refund_authority"] = json!(vec![9; 32]);
    assert!(build(GUARDED, POLICY, d.clone()).is_err());
    d["schema_version"] = json!(2);
    let one = build(GUARDED, POLICY, d.clone()).unwrap();
    assert_eq!(
        one.manifest["identity"]["schema"]["instructions"]["retire"],
        2
    );
    d["refund_authority"] = json!(vec![10; 32]);
    let two = build(GUARDED, POLICY, d.clone()).unwrap();
    assert_ne!(
        one.manifest["binding_sha256"],
        two.manifest["binding_sha256"]
    );
    for key in 0..=8 {
        d["refund_authority"] = json!(vec![key; 32]);
        assert!(build(GUARDED, POLICY, d.clone()).is_err());
    }
    d["refund_authority"] = Value::Null;
    assert!(build(GUARDED, POLICY, d.clone()).is_err());
    d.as_object_mut().unwrap().remove("refund_authority");
    assert!(build(GUARDED, POLICY, d).is_err());
}
