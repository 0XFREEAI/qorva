use crate::{syntax::*, Diagnostic, Span};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Bool(bool),
    Unit,
}
impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Int(n) => write!(f, "{n}"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::Unit => write!(f, "()"),
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub steps: u64,
    pub iterations: u64,
    pub call_depth: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            steps: 1_000_000,
            iterations: 10_000,
            call_depth: 64,
        }
    }
}
use crate::vault::{Asset, Transaction};

// Unlike the public scalar API, guest resources cannot be cloned or copied.
#[derive(Debug, PartialEq, Eq)]
enum Datum {
    Int(i64),
    Bool(bool),
    Unit,
    Asset(Asset),
    Cap,
    Result(Result<i64, i64>),
}

enum Flow {
    Value(Datum),
    Return(Datum),
}
macro_rules! value {
    ($x:expr) => {
        match $x? {
            Flow::Value(v) => v,
            Flow::Return(v) => return Ok(Flow::Return(v)),
        }
    };
}
type Scopes = Vec<HashMap<String, Datum>>;

pub fn run(ast: &Ast, limits: Limits) -> Result<Value, Diagnostic> {
    let entry = ast.functions.iter().find(|f| f.name == "main").unwrap();
    if ast.guarded() {
        return Err(Diagnostic::new(
            "R_AUTH_REQUIRED",
            "guarded programs require strict vault admission",
            entry.span,
        ));
    }
    if !entry.params.is_empty() {
        return Err(Diagnostic::new(
            "R_PROFILE",
            "use simulate for a vault entry",
            entry.span,
        ));
    }
    match invoke(ast, limits, None, Vec::new(), None)? {
        Datum::Int(n) => Ok(Value::Int(n)),
        Datum::Bool(b) => Ok(Value::Bool(b)),
        _ => unreachable!(),
    }
}

pub(crate) fn simulate(
    ast: &Ast,
    limits: Limits,
    tx: &mut Transaction<'_>,
    permissions: Option<&[bool]>,
) -> Result<Result<i64, i64>, Diagnostic> {
    let Datum::Result(result) = invoke(ast, limits, Some(tx), vec![Datum::Cap], permissions)?
    else {
        unreachable!()
    };
    Ok(result)
}

fn invoke(
    ast: &Ast,
    limits: Limits,
    tx: Option<&mut Transaction<'_>>,
    args: Vec<Datum>,
    permissions: Option<&[bool]>,
) -> Result<Datum, Diagnostic> {
    let mut r = Runtime {
        permissions,
        tx,
        ast,
        limits,
        fuel: limits.steps,
        depth: 0,
        expression_depth: 0,
    };
    let i = ast.functions.iter().position(|f| f.name == "main").unwrap();
    r.call(i, args, ast.functions[i].span)
}
struct Runtime<'a, 't> {
    tx: Option<&'a mut Transaction<'t>>,
    ast: &'a Ast,
    permissions: Option<&'a [bool]>,
    limits: Limits,
    fuel: u64,
    depth: usize,
    expression_depth: usize,
}
impl Runtime<'_, '_> {
    fn authorize(&self, owner: usize, span: Span, protected: bool) -> Result<(), Diagnostic> {
        if let Some(permissions) = self.permissions {
            let f = &self.ast.functions[owner];
            if (protected || f.guard.is_some())
                && (f.guard.is_none() || permissions.get(owner) != Some(&true))
            {
                return Err(Diagnostic::new(
                    "R_GUARD",
                    format!("approval denied in '{}'", f.name),
                    span,
                ));
            }
        }
        Ok(())
    }

    fn tick(&mut self, span: Span) -> Result<(), Diagnostic> {
        if self.fuel == 0 {
            return Err(Diagnostic::new(
                "R_FUEL",
                "execution step limit exceeded",
                span,
            ));
        }
        self.fuel -= 1;
        Ok(())
    }
    fn call(&mut self, index: usize, args: Vec<Datum>, span: Span) -> Result<Datum, Diagnostic> {
        // Clamp the embedding API's depth setting to the supported host stack bound.
        if self.depth >= self.limits.call_depth.min(64) {
            return Err(Diagnostic::new(
                "R_DEPTH",
                "call depth limit exceeded",
                span,
            ));
        }
        self.tick(span)?;
        self.depth += 1;
        let f = &self.ast.functions[index];
        self.authorize(index, f.span, f.name == "main")?;
        let mut scopes = vec![f
            .params
            .iter()
            .zip(args)
            .map(|((n, _, _), v)| (n.clone(), v))
            .collect()];
        let result = self.block(&f.body, &mut scopes);
        self.depth -= 1;
        match result? {
            Flow::Value(v) | Flow::Return(v) => Ok(v),
        }
    }
    fn block(&mut self, block: &Block, scopes: &mut Scopes) -> Result<Flow, Diagnostic> {
        scopes.push(HashMap::new());
        let result = self.block_inner(block, scopes);
        scopes.pop();
        result
    }
    fn block_inner(&mut self, block: &Block, scopes: &mut Scopes) -> Result<Flow, Diagnostic> {
        self.tick(block.span)?;
        for stmt in &block.stmts {
            self.tick(block.span)?;
            match stmt {
                Stmt::Let { name, value, .. } => {
                    let v = value!(self.expr(*value, scopes));
                    scopes.last_mut().unwrap().insert(name.clone(), v);
                }
                Stmt::Assign { name, value, .. } => {
                    let v = value!(self.expr(*value, scopes));
                    *scopes
                        .iter_mut()
                        .rev()
                        .find_map(|s| s.get_mut(name))
                        .unwrap() = v;
                }
                Stmt::Return(id) => {
                    let v = value!(self.expr(*id, scopes));
                    return Ok(Flow::Return(v));
                }
                Stmt::Expr(id) => {
                    value!(self.expr(*id, scopes));
                }
                Stmt::Repeat { count, body } => {
                    let Datum::Int(n) = value!(self.expr(*count, scopes)) else {
                        unreachable!()
                    };
                    if n < 0 || n as u64 > self.limits.iterations {
                        return Err(Diagnostic::new(
                            "R_ITERATIONS",
                            "repeat count outside configured bounds",
                            self.ast.nodes[*count].span,
                        ));
                    }
                    for _ in 0..n {
                        value!(self.block(body, scopes));
                    }
                }
            }
        }
        match block.tail {
            Some(id) => self.expr(id, scopes),
            None => Ok(Flow::Value(Datum::Unit)),
        }
    }
    fn expr(&mut self, id: Id, scopes: &mut Scopes) -> Result<Flow, Diagnostic> {
        if self.expression_depth >= 128 {
            return Err(Diagnostic::new(
                "R_DEPTH",
                "combined evaluation depth limit exceeded",
                self.ast.nodes[id].span,
            ));
        }
        self.expression_depth += 1;
        let result = self.expr_inner(id, scopes);
        self.expression_depth -= 1;
        result
    }
    fn expr_inner(&mut self, id: Id, scopes: &mut Scopes) -> Result<Flow, Diagnostic> {
        let node = &self.ast.nodes[id];
        self.tick(node.span)?;
        let v = match &node.expr {
            Expr::Int(n) => Datum::Int(*n),
            Expr::Bool(b) => Datum::Bool(*b),
            Expr::Var(n) => {
                let v = scopes.iter_mut().rev().find_map(|s| s.get_mut(n)).unwrap();
                match v {
                    Datum::Int(i) => Datum::Int(*i),
                    Datum::Bool(b) => Datum::Bool(*b),
                    Datum::Unit => {
                        return Err(Diagnostic::new(
                            "R_MOVED",
                            "resource has already moved",
                            node.span,
                        ))
                    }
                    _ => std::mem::replace(v, Datum::Unit),
                }
            }
            Expr::Unary(op, child) => {
                let v = value!(self.expr(*child, scopes));
                match (op, v) {
                    (Op::Not, Datum::Bool(b)) => Datum::Bool(!b),
                    (Op::Neg, Datum::Int(n)) => Datum::Int(n.checked_neg().ok_or_else(|| {
                        Diagnostic::new("R_OVERFLOW", "integer negation overflow", node.span)
                    })?),
                    _ => unreachable!(),
                }
            }
            Expr::Binary(op, left, right) => {
                let a = value!(self.expr(*left, scopes));
                if (*op == Op::And && a == Datum::Bool(false))
                    || (*op == Op::Or && a == Datum::Bool(true))
                {
                    return Ok(Flow::Value(a));
                }
                let b = value!(self.expr(*right, scopes));
                match (op, a, b) {
                    (Op::Eq, a, b) => Datum::Bool(a == b),
                    (Op::Ne, a, b) => Datum::Bool(a != b),
                    (Op::And | Op::Or, Datum::Bool(_), Datum::Bool(b)) => Datum::Bool(b),
                    (Op::Lt, Datum::Int(a), Datum::Int(b)) => Datum::Bool(a < b),
                    (Op::Le, Datum::Int(a), Datum::Int(b)) => Datum::Bool(a <= b),
                    (Op::Gt, Datum::Int(a), Datum::Int(b)) => Datum::Bool(a > b),
                    (Op::Ge, Datum::Int(a), Datum::Int(b)) => Datum::Bool(a >= b),
                    (op, Datum::Int(a), Datum::Int(b)) => {
                        if matches!(op, Op::Div | Op::Rem) && b == 0 {
                            return Err(Diagnostic::new(
                                "R_ZERO",
                                "division or remainder by zero",
                                node.span,
                            ));
                        }
                        let result = match op {
                            Op::Add => a.checked_add(b),
                            Op::Sub => a.checked_sub(b),
                            Op::Mul => a.checked_mul(b),
                            Op::Div => a.checked_div(b),
                            Op::Rem => a.checked_rem(b),
                            _ => unreachable!(),
                        };
                        Datum::Int(result.ok_or_else(|| {
                            Diagnostic::new("R_OVERFLOW", "integer arithmetic overflow", node.span)
                        })?)
                    }
                    _ => unreachable!(),
                }
            }
            Expr::If { condition, yes, no } => {
                let Datum::Bool(b) = value!(self.expr(*condition, scopes)) else {
                    unreachable!()
                };
                return if b {
                    self.block(yes, scopes)
                } else if let Some(block) = no {
                    self.block(block, scopes)
                } else {
                    Ok(Flow::Value(Datum::Unit))
                };
            }
            Expr::Match { input, ok, err } => {
                let Datum::Result(r) = value!(self.expr(*input, scopes)) else {
                    unreachable!()
                };
                let (arm, v) = match r {
                    Ok(v) => (ok, v),
                    Err(v) => (err, v),
                };
                scopes.push(HashMap::from([(arm.binding.0.clone(), Datum::Int(v))]));
                let flow = self.block_inner(&arm.body, scopes);
                scopes.pop();
                return flow;
            }
            Expr::Call(_, args) => {
                let mut values = Vec::new();
                for arg in args {
                    values.push(value!(self.expr(*arg, scopes)));
                }
                let site = self.ast.resolution.sites[id].expect("type checked call");
                match site.target {
                    Target::Function(index) => self.call(index, values, node.span)?,
                    Target::Builtin(op) => {
                        match op {
                            Builtin::Withdraw | Builtin::Deposit => {
                                self.authorize(site.owner, node.span, true)?
                            }
                            Builtin::Ok | Builtin::Err => {}
                        }
                        self.builtin(op, values, node.span)?
                    }
                }
            }
        };
        Ok(Flow::Value(v))
    }

    fn builtin(&mut self, op: Builtin, args: Vec<Datum>, span: Span) -> Result<Datum, Diagnostic> {
        self.tick(span)?;
        let mut it = args.into_iter();
        let mut next = || it.next().expect("checked arity");
        let tx = || {
            Diagnostic::new(
                "R_PROFILE",
                "vault access requires host authorization",
                span,
            )
        };
        match op {
            Builtin::Withdraw => {
                let (Datum::Cap, Datum::Int(source), Datum::Int(asset), Datum::Int(amount)) =
                    (next(), next(), next(), next())
                else {
                    unreachable!()
                };
                self.tx
                    .as_mut()
                    .ok_or_else(tx)?
                    .withdraw(source, asset, amount, span)
                    .map(Datum::Asset)
            }
            Builtin::Deposit => {
                let (Datum::Asset(funds), Datum::Int(destination)) = (next(), next()) else {
                    unreachable!()
                };
                self.tx
                    .as_mut()
                    .ok_or_else(tx)?
                    .deposit(funds, destination, span)
                    .map(Datum::Int)
            }
            Builtin::Ok | Builtin::Err => {
                let Datum::Int(n) = next() else {
                    unreachable!()
                };
                Ok(Datum::Result(if matches!(op, Builtin::Ok) {
                    Ok(n)
                } else {
                    Err(n)
                }))
            }
        }
    }
}
