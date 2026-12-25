// Browser entry point. Each invocation gets a fresh Wasm instance and no imports.
use serde_json::{json, Value as Json};
use std::cell::RefCell;
static HOST_ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    source: String,
    policy: String,
    voters: Vec<String>,
    host: String,
}

fn error(d: Diagnostic, source: &str) -> Json {
    let (line, column) = d.location(source);
    json!({"code":d.code,"message":d.message,"line":line,"column":column})
}

fn evaluate(req: &Request) -> Result<Json, Diagnostic> {
    let p = compile(&req.source)?;
    let scalar = p
        .ast
        .functions
        .iter()
        .any(|f| f.name == "main" && f.params.is_empty());
    let review = if scalar {
        None
    } else {
        Some(policy::verify(&p, req.policy.as_bytes())?)
    };
    if let Some(review) = &review {
        if !review.passed() {
            return Ok(
                json!({"kind":"vault","passed":false,"report":review.report(),
                 "findings":review.findings(),"sourceHash":p.source_digest}),
            );
        }
    }
    let ir = qir::lower(&p)?.encode();
    qir::validate(&p, &ir)?;
    let mut out = json!({"sourceHash":p.source_digest, "qirHash":policy::digest(&ir),
        "qir":String::from_utf8(ir.clone()).unwrap()});
    let Some(review) = review else {
        out["kind"] = json!("scalar");
        out["value"] = json!(run(&p, Limits::default())?.to_string());
        return Ok(out);
    };
    out["kind"] = json!("vault");
    out["report"] = json!(review.report());
    out["findings"] = json!(review.findings());
    out["passed"] = json!(review.passed());
    if review.passed() {
        let voters: Vec<_> = req.voters.iter().map(String::as_str).collect();
        match review.simulate(&voters, true) {
            Ok(receipt) => out["receipt"] = json!(receipt),
            Err(d) => out["rejection"] = error(d, &req.source),
        }
        // Check the target subset against the public mapping. The native deployer
        // independently rebuilds with fresh schema-2 public identities.
        match solana::build(
            &p,
            &review,
            &ir,
            include_bytes!("../../examples/solana-public.json"),
        ) {
            Ok(b) => out["target"] = json!({"cost":b.manifest["expanded_qir_cost"],"rust":b.rust}),
            Err(d) => out["targetError"] = error(d, &req.source),
        }
    }
    Ok(out)
}

#[no_mangle]
pub extern "C" fn input(len: usize) -> *mut u8 {
    if len > 524288 {
        return std::ptr::null_mut();
    }
    INPUT.with_borrow_mut(|buf| {
        buf.resize(len, 0);
        buf.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn evaluate_input() -> *const u8 {
    let result = INPUT.with_borrow(|bytes| {
        let req: Request = serde_json::from_slice(bytes).unwrap();
        HOST_ID.set(req.host.clone()).unwrap();
        evaluate(&req).unwrap_or_else(|d| json!({"error":error(d,&req.source)}))
    });
    OUTPUT.with_borrow_mut(|buf| {
        *buf = serde_json::to_vec(&result).unwrap();
        buf.as_ptr()
    })
}
#[no_mangle]
pub extern "C" fn output_size() -> usize {
    OUTPUT.with_borrow(Vec::len)
}
