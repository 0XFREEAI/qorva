//! Strict, finite policy checks for the single-transfer interpreter profile.
pub mod migration;
mod model;
mod search;

use crate::{
    syntax::{Builtin, Target},
    vault::Receipt,
    Diagnostic, Limits, Program, Span,
};
use model::Model;
use search::Search;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const LIMITS: Limits = Limits {
    steps: 4096,
    iterations: 1024,
    call_depth: 64,
};
pub const MAX_REPORT: usize = 8 * 1024 * 1024;

pub(crate) fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut hash, "{byte:02x}").unwrap();
    }
    hash
}
fn invalid(code: &'static str, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(code, msg, Span { start: 0, end: 0 })
}

#[derive(Debug, Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "UPPERCASE")]
pub enum Status {
    Checked,
    Violated,
    Unknown,
    Unsupported,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub property: &'static str,
    pub scenario: Option<String>,
    pub status: Status,
    pub reason: &'static str,
    pub explored: usize,
    pub bound: usize,
    pub trace: Value,
}
impl Finding {
    fn new(property: &'static str, status: Status, reason: &'static str) -> Self {
        Self {
            property,
            scenario: None,
            status,
            reason,
            explored: 0,
            bound: 0,
            trace: Value::Null,
        }
    }
}

fn host_digest() -> Result<&'static str, Diagnostic> {
    static HOST: OnceLock<String> = OnceLock::new();
    if let Some(hash) = HOST.get() {
        return Ok(hash);
    }
    let bytes = std::env::current_exe()
        .and_then(std::fs::read)
        .map_err(|_| invalid("E_BINDING", "cannot identify interpreter executable"))?;
    Ok(HOST.get_or_init(|| digest(&bytes)))
}

fn inventory(p: &Program, m: &Model) -> (Value, Finding) {
    use Status::*;
    let mut ops = vec![];
    let mut errors = vec![];
    let mut coverage = Finding::new(
        "coverage",
        Checked,
        "entry and protected call sites have resolved guards",
    );
    let mut site = |owner: usize,
                    id: String,
                    span: Span,
                    kind: &str,
                    inputs: &str,
                    effects: &str| {
        let f = &p.ast.functions[owner];
        let issue = match &f.guard {
            None => Some("missing_guard"),
            Some(g) if g.policy != m.name => Some("unknown_policy"),
            Some(g) if m.rule(&g.rule).is_none() => Some("unknown_guard"),
            _ => None,
        };
        if let Some(code) = issue {
            errors.push(json!({"operation":id,"code":code,"span":span}));
        }
        ops.push(json!({"id":id,"kind":kind,"function":owner,"span":span,"inputs":inputs,"effects":effects,"issue":issue}));
    };
    for (index, f) in p.ast.functions.iter().enumerate() {
        if f.name == "main" {
            site(
                index,
                "entry".into(),
                f.span,
                "entry",
                "Cap",
                "validate grant, commit or rollback",
            );
        } else if f.guard.is_some() {
            site(
                index,
                format!("fn-{index}"),
                f.span,
                "guarded_call",
                "see function signature",
                "check approvals",
            );
        }
    }
    let mut moves = [false; 2];
    for (id, call) in p.ast.resolution.sites.iter().enumerate() {
        let Some(call) = call else { continue };
        let (kind, inputs, effects) = match call.target {
            Target::Builtin(Builtin::Withdraw) => {
                moves[0] = true;
                (
                    "withdraw",
                    "Cap,source:Int,asset:Int,amount:Int",
                    "read,write,move,spend",
                )
            }
            Target::Builtin(Builtin::Deposit) => {
                moves[1] = true;
                ("deposit", "Asset,destination:Int", "read,write,move")
            }
            Target::Builtin(Builtin::Ok | Builtin::Err) | Target::Function(_) => continue,
        };
        site(
            call.owner,
            format!("call-{id}"),
            p.ast.nodes[id].span,
            kind,
            inputs,
            effects,
        );
    }
    let scalar = p
        .ast
        .functions
        .iter()
        .any(|f| f.name == "main" && f.params.is_empty());
    if scalar
        || m.target != "vault-v1"
        || m.rules
            .iter()
            .any(|r| !matches!(r.kind.as_str(), "any" | "all" | "threshold"))
    {
        coverage.status = Unsupported;
        coverage.reason = "unsupported entry, target or predicate";
    } else if errors.iter().any(|e| e["code"] == "missing_guard") {
        coverage.status = Violated;
        coverage.reason = "missing protected operation guard";
    } else if !errors.is_empty() {
        coverage.status = Unknown;
        coverage.reason = "unresolved guard or policy";
    } else if moves.contains(&false) {
        coverage.status = Unknown;
        coverage.reason = "missing transfer transition";
    }
    coverage.trace = Value::Array(errors);
    coverage.explored = ops.len();
    coverage.bound = ops.len();
    (Value::Array(ops), coverage)
}

fn abi(p: &Program, m: &Model, bytes: &[u8], ops: Value) -> Result<Value, Diagnostic> {
    let profile = json!({"target":"vault-v1","steps":LIMITS.steps,"iterations":LIMITS.iterations,
        "call_depth":LIMITS.call_depth,"expression_depth":128,"entry":"main(Cap) -> Result",
        "max_domains":8,"max_states_per_property":256,"max_scenarios":16});
    let functions:Vec<_>=p.ast.functions.iter().enumerate().map(|(i,f)|json!({
        "id":i,"name":f.name,"guard":f.guard,"parameters":f.params.iter().map(|a|a.1).collect::<Vec<_>>(),
        "result":f.result,"declared_effects":f.effects.missing(Default::default()),
        "inferred_effects":p.ast.resolution.effects[i].missing(Default::default())
    })).collect();
    let executable = serde_json::to_vec(&p.ast)
        .map_err(|_| invalid("E_BINDING", "cannot encode interpreter program"))?;
    Ok(json!({
        "schema_version":1,"representation":"checked-ast-and-resolved-calls-v1","qir":null,
        "source_sha256":p.source_digest,"policy_sha256":digest(bytes),
        "program_sha256":digest(&executable),"host_executable_sha256":host_digest()?,
        "lockfile_sha256":digest(include_bytes!("../../../../Cargo.lock")),
        "compiler":concat!("qorva-",env!("CARGO_PKG_VERSION")),"toolchain_pin":include_str!("../../../../rust-toolchain.toml"),
        "debug_assertions":cfg!(debug_assertions),
        "profile_sha256":digest(profile.to_string().as_bytes()),"profile":profile,
        "policy":m,"functions":functions,"operations":ops,
        "lifecycle":"one grant, at most one transfer, no mint or burn, equal debit/credit/allowance delta",
        "external_assumptions":["host authenticates one vote per declared domain","domain relationships supplied by host","grant issued to configured principal at fixed slot","new isolated vault per attempt"],
        "limits":["one transaction per attempt","no guest delegation, upgrade, recovery, persistent state or external calls","no claim beyond listed scenarios"],
        "invalidation":"recompute after changes to source, policy, host executable, lockfile, schema or profile"
    }))
}

/// The report has no authority. Only an in-process review can execute, with
/// explicitly admitted host assumptions and the original program and model.
pub struct Review<'a> {
    program: &'a Program,
    model: Model,
    abi: Value,
    findings: Vec<Finding>,
}
impl Review<'_> {
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }
    pub fn abi(&self) -> &Value {
        &self.abi
    }
    pub fn passed(&self) -> bool {
        self.findings.iter().all(|f| f.status == Status::Checked)
    }
    pub fn report(&self) -> String {
        json!({"schema_version":1,"security_abi":self.abi,"properties":self.findings,
            "status":if self.passed(){"checked"}else{"rejected"},
            "method":"typed inventory, stale grant test, breadth-first vote subsets and concrete interpreter execution"}).to_string()
    }
    pub fn replay(&self, report: &str) -> Result<(), Diagnostic> {
        if report.len() > MAX_REPORT || report.trim_end_matches(['\r', '\n']) != self.report() {
            return Err(invalid(
                "E_REPLAY",
                "report differs from recomputed canonical evidence",
            ));
        }
        Ok(())
    }
    pub fn simulate(&self, votes: &[&str], trust_host: bool) -> Result<Receipt, Diagnostic> {
        if !self.passed() || !trust_host {
            return Err(invalid(
                "E_ADMISSION",
                "all properties and explicit host trust are required",
            ));
        }
        self.model
            .attempt(self.program, self.model.votes(votes)?, false)
    }
}

pub fn verify<'a>(program: &'a Program, policy: &[u8]) -> Result<Review<'a>, Diagnostic> {
    let model = Model::parse(policy)?;
    let (ops, coverage) = inventory(program, &model);
    let abi = abi(program, &model, policy, ops)?;
    let mut findings = vec![coverage];
    if findings[0].status == Status::Checked {
        let mut search = Search::new(&model, program);
        findings.push(search.revocation());
        for scenario in &model.scenarios {
            findings.push(search.explore(scenario, true));
            findings.push(search.explore(scenario, false));
        }
    } else {
        let blocked = if findings[0].status == Status::Unsupported {
            Status::Unsupported
        } else {
            Status::Unknown
        };
        findings.push(Finding::new(
            "revocation",
            blocked,
            "coverage prerequisite failed",
        ));
        for scenario in &model.scenarios {
            for property in ["integrity", "availability"] {
                let mut f = Finding::new(property, blocked, "coverage prerequisite failed");
                f.scenario = Some(scenario.name.clone());
                f.bound = model.state_bound;
                findings.push(f);
            }
        }
    }
    Ok(Review {
        program,
        model,
        abi,
        findings,
    })
}

impl Review<'_> {
    pub(crate) fn wasm_limits(&self, program: &Program) -> Result<Limits, Diagnostic> {
        if !self.passed() || !std::ptr::eq(program, self.program) {
            return Err(invalid(
                "E_ADMISSION",
                "Wasm requires a passing review of this exact program",
            ));
        }
        Ok(LIMITS)
    }
    pub(crate) fn wasm_fixture(&self, votes: &[&str]) -> Result<crate::wasm::Fixture, Diagnostic> {
        use crate::vault::{Context, Operation};
        let m = &self.model;
        let vault = m.fresh()?;
        let grant = vault.issue(
            Operation::Transfer,
            m.initial.grant_limit,
            m.initial.expires_at,
        );
        Ok(crate::wasm::Fixture {
            vault,
            grant,
            context: Context {
                principal: m.vault.principal,
                slot: m.initial.slot,
            },
            permissions: Some(m.permissions(self.program, m.votes(votes)?)),
        })
    }
}

impl Review<'_> {
    pub(crate) fn solana_rules(&self, p: &Program) -> Result<crate::solana::Rules, Diagnostic> {
        if !self.passed() || !std::ptr::eq(self.program, p) {
            return Err(invalid(
                "E_ADMISSION",
                "Solana requires a passing review for this program",
            ));
        }
        let m = &self.model;
        if m.domains.len() != 3
            || m.domains
                .iter()
                .map(|d| d.principal)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != 3
        {
            return Err(invalid(
                "S_SUBSET",
                "three independent principal identifiers required",
            ));
        }
        let mut guards = vec![0u8; p.ast.functions.len()];
        let mut commits = 0u8;
        for mask in 0..8 {
            for (i, allowed) in m.permissions(p, mask).iter().enumerate() {
                if *allowed {
                    guards[i] |= 1 << mask;
                }
            }
            match m.attempt(p, mask, false) {
                Ok(receipt) if receipt.event.is_some() && mask.count_ones() >= 2 => {
                    commits |= 1 << mask
                }
                Err(d) if d.code == "R_GUARD" => {}
                _ => {
                    return Err(invalid(
                        "S_SUBSET",
                        "each vote set must deny or authorize one transfer with at least two votes",
                    ))
                }
            }
        }
        if commits == 0 {
            return Err(invalid("S_SUBSET", "no approved transfer"));
        }
        let ttl = m
            .initial
            .expires_at
            .checked_sub(m.initial.slot)
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid("S_SUBSET", "invalid authorization lifetime"))?;
        Ok(crate::solana::Rules {
            vault: m.vault,
            grant: m.initial.grant_limit,
            source: m.initial.source,
            destination: m.initial.destination,
            ttl,
            domains: m.domains.iter().map(|d| d.id.clone()).collect(),
            guards,
            commits,
        })
    }
}
