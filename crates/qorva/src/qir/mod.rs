//! Structured register IR. Only validated and source-bound modules reach codegen.
mod lower;
mod validate;
use crate::{
    syntax::{Effects, Guard, Op, Type},
    Diagnostic, Program, Span,
};
use serde::{Deserialize, Serialize};

pub const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    schema: u32,
    source_sha256: String,
    pub(crate) entry: usize,
    pub(crate) functions: Vec<Function>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Function {
    pub name: String,
    pub span: Span,
    pub params: Vec<Type>,
    pub result: Type,
    pub guard: Option<Guard>,
    pub effects: Effects,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Block {
    pub span: Span,
    pub payload: Option<usize>,
    pub code: Vec<Inst>,
    pub exit: Exit,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Exit {
    Yield(Option<usize>),
    Return(usize),
    Diverge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Inst {
    pub span: Span,
    pub out: Option<usize>,
    pub ty: Type,
    pub op: Code,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Code {
    Step,
    Enter,
    Leave,
    Int(i64),
    Bool(bool),
    Read(usize),
    Bind(usize, bool),
    Set(usize, usize),
    Discard(usize),
    Unary(Op, usize),
    Binary(Op, usize, usize),
    Call(usize, Vec<usize>),
    If(usize, usize, usize),
    Match(usize, usize, usize),
    Repeat(usize, usize),
    Pack(usize, bool),
    Withdraw([usize; 4]),
    Deposit([usize; 2]),
}

pub(crate) fn err(code: &'static str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(code, message, Span { start: 0, end: 0 })
}

impl Module {
    /// Inventory the entry, guarded functions and concrete state operations
    /// remaining after lowering. IDs are local to the QIR digest.
    pub fn operations(&self) -> serde_json::Value {
        use serde_json::json;
        let mut sites = Vec::new();
        for (id, f) in self.functions.iter().enumerate() {
            if id == self.entry || f.guard.is_some() {
                sites.push(
                    json!({"kind":if id == self.entry {"entry"} else {"guarded_call"},
                    "function":id,"guard":f.guard,"span":f.span}),
                );
            }
            for (block, b) in f.blocks.iter().enumerate() {
                for (instruction, ins) in b.code.iter().enumerate() {
                    let kind = match ins.op {
                        Code::Withdraw(_) => "withdraw",
                        Code::Deposit(_) => "deposit",
                        _ => continue,
                    };
                    sites.push(json!({"kind":kind,"function":id,"block":block,
                        "instruction":instruction,"guard":f.guard,"span":ins.span}));
                }
            }
        }
        serde_json::Value::Array(sites)
    }

    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("flat QIR records")
    }
    pub fn digest(&self) -> String {
        crate::policy::digest(&self.encode())
    }
}

/// Independently check the graph, then compare with canonical lowering.
/// The structural pass never invokes the source checker or lowering pass.
pub fn validate(program: &Program, bytes: &[u8]) -> Result<Module, Diagnostic> {
    if bytes.len() > MAX_BYTES {
        return Err(err("Q_LIMIT", "oversized QIR"));
    }
    let m: Module = serde_json::from_slice(bytes).map_err(|e| err("Q_FORMAT", e.to_string()))?;
    validate::check(&m, program)?;
    if m.encode() != bytes || m != lower::module(program) {
        return Err(err("Q_BINDING", "noncanonical QIR or source mismatch"));
    }
    Ok(m)
}

pub fn lower(program: &Program) -> Result<Module, Diagnostic> {
    let m = lower::module(program);
    validate::check(&m, program)?;
    if m.encode().len() > MAX_BYTES {
        return Err(err("Q_LIMIT", "oversized QIR"));
    }
    Ok(m)
}

#[cfg(test)]
mod tests;
