//! QORVA compiler, reference interpreter, Wasm backend and simulated vault.
mod check;
mod lexer;
mod parser;
pub mod policy;
pub mod qir;
mod runtime;
pub mod solana;
mod syntax;
pub mod vault;
pub mod wasm;

pub use policy::migration;
pub use runtime::{Limits, Value};

pub const MAX_SOURCE_BYTES: usize = 262_144;
pub const MAX_TOKENS: usize = 32_768;
pub const MAX_NESTING: usize = 64;
pub const MAX_FUNCTIONS: usize = 64;
pub const MAX_LOCALS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub(crate) fn new(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            code,
            message: message.into(),
            span,
        }
    }
    pub fn location(&self, source: &str) -> (usize, usize) {
        let mut offset = self.span.start.min(source.len());
        while !source.is_char_boundary(offset) {
            offset -= 1;
        }
        let prefix = &source[..offset];
        (
            prefix.bytes().filter(|b| *b == b'\n').count() + 1,
            prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1,
        )
    }
}

/// Only the checked compiler pipeline can construct this type.
#[derive(Debug)]
pub struct Program {
    pub(crate) ast: syntax::Ast,
    source_digest: String,
    source_len: usize,
}

pub fn compile(source: &str) -> Result<Program, Diagnostic> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(Diagnostic::new(
            "E_LIMIT",
            "source size limit exceeded",
            Span { start: 0, end: 0 },
        ));
    }
    let tokens = lexer::lex(source)?;
    let mut ast = parser::parse(tokens)?;
    ast.resolution = check::check(&ast)?;
    Ok(Program {
        ast,
        source_len: source.len(),
        source_digest: policy::digest(source.as_bytes()),
    })
}

pub fn run(program: &Program, limits: Limits) -> Result<Value, Diagnostic> {
    runtime::run(&program.ast, limits)
}
