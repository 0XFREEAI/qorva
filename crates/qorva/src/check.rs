use crate::{syntax::*, Diagnostic, Span, MAX_LOCALS, MAX_NESTING};
use std::collections::HashMap;

pub fn check(ast: &Ast) -> Result<(), Diagnostic> {
    let mut names = HashMap::new();
    for (i, f) in ast.functions.iter().enumerate() {
        if names.insert(f.name.as_str(), i).is_some() {
            return Err(Diagnostic::new("E_DUPLICATE", "duplicate function", f.span));
        }
    }
    let main = names.get("main").ok_or_else(|| {
        Diagnostic::new("E_MAIN", "missing main function", Span { start: 0, end: 0 })
    })?;
    if !ast.functions[*main].params.is_empty() {
        return Err(Diagnostic::new(
            "E_MAIN",
            "main must have no parameters",
            ast.functions[*main].span,
        ));
    }
    let mut edges = vec![Vec::new(); ast.functions.len()];
    for (index, f) in ast.functions.iter().enumerate() {
        let mut c = Checker {
            ast,
            names: &names,
            scopes: vec![HashMap::new()],
            locals: 0,
            depth: 0,
            result: f.result,
            calls: Vec::new(),
        };
        for (n, ty, s) in &f.params {
            c.bind(n, *ty, false, *s)?;
        }
        let actual = c.block(&f.body, false)?;
        c.expect(actual, f.result, f.body.span)?;
        edges[index] = c.calls;
    }
    fn visit(
        i: usize,
        edges: &[Vec<usize>],
        marks: &mut [u8],
        ast: &Ast,
    ) -> Result<(), Diagnostic> {
        if marks[i] == 1 {
            return Err(Diagnostic::new(
                "E_RECURSION",
                "recursive call cycle is unsupported",
                ast.functions[i].span,
            ));
        }
        if marks[i] == 2 {
            return Ok(());
        }
        marks[i] = 1;
        for j in &edges[i] {
            visit(*j, edges, marks, ast)?;
        }
        marks[i] = 2;
        Ok(())
    }
    let mut marks = vec![0; edges.len()];
    for i in 0..edges.len() {
        visit(i, &edges, &mut marks, ast)?;
    }
    Ok(())
}

struct Checker<'a> {
    ast: &'a Ast,
    names: &'a HashMap<&'a str, usize>,
    scopes: Vec<HashMap<String, (Type, bool)>>,
    locals: usize,
    depth: usize,
    result: Type,
    calls: Vec<usize>,
}
impl Checker<'_> {
    fn expect(&self, got: Type, expected: Type, span: Span) -> Result<(), Diagnostic> {
        if got == expected || got == Type::Never {
            Ok(())
        } else {
            Err(Diagnostic::new(
                "E_TYPE",
                format!("expected {expected:?}, found {got:?}"),
                span,
            ))
        }
    }
    fn lookup(&self, name: &str, span: Span) -> Result<(Type, bool), Diagnostic> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name).copied())
            .ok_or_else(|| Diagnostic::new("E_NAME", format!("unknown binding '{name}'"), span))
    }
    fn bind(&mut self, n: &str, t: Type, mutable: bool, span: Span) -> Result<(), Diagnostic> {
        if self.locals >= MAX_LOCALS {
            return Err(Diagnostic::new(
                "E_LIMIT",
                "local binding limit exceeded",
                span,
            ));
        }
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(n) {
            return Err(Diagnostic::new(
                "E_DUPLICATE",
                "duplicate binding in this scope",
                span,
            ));
        }
        if t == Type::Unit || t == Type::Never {
            return Err(Diagnostic::new(
                "E_TYPE",
                "binding requires an Int or Bool value",
                span,
            ));
        }
        scope.insert(n.to_owned(), (t, mutable));
        self.locals += 1;
        Ok(())
    }
    fn block(&mut self, block: &Block, nested: bool) -> Result<Type, Diagnostic> {
        if nested {
            self.scopes.push(HashMap::new());
        }
        let mut returned = false;
        for stmt in &block.stmts {
            let ty = match stmt {
                Stmt::Let {
                    name,
                    mutable,
                    annotation,
                    value,
                    span,
                } => {
                    let actual = self.expr(*value)?;
                    if let Some(t) = annotation {
                        self.expect(actual, *t, *span)?;
                    }
                    self.bind(name, annotation.unwrap_or(actual), *mutable, *span)?;
                    actual
                }
                Stmt::Assign { name, value, span } => {
                    let (ty, mutable) = self.lookup(name, *span)?;
                    if !mutable {
                        return Err(Diagnostic::new(
                            "E_IMMUTABLE",
                            "cannot assign to immutable binding",
                            *span,
                        ));
                    }
                    let actual = self.expr(*value)?;
                    self.expect(actual, ty, *span)?;
                    actual
                }
                Stmt::Return(value) => {
                    let actual = self.expr(*value)?;
                    self.expect(actual, self.result, self.ast.nodes[*value].span)?;
                    Type::Never
                }
                Stmt::Repeat { count, body } => {
                    let actual = self.expr(*count)?;
                    self.expect(actual, Type::Int, self.ast.nodes[*count].span)?;
                    self.block(body, true)?;
                    if actual == Type::Never {
                        Type::Never
                    } else {
                        Type::Unit
                    }
                }
                Stmt::Expr(value) => self.expr(*value)?,
            };
            returned |= ty == Type::Never;
        }
        let tail = match block.tail {
            Some(id) => self.expr(id)?,
            None => Type::Unit,
        };
        if nested {
            self.scopes.pop();
        }
        Ok(if returned { Type::Never } else { tail })
    }
    fn expr(&mut self, id: Id) -> Result<Type, Diagnostic> {
        self.depth += 1;
        let Node { expr, span } = &self.ast.nodes[id];
        if self.depth > MAX_NESTING {
            return Err(Diagnostic::new(
                "E_LIMIT",
                "expression depth limit exceeded",
                *span,
            ));
        }
        let ty = match expr {
            Expr::Int(_) => Type::Int,
            Expr::Bool(_) => Type::Bool,
            Expr::Var(n) => self.lookup(n, *span)?.0,
            Expr::Unary(op, child) => {
                let t = self.expr(*child)?;
                let expected = if *op == Op::Not {
                    Type::Bool
                } else {
                    Type::Int
                };
                self.expect(t, expected, *span)?;
                if t == Type::Never {
                    Type::Never
                } else {
                    expected
                }
            }
            Expr::Binary(op, left, right) => {
                let a = self.expr(*left)?;
                let b = self.expr(*right)?;
                let equality = matches!(op, Op::Eq | Op::Ne);
                let expected = if matches!(op, Op::And | Op::Or) {
                    Type::Bool
                } else if equality && a != Type::Never {
                    a
                } else if equality && b != Type::Never {
                    b
                } else {
                    Type::Int
                };
                if expected == Type::Unit {
                    return Err(Diagnostic::new(
                        "E_TYPE",
                        "unit values cannot be compared",
                        *span,
                    ));
                }
                self.expect(a, expected, *span)?;
                self.expect(b, expected, *span)?;
                if a == Type::Never || (b == Type::Never && !matches!(op, Op::And | Op::Or)) {
                    Type::Never
                } else if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem) {
                    Type::Int
                } else {
                    Type::Bool
                }
            }
            Expr::Call(name, args) => {
                let index = *self.names.get(name.as_str()).ok_or_else(|| {
                    Diagnostic::new("E_NAME", format!("unknown function '{name}'"), *span)
                })?;
                let f = &self.ast.functions[index];
                if f.params.len() != args.len() {
                    return Err(Diagnostic::new(
                        "E_ARITY",
                        "incorrect argument count",
                        *span,
                    ));
                }
                self.calls.push(index);
                let mut diverges = false;
                for (id, (_, ty, _)) in args.iter().zip(&f.params) {
                    let actual = self.expr(*id)?;
                    self.expect(actual, *ty, self.ast.nodes[*id].span)?;
                    diverges |= actual == Type::Never;
                }
                if diverges {
                    Type::Never
                } else {
                    f.result
                }
            }
            Expr::If { condition, yes, no } => {
                let cond = self.expr(*condition)?;
                self.expect(cond, Type::Bool, *span)?;
                let a = self.block(yes, true)?;
                let b = match no {
                    Some(block) => self.block(block, true)?,
                    None => Type::Unit,
                };
                let merged = if a == Type::Never {
                    b
                } else if b == Type::Never || a == b {
                    a
                } else {
                    return Err(Diagnostic::new(
                        "E_TYPE",
                        "conditional branches must produce the same type",
                        *span,
                    ));
                };
                if cond == Type::Never {
                    Type::Never
                } else {
                    merged
                }
            }
        };
        self.depth -= 1;
        Ok(ty)
    }
}
