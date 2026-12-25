use crate::Span;

pub type Id = usize;
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Bool,
    Asset,
    Cap,
    Result,
    Unit,
    Never,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(serde::Serialize, Debug)]
pub struct Ast {
    pub functions: Vec<Function>,
    pub nodes: Vec<Node>,
    pub resolution: Resolution,
}
#[derive(serde::Serialize, Debug)]
pub struct Function {
    pub name: String,
    pub params: Vec<(String, Type, Span)>,
    pub result: Type,
    pub effects: Effects,
    pub guard: Option<Guard>,
    pub body: Block,
    pub span: Span,
}
#[derive(serde::Serialize, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Id>,
    pub span: Span,
}
#[derive(serde::Serialize, Debug)]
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
#[derive(serde::Serialize, Debug)]
pub struct Node {
    pub expr: Expr,
    pub span: Span,
}
#[derive(serde::Serialize, Debug)]
pub enum Expr {
    Int(i64),
    Bool(bool),
    Var(String),
    Unary(Op, Id),
    Binary(Op, Id, Id),
    Call(String, Vec<Id>),
    Match {
        input: Id,
        ok: Arm,
        err: Arm,
    },
    If {
        condition: Id,
        yes: Block,
        no: Option<Block>,
    },
}

#[derive(serde::Serialize, Debug)]
pub struct Arm {
    pub binding: (String, Span),
    pub body: Block,
}

impl Type {
    pub fn moves(self) -> bool {
        matches!(self, Self::Asset | Self::Cap | Self::Result)
    }
    pub fn linear(self) -> bool {
        matches!(self, Self::Asset | Self::Result)
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Effects(u8);

impl Effects {
    const NAMES: [&str; 4] = ["read", "write", "move", "spend"];
    pub fn insert(&mut self, name: &str) -> bool {
        let Some(i) = Self::NAMES.iter().position(|n| *n == name) else {
            return false;
        };
        if self.0 & (1 << i) != 0 {
            return false;
        }
        self.0 |= 1 << i;
        true
    }
    pub fn include(&mut self, other: Self) {
        self.0 |= other.0;
    }
    pub fn missing(self, declared: Self) -> Vec<&'static str> {
        Self::NAMES
            .iter()
            .enumerate()
            .filter_map(|(i, n)| ((self.0 & !declared.0) & (1 << i) != 0).then_some(*n))
            .collect()
    }
}

#[derive(serde::Serialize, Debug, Clone, Copy)]
pub enum Builtin {
    Withdraw,
    Deposit,
    Ok,
    Err,
}

impl Builtin {
    pub fn resolve(name: &str) -> Option<Self> {
        Some(match name {
            "withdraw" => Self::Withdraw,
            "deposit" => Self::Deposit,
            "ok" => Self::Ok,
            "err" => Self::Err,
            _ => return None,
        })
    }
    pub fn signature(self) -> (&'static [Type], Type, Effects) {
        use Type::*;
        match self {
            Self::Withdraw => (&[Cap, Int, Int, Int], Asset, Effects(0b1111)),
            Self::Deposit => (&[Asset, Int], Int, Effects(0b0111)),
            Self::Ok | Self::Err => (&[Int], Result, Effects::default()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    pub policy: String,
    pub rule: String,
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub enum Target {
    Function(usize),
    Builtin(Builtin),
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct CallSite {
    pub owner: usize,
    pub target: Target,
}

impl Ast {
    pub fn guarded(&self) -> bool {
        self.functions.iter().any(|f| f.guard.is_some())
    }
}

#[derive(Debug, Default, serde::Serialize)]
pub struct Resolution {
    #[serde(skip)]
    pub types: Vec<Type>,
    pub sites: Vec<Option<CallSite>>,
    pub effects: Vec<Effects>,
}
