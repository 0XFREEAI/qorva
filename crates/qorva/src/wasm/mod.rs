//! Fixed-profile, in-process Wasm compiler and differential runner.
mod emit;
mod host;
use crate::{
    policy::{digest, Review},
    qir::{self, err},
    syntax::Type,
    vault::{Context, Grant, Operation, Policy, Vault},
    Diagnostic, Limits, Program, Value,
};
use serde_json::{json, Value as Json};

pub const MAX_WASM: usize = 4 * 1024 * 1024;
#[derive(Clone, Copy)]
pub enum Profile<'a> {
    Scalar,
    Fixture,
    Guarded(&'a Review<'a>),
}
#[derive(Clone, Copy)]
pub struct Budget {
    pub fuel: u64,
    pub host_calls: u32,
    pub cancel_before_commit: bool,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            fuel: 150_000_000,
            host_calls: 4096,
            cancel_before_commit: false,
        }
    }
}
pub(crate) struct Fixture {
    pub vault: Vault,
    pub grant: Grant,
    pub context: Context,
    pub permissions: Option<Vec<bool>>,
}

pub struct Artifact<'a> {
    program: &'a Program,
    profile: Profile<'a>,
    ir: qir::Module,
    bytes: Vec<u8>,
    module: wasmtime::Module,
    limits: Limits,
}

fn validate_binary(bytes: &[u8], vault: bool) -> Result<(), Diagnostic> {
    use wasmparser::{Parser, Payload, Validator, WasmFeatures as Features};
    if bytes.len() > MAX_WASM {
        return Err(err("W_LIMIT", "oversized module"));
    }
    let invalid = |e: wasmparser::BinaryReaderError| err("W_INVALID", e.to_string());
    let features = Features::MUTABLE_GLOBAL | Features::MULTI_VALUE;
    Validator::new_with_features(features)
        .validate_all(bytes)
        .map_err(invalid)?;
    let mut imports = if vault {
        &["withdraw", "deposit", "guard"][..]
    } else {
        &[][..]
    }
    .iter()
    .enumerate();
    for section in Parser::new(0).parse_all(bytes) {
        match section.map_err(invalid)? {
            Payload::ImportSection(section) => {
                if !vault {
                    return Err(err("W_PROFILE", "scalar modules cannot import functions"));
                }
                for import in section.into_imports() {
                    let import = import.map_err(invalid)?;
                    if !imports.next().is_some_and(|(index, name)| {
                        import.module == "qorva"
                            && import.name == *name
                            && import.ty == wasmparser::TypeRef::Func(index as u32)
                    }) {
                        return Err(err("W_PROFILE", "unexpected host import"));
                    }
                }
            }
            Payload::Version { .. }
            | Payload::TypeSection(_)
            | Payload::FunctionSection(_)
            | Payload::GlobalSection(_)
            | Payload::ExportSection(_)
            | Payload::CodeSectionStart { .. }
            | Payload::CodeSectionEntry(_)
            | Payload::End(_) => {}
            _ => return Err(err("W_PROFILE", "section outside zero-memory profile")),
        }
    }
    if imports.next().is_some() {
        return Err(err("W_PROFILE", "incomplete vault import list"));
    }
    Ok(())
}

pub fn build<'a>(p: &'a Program, profile: Profile<'a>) -> Result<Artifact<'a>, Diagnostic> {
    let ir = qir::lower(p)?;
    let vault = !ir.functions[ir.entry].params.is_empty();
    let limits = match profile {
        Profile::Scalar
            if !vault
                && !p.ast.guarded()
                && p.ast
                    .resolution
                    .effects
                    .iter()
                    .all(|e| *e == Default::default()) =>
        {
            Limits::default()
        }
        Profile::Fixture if vault && !p.ast.guarded() => Limits::default(),
        Profile::Guarded(review) if vault => review.wasm_limits(p)?,
        _ => {
            return Err(err(
                "W_PROFILE",
                "wrong execution profile or missing guarded review",
            ))
        }
    };
    let bytes = emit::emit(&ir, limits, vault);
    validate_binary(&bytes, vault)?;
    let mut config = wasmtime::Config::new();
    config
        .consume_fuel(true)
        .wasm_relaxed_simd(false)
        .wasm_simd(false)
        .wasm_multi_memory(false)
        .wasm_memory64(false)
        .wasm_tail_call(false)
        .wasm_multi_value(true)
        .max_wasm_stack(512 * 1024);
    let engine = wasmtime::Engine::new(&config).map_err(|e| err("W_ENGINE", e.to_string()))?;
    let module =
        wasmtime::Module::new(&engine, &bytes).map_err(|e| err("W_ENGINE", e.to_string()))?;
    Ok(Artifact {
        program: p,
        profile,
        ir,
        bytes,
        module,
        limits,
    })
}

impl Artifact<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn qir(&self) -> &qir::Module {
        &self.ir
    }
    pub fn manifest(&self) -> Json {
        let (kind, review) = match self.profile {
            Profile::Scalar => ("scalar", None),
            Profile::Fixture => ("fixture", None),
            Profile::Guarded(r) => ("guarded", Some(digest(r.report().as_bytes()))),
        };
        let policy = match self.profile {
            Profile::Guarded(r) => &r.abi()["policy_sha256"],
            _ => &Json::Null,
        };
        let budget = Budget::default();
        let profile = json!({"name":"qorva-wasm-v1","kind":kind,"wasmtime":"52.0.1","wasmparser":"0.264.0",
            "encoder":"0.264.0","compiler":"cranelift","linear_memory_pages":0,"stack_bytes":524288,
            "fuel":budget.fuel,"host_calls":if kind=="scalar"{0}else{budget.host_calls},
            "steps":self.limits.steps,"iterations":self.limits.iterations,"call_depth":64,"expression_depth":128,
            "imports":if kind=="scalar"{vec![]}else{vec!["qorva.withdraw","qorva.deposit","qorva.guard"]}});
        json!({"schema_version":1,"qir_schema":1,"source_sha256":self.program.source_digest,
            "qir_sha256":self.ir.digest(),"wasm_sha256":digest(&self.bytes),"review_sha256":review,"policy_sha256":policy,
            "operations_sha256":digest(self.ir.operations().to_string().as_bytes()),
            "lockfile_sha256":digest(include_bytes!("../../../../Cargo.lock")),
            "profile_sha256":digest(profile.to_string().as_bytes()),"profile":profile})
    }

    /// External files have no execution authority. Validate structure and
    /// require a byte-for-byte match with local, admitted compilation.
    pub fn validate_files(
        &self,
        ir: &[u8],
        wasm: &[u8],
        manifest: &[u8],
    ) -> Result<(), Diagnostic> {
        qir::validate(self.program, ir)?;
        validate_binary(wasm, !matches!(self.profile, Profile::Scalar))?;
        if wasm != self.bytes || manifest != self.manifest().to_string().as_bytes() {
            return Err(err(
                "W_BINDING",
                "artifact or profile differs from local build",
            ));
        }
        Ok(())
    }

    fn fixture(&self, votes: &[&str]) -> Result<Option<Fixture>, Diagnostic> {
        if !votes.is_empty() && !matches!(self.profile, Profile::Guarded(_)) {
            return Err(err("W_PROFILE", "votes require a policy"));
        }
        Ok(match self.profile {
            Profile::Scalar => None,
            Profile::Guarded(r) => Some(r.wasm_fixture(votes)?),
            Profile::Fixture => {
                let policy = Policy {
                    principal: 42,
                    source: 1,
                    destination: 2,
                    asset: 7,
                    version: 1,
                    domain: 10,
                    budget: 60,
                };
                let vault = Vault::new(policy, 100, 0).unwrap();
                let grant = vault.issue(Operation::Transfer, 40, 100);
                Some(Fixture {
                    vault,
                    grant,
                    context: Context {
                        principal: 42,
                        slot: 50,
                    },
                    permissions: None,
                })
            }
        })
    }

    fn reference(&self, votes: &[&str]) -> Result<Json, Diagnostic> {
        match self.fixture(votes)? {
            None => scalar(crate::run(self.program, self.limits)),
            Some(Fixture {
                mut vault,
                grant,
                context,
                permissions,
            }) => {
                let result = vault.execute_inner(
                    self.program,
                    grant,
                    context,
                    self.limits,
                    |_| false,
                    permissions.as_deref(),
                );
                transaction(&vault, result)
            }
        }
    }
    /// Votes are symbolic host inputs. A fresh store and vault are used on every invocation.
    pub fn execute(&self, votes: &[&str], budget: Budget) -> Result<Json, Diagnostic> {
        let max = Budget::default();
        if budget.fuel > max.fuel || budget.host_calls > max.host_calls {
            return Err(err("W_LIMIT", "cannot increase profile budgets"));
        }
        let entry = &self.ir.functions[self.ir.entry];
        let span = entry.span;
        let mut host = host::Host {
            span,
            permissions: None,
            remaining: budget.host_calls,
            tx: None,
            asset: None,
            failure: None,
        };
        if let Some(Fixture {
            mut vault,
            grant,
            context,
            permissions,
        }) = self.fixture(votes)?
        {
            host.permissions = permissions;
            let result = (|| {
                host.tx = Some(vault.begin(self.program, grant, context, None)?);
                let (host, value, ok) = host::run(&self.module, host, budget)?;
                if budget.cancel_before_commit {
                    return Err(err("R_CANCELLED", "cancelled before publication"));
                }
                let tx = host
                    .tx
                    .ok_or_else(|| err("W_ENGINE", "missing working state"))?;
                vault.finish(tx, if ok { Ok(value) } else { Err(value) }, span)
            })();
            transaction(&vault, result)
        } else {
            scalar(host::run(&self.module, host, budget).map(|(_, v, _)| {
                if entry.result == Type::Bool {
                    Value::Bool(v != 0)
                } else {
                    Value::Int(v)
                }
            }))
        }
    }
    pub fn differential(&self, votes: &[&str]) -> Result<Json, Diagnostic> {
        let reference = self.reference(votes)?;
        let wasm = self.execute(votes, Budget::default())?;
        if reference != wasm {
            return Err(err(
                "W_MISMATCH",
                format!("reference={reference} wasm={wasm}"),
            ));
        }
        Ok(
            json!({"schema_version":1,"status":"matched","manifest":self.manifest(),"reference":reference,"wasm":wasm}),
        )
    }
}

fn outcome(d: Diagnostic) -> Result<Json, Diagnostic> {
    if d.code.starts_with("W_") {
        return Err(d);
    }
    Ok(
        json!({"status":if d.code=="G_ERR"{"guest_error"}else{"trap"},"code":d.code,
        "detail":(d.code=="G_ERR").then_some(d.message)}),
    )
}
fn scalar(result: Result<Value, Diagnostic>) -> Result<Json, Diagnostic> {
    match result {
        Err(d) => outcome(d),
        Ok(Value::Int(n)) => Ok(json!({"status":"returned","value":n})),
        Ok(Value::Bool(b)) => Ok(json!({"status":"returned","value":b})),
        Ok(Value::Unit) => Err(err("W_PROFILE", "unit entry unsupported")),
    }
}
fn transaction(
    vault: &Vault,
    result: Result<crate::vault::Receipt, Diagnostic>,
) -> Result<Json, Diagnostic> {
    let mut record = match result {
        Ok(r) => json!({"status":"committed","value":r.value}),
        Err(d) => outcome(d)?,
    };
    record["balances"] = json!(vault.balances());
    record["events"] = json!(vault.events());
    record["obligations"] = json!([]);
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_divergent_module_reports_both_results() {
        // Inject a different compiled module behind the private admission boundary.
        let p = crate::compile("module t fn main()->Int{42}").unwrap();
        let q = crate::compile("module t fn main()->Int{43}").unwrap();
        let mut a = build(&p, Profile::Scalar).unwrap();
        a.module = build(&q, Profile::Scalar).unwrap().module;
        let d = a.differential(&[]).unwrap_err();
        assert_eq!(d.code, "W_MISMATCH");
        assert!(d.message.contains("42") && d.message.contains("43"));
    }
}
