use crate::Span;

pub type Id = usize;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Bool,
    Unit,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Neg,
    Not,
}

#[derive(Debug)]
pub struct Ast {
    pub functions: Vec<Function>,
    pub nodes: Vec<Node>,
}
#[derive(Debug)]
pub struct Function {
    pub name: String,
    pub params: Vec<(String, Type, Span)>,
    pub result: Type,
    pub body: Block,
    pub span: Span,
}
#[derive(Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Id>,
    pub span: Span,
}
#[derive(Debug)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        annotation: Option<Type>,
        value: Id,
        span: Span,
    },
    Assign {
        name: String,
        value: Id,
        span: Span,
    },
    Return(Id),
    Repeat {
        count: Id,
        body: Block,
    },
    Expr(Id),
}
#[derive(Debug)]
pub struct Node {
    pub expr: Expr,
    pub span: Span,
}
#[derive(Debug)]
pub enum Expr {
    Int(i64),
    Bool(bool),
    Var(String),
    Unary(Op, Id),
    Binary(Op, Id, Id),
    Call(String, Vec<Id>),
    If {
        condition: Id,
        yes: Block,
        no: Option<Block>,
    },
}
