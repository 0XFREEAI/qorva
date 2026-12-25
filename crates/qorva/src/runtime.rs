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
enum Flow {
    Value(Value),
    Return(Value),
}
macro_rules! value {
    ($x:expr) => {
        match $x? {
            Flow::Value(v) => v,
            Flow::Return(v) => return Ok(Flow::Return(v)),
        }
    };
}
type Scopes = Vec<HashMap<String, Value>>;

pub fn run(ast: &Ast, limits: Limits) -> Result<Value, Diagnostic> {
    let mut r = Runtime {
        ast,
        limits,
        fuel: limits.steps,
        depth: 0,
        expression_depth: 0,
    };
    let i = ast.functions.iter().position(|f| f.name == "main").unwrap();
    r.call(i, Vec::new(), ast.functions[i].span)
}
struct Runtime<'a> {
    ast: &'a Ast,
    limits: Limits,
    fuel: u64,
    depth: usize,
    expression_depth: usize,
}
impl Runtime<'_> {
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
    fn call(&mut self, index: usize, args: Vec<Value>, span: Span) -> Result<Value, Diagnostic> {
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
                    let Value::Int(n) = value!(self.expr(*count, scopes)) else {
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
            None => Ok(Flow::Value(Value::Unit)),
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
            Expr::Int(n) => Value::Int(*n),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::Var(n) => *scopes.iter().rev().find_map(|s| s.get(n)).unwrap(),
            Expr::Unary(op, child) => {
                let v = value!(self.expr(*child, scopes));
                match (op, v) {
                    (Op::Not, Value::Bool(b)) => Value::Bool(!b),
                    (Op::Neg, Value::Int(n)) => Value::Int(n.checked_neg().ok_or_else(|| {
                        Diagnostic::new("R_OVERFLOW", "integer negation overflow", node.span)
                    })?),
                    _ => unreachable!(),
                }
            }
            Expr::Binary(op, left, right) => {
                let a = value!(self.expr(*left, scopes));
                if (*op == Op::And && a == Value::Bool(false))
                    || (*op == Op::Or && a == Value::Bool(true))
                {
                    return Ok(Flow::Value(a));
                }
                let b = value!(self.expr(*right, scopes));
                match (op, a, b) {
                    (Op::Eq, a, b) => Value::Bool(a == b),
                    (Op::Ne, a, b) => Value::Bool(a != b),
                    (Op::And | Op::Or, Value::Bool(_), Value::Bool(b)) => Value::Bool(b),
                    (Op::Lt, Value::Int(a), Value::Int(b)) => Value::Bool(a < b),
                    (Op::Le, Value::Int(a), Value::Int(b)) => Value::Bool(a <= b),
                    (Op::Gt, Value::Int(a), Value::Int(b)) => Value::Bool(a > b),
                    (Op::Ge, Value::Int(a), Value::Int(b)) => Value::Bool(a >= b),
                    (op, Value::Int(a), Value::Int(b)) => {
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
                        Value::Int(result.ok_or_else(|| {
                            Diagnostic::new("R_OVERFLOW", "integer arithmetic overflow", node.span)
                        })?)
                    }
                    _ => unreachable!(),
                }
            }
            Expr::If { condition, yes, no } => {
                let Value::Bool(b) = value!(self.expr(*condition, scopes)) else {
                    unreachable!()
                };
                return if b {
                    self.block(yes, scopes)
                } else if let Some(block) = no {
                    self.block(block, scopes)
                } else {
                    Ok(Flow::Value(Value::Unit))
                };
            }
            Expr::Call(name, args) => {
                let mut values = Vec::new();
                for arg in args {
                    values.push(value!(self.expr(*arg, scopes)));
                }
                let index = self
                    .ast
                    .functions
                    .iter()
                    .position(|f| f.name == *name)
                    .unwrap();
                self.call(index, values, node.span)?
            }
        };
        Ok(Flow::Value(v))
    }
}
