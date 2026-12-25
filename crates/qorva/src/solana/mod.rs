//! Restricted native Solana target. The compiler emits source and public metadata only.
mod emit;
use crate::{
    policy::{digest, Review},
    qir::{self, err},
    vault::Policy,
    Diagnostic, Program,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fmt::Write};

pub const CARGO: &str = include_str!("program.toml");
pub const LOCK: &str = include_str!("program.lock");
const RUNTIME: &str = include_str!("vault.rs.in");
type Key = [u8; 32];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Voter {
    domain: String,
    key: Key,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Deployment {
    schema_version: u8,
    program: Key,
    mint: Key,
    source: Key,
    destination: Key,
    beneficiary: Key,
    decimals: u8,
    voters: [Voter; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refund_authority: Option<Key>,
}

pub(crate) struct Rules {
    pub vault: Policy,
    pub source: i64,
    pub destination: i64,
    pub grant: i64,
    pub ttl: u64,
    pub domains: Vec<String>,
    pub guards: Vec<u8>,
    pub commits: u8,
}

pub struct Bundle {
    pub rust: String,
    pub qir: Vec<u8>,
    pub manifest: Value,
}

fn deployment(bytes: &[u8], rules: &Rules) -> Result<Deployment, Diagnostic> {
    let invalid = || {
        err(
            "S_DEPLOY",
            "expected distinct public keys and three policy-ordered voter domains",
        )
    };
    if bytes.len() > 16384 {
        return Err(invalid());
    }
    let d: Deployment = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if !matches!(
        (d.schema_version, d.refund_authority),
        (1, None) | (2, Some(_))
    ) || serde_json::from_slice::<Value>(bytes).map_err(|_| invalid())? != json!(&d)
        || d.voters.iter().map(|v| &v.domain).ne(rules.domains.iter())
    {
        return Err(invalid());
    }
    let mut keys = BTreeSet::from([[0; 32]]);
    for key in [d.program, d.mint, d.source, d.destination, d.beneficiary]
        .into_iter()
        .chain(d.voters.iter().map(|v| v.key))
        .chain(d.refund_authority)
    {
        if !keys.insert(key) {
            return Err(invalid());
        }
    }
    Ok(d)
}

fn profile() -> Value {
    json!({
        "name":"qorva-solana-classic-v1","toolchain":{"agave":"4.4.2","feature_set":2681577653u32,"cargo-build-sbf":"4.5.0",
            "platform_tools":"v1.57","rust":"1.95.0","arch":"v3"},
        "deployment":"local validator, genesis loader v3 with zero-address upgrade authority, top-level instructions only",
        "transaction":"legacy","max_wire_bytes":1232,"instruction_accounts":10,"max_message_keys":12,
        "compute_unit_ceiling":200000,"state_bytes":72,"instruction_bytes":18,"return_bytes":32,
        "max_functions":8,"max_blocks_per_function":16,"max_parameters":8,"expanded_qir_limit":512,
        "literal_repeat_max":16,"types":["Int","Bool","Cap","Asset","Result"],
        "operations":["checked integer and boolean expressions","branches","match","bounded local repeat","one static transfer_checked"],
        "token_program":"TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
        "authorization":"three fixed transaction signer domains","crypto_adapters":[],
        "assumptions":["trusted deployment mapping","classic SPL Token and system program","authenticated local validator","trusted toolchain"]
    })
}

fn schema(refundable: bool) -> Value {
    let mut spec = json!({
        "encoding":"little-endian","seed":["qorva-v1","mint bytes"],"instructions":{"initialize":0,"execute":1},
        "wire":["opcode:u8","canonical_bump:u8","version:u64","nonce:u64"],
        "accounts":["state:w","source:w","destination:w","mint:r","classic_token:executable",
            "voter0:optional_signer","voter1:optional_signer","voter2:optional_signer","payer:w+signer","system:executable"],
        "initialize":"all three voters, nonce zero","execute":"guard masks and next nonce",
        "state":["QORVA01:7","bump:u8","binding:32","version:u64","last_nonce:u64","remaining:u64","exclusive_expiry_slot:u64"],
        "receipt":["value:i64","amount:u64","remaining:u64","nonce:u64"],
        "closure":"unsupported","policy_changes":"unsupported"
    });
    if refundable {
        spec["instructions"]["retire"] = json!(2);
        spec["initialize"] =
            json!("all voters and refund authority as payer and source owner, nonce zero");
        spec["retire"] = json!("at or after expiry, all voters and refund authority as payer, next nonce, return source authority and retain terminal state");
    }
    spec
}

/// Validate the supplied QIR against the checked source before emitting any Rust.
pub fn build(
    program: &Program,
    review: &Review<'_>,
    bytes: &[u8],
    mapping: &[u8],
) -> Result<Bundle, Diagnostic> {
    let ir = qir::validate(program, bytes)?;
    let rules = review.solana_rules(program)?;
    let cost = emit::admit(&ir)?;
    let d = deployment(mapping, &rules)?;
    let v = rules.vault;
    let identity = json!({
        "source_sha256":program.source_digest,"qir_sha256":ir.digest(),"policy_sha256":review.abi()["policy_sha256"],
        "deployment":d,"target_capability_profile":profile(),"schema":schema(d.refund_authority.is_some()),
        "guard_truth_tables":rules.guards,"approval_mask_table":rules.commits,
        "cargo_sha256":digest(CARGO.as_bytes()),"lockfile_sha256":digest(LOCK.as_bytes()),
        "runtime_sha256":digest(RUNTIME.as_bytes())
    });
    let canonical = identity.to_string();
    let binding: [u8; 32] = Sha256::digest(canonical.as_bytes()).into();
    let mut rust =
        String::from("// Generated by QORVA M6. Author 0xFree. Localnet research only.\n");
    rust.push_str(RUNTIME);
    rust.push_str("\n// Deployment and policy constants\n");
    for (name, key) in [
        ("PROGRAM", d.program),
        ("REFUND", d.refund_authority.unwrap_or_default()),
        ("MINT", d.mint),
        ("SOURCE", d.source),
        ("DESTINATION", d.destination),
        ("BENEFICIARY", d.beneficiary),
    ] {
        writeln!(
            rust,
            "const {name}: Pubkey = Pubkey::new_from_array({key:?});"
        )
        .unwrap();
    }
    writeln!(
        rust,
        "const REFUNDABLE: bool = {};",
        d.refund_authority.is_some()
    )
    .unwrap();
    writeln!(rust, "const VOTERS: [Pubkey; 3] = [").unwrap();
    for voter in d.voters {
        writeln!(rust, "    Pubkey::new_from_array({:?}),", voter.key).unwrap();
    }
    writeln!(
        rust,
        "];\nconst BINDING: [u8; 32] = {binding:?};\nconst DECIMALS: u8 = {};",
        d.decimals
    )
    .unwrap();
    for (name, value) in [
        ("SOURCE_ID", v.source),
        ("ASSET_ID", v.asset),
        ("DESTINATION_ID", v.destination),
        ("GRANT", rules.grant),
    ] {
        writeln!(rust, "const {name}: i64 = {value};").unwrap();
    }
    for (name, value) in [
        ("VERSION", v.version),
        ("BUDGET", v.budget as u64),
        ("TTL", rules.ttl),
        ("INITIAL_SOURCE", rules.source as u64),
        ("INITIAL_DEST", rules.destination as u64),
    ] {
        writeln!(rust, "const {name}: u64 = {value};").unwrap();
    }
    writeln!(rust, "const APPROVED: u8 = {:#010b};", rules.commits).unwrap();
    emit::functions(&ir, &rules.guards, &mut rust);
    let manifest = json!({"schema_version":1,"target":"solana","identity":identity,"binding_sha256":digest(canonical.as_bytes()),
        "expanded_qir_cost":cost,"rust_sha256":digest(rust.as_bytes()),"review_sha256":digest(review.report().as_bytes()),
        "operations":ir.operations()});
    Ok(Bundle {
        rust,
        qir: bytes.to_vec(),
        manifest,
    })
}
