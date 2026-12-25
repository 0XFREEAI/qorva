//! QORVA R0. Compilation always precedes execution. No guest host interfaces.
mod check;
mod lexer;
mod parser;
mod runtime;
mod syntax;

pub use runtime::{Limits, Value};

pub const MAX_SOURCE_BYTES: usize = 262_144;
pub const MAX_TOKENS: usize = 32_768;
pub const MAX_NESTING: usize = 64;
pub const MAX_FUNCTIONS: usize = 64;
pub const MAX_LOCALS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    let ast = parser::parse(tokens)?;
    check::check(&ast)?;
    Ok(Program { ast })
}

pub fn run(program: &Program, limits: Limits) -> Result<Value, Diagnostic> {
    runtime::run(&program.ast, limits)
}
