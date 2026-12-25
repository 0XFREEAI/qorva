use crate::{syntax::*, Diagnostic, Span, MAX_LOCALS, MAX_NESTING};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy)]
struct Binding {
    ty: Type,
    mutable: bool,
    slot: usize,
}

type Live = BTreeSet<usize>;

pub fn check(ast: &Ast) -> Result<Resolution, Diagnostic> {
    let mut types = vec![Type::Never; ast.nodes.len()];
    let mut sites = vec![None; ast.nodes.len()];
    let mut names = HashMap::new();
    for (i, f) in ast.functions.iter().enumerate() {
        if Builtin::resolve(&f.name).is_some() {
            return Err(Diagnostic::new(
                "E_DUPLICATE",
                "reserved builtin function",
                f.span,
            ));
        }
        if names.insert(f.name.as_str(), i).is_some() {
            return Err(Diagnostic::new("E_DUPLICATE", "duplicate function", f.span));
        }
    }
    let main = names.get("main").ok_or_else(|| {
        Diagnostic::new("E_MAIN", "missing main function", Span { start: 0, end: 0 })
    })?;
    let entry = &ast.functions[*main];
    if !matches!(
        (&entry.params[..], entry.result),
        ([], Type::Int | Type::Bool) | ([(_, Type::Cap, _)], Type::Result)
    ) {
        return Err(Diagnostic::new(
            "E_MAIN",
            "expected main() -> Int or Bool, or main(cap: Cap) -> Result",
            ast.functions[*main].span,
        ));
    }
    let mut edges = vec![Vec::new(); ast.functions.len()];
    let mut effects = vec![Effects::default(); ast.functions.len()];
    for (index, f) in ast.functions.iter().enumerate() {
        let mut c = Checker {
            ast,
            sites: &mut sites,
            types: &mut types,
            owner: index,
            names: &names,
            scopes: vec![BTreeMap::new()],
            live: Live::new(),
            pending: 0,
            effects: Effects::default(),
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
        effects[index] = c.effects;
    }
    fn visit(
        i: usize,
        edges: &[Vec<usize>],
        marks: &mut [u8],
        effects: &mut [Effects],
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
            visit(*j, edges, marks, effects, ast)?;
            let inherited = effects[*j];
            effects[i].include(inherited);
        }
        let f = &ast.functions[i];
        let missing = effects[i].missing(f.effects);
        if !missing.is_empty() {
            return Err(Diagnostic::new(
                "E_EFFECT",
                format!("undeclared effects in '{}': {}", f.name, missing.join(", ")),
                f.span,
            ));
        }
        marks[i] = 2;
        Ok(())
    }
    let mut marks = vec![0; edges.len()];
    for i in 0..edges.len() {
        visit(i, &edges, &mut marks, &mut effects, ast)?;
    }
    Ok(Resolution {
        sites,
        effects,
        types,
    })
}

struct Checker<'a, 's> {
    types: &'s mut [Type],
    sites: &'s mut [Option<CallSite>],
    owner: usize,
    ast: &'a Ast,
    names: &'a HashMap<&'a str, usize>,
    scopes: Vec<BTreeMap<String, Binding>>,
    live: Live,
    // Linear values already evaluated before a later argument can return early.
    pending: usize,
    effects: Effects,
    locals: usize,
    depth: usize,
    result: Type,
    calls: Vec<usize>,
}
impl Checker<'_, '_> {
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
    fn lookup(&self, name: &str, span: Span) -> Result<Binding, Diagnostic> {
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
            return Err(Diagnostic::new("E_TYPE", "binding requires a value", span));
        }
        if t.moves() {
            if mutable {
                return Err(Diagnostic::new(
                    "E_MOVE",
                    "resource bindings must be immutable",
                    span,
                ));
            }
            self.live.insert(self.locals);
        }
        scope.insert(
            n.to_owned(),
            Binding {
                ty: t,
                mutable,
                slot: self.locals,
            },
        );
        self.locals += 1;
        Ok(())
    }
    fn check_exit(&self, all: bool, span: Span) -> Result<(), Diagnostic> {
        if all && self.pending != 0 {
            return Err(Diagnostic::new(
                "E_DROP",
                "return would abandon a linear argument",
                span,
            ));
        }
        for scope in self
            .scopes
            .iter()
            .rev()
            .take(if all { self.scopes.len() } else { 1 })
        {
            for (name, b) in scope {
                if b.ty.linear() && self.live.contains(&b.slot) {
                    return Err(Diagnostic::new(
                        "E_DROP",
                        format!("unconsumed {:?} '{name}'", b.ty),
                        span,
                    ));
                }
            }
        }
        Ok(())
    }
    fn discard(&self, t: Type, span: Span) -> Result<(), Diagnostic> {
        if t.linear() {
            return Err(Diagnostic::new(
                "E_DROP",
                format!("cannot discard {t:?}"),
                span,
            ));
        }
        Ok(())
    }
    fn join(&mut self, first: (Type, Live), b: Type, span: Span) -> Result<Type, Diagnostic> {
        let (a, live) = first;
        if a == Type::Never {
            return Ok(b);
        }
        if b == Type::Never {
            self.live = live;
            return Ok(a);
        }
        if a != b {
            return Err(Diagnostic::new(
                "E_TYPE",
                "branches must produce the same type",
                span,
            ));
        }
        if self.live != live {
            return Err(Diagnostic::new(
                "E_JOIN",
                "resource state differs across paths",
                span,
            ));
        }
        Ok(a)
    }
    fn arm(&mut self, arm: &Arm) -> Result<Type, Diagnostic> {
        self.scopes.push(BTreeMap::new());
        self.bind(&arm.binding.0, Type::Int, false, arm.binding.1)?;
        let ty = self.block(&arm.body, false)?;
        self.pop_scope();
        Ok(ty)
    }
    fn pop_scope(&mut self) {
        for b in self.scopes.pop().unwrap().values() {
            self.live.remove(&b.slot);
        }
    }
    fn block(&mut self, block: &Block, nested: bool) -> Result<Type, Diagnostic> {
        if nested {
            self.scopes.push(BTreeMap::new());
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
                    let Binding { ty, mutable, .. } = self.lookup(name, *span)?;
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
                    if actual != Type::Never {
                        self.check_exit(true, self.ast.nodes[*value].span)?;
                    }
                    Type::Never
                }
                Stmt::Repeat { count, body } => {
                    let actual = self.expr(*count)?;
                    self.expect(actual, Type::Int, self.ast.nodes[*count].span)?;
                    let before = self.live.clone();
                    let iteration = self.block(body, true)?;
                    self.discard(iteration, body.span)?;
                    if iteration != Type::Never && before != self.live {
                        return Err(Diagnostic::new(
                            "E_JOIN",
                            "repeat must preserve outer resources",
                            body.span,
                        ));
                    }
                    self.live = before;
                    if actual == Type::Never {
                        Type::Never
                    } else {
                        Type::Unit
                    }
                }
                Stmt::Expr(value) => {
                    let ty = self.expr(*value)?;
                    self.discard(ty, self.ast.nodes[*value].span)?;
                    ty
                }
            };
            returned |= ty == Type::Never;
        }
        let tail = match block.tail {
            Some(id) => self.expr(id)?,
            None => Type::Unit,
        };
        if !returned && tail != Type::Never {
            self.check_exit(false, block.span)?;
        }
        if nested {
            self.pop_scope();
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
            Expr::Var(n) => {
                let b = self.lookup(n, *span)?;
                if b.ty.moves() && !self.live.remove(&b.slot) {
                    return Err(Diagnostic::new(
                        "E_MOVE",
                        format!("'{n}' was already moved"),
                        *span,
                    ));
                }
                b.ty
            }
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
                let short = matches!(op, Op::And | Op::Or);
                let before = short.then(|| self.live.clone());
                let b = self.expr(*right)?;
                if let Some(live) = before {
                    if b != Type::Never && live != self.live {
                        return Err(Diagnostic::new(
                            "E_JOIN",
                            "short circuit would skip a resource move",
                            *span,
                        ));
                    }
                    self.live = live;
                }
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
                if expected == Type::Unit || expected.moves() {
                    return Err(Diagnostic::new(
                        "E_TYPE",
                        "only Int and Bool can be compared",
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
            Expr::Call(name, args) => self.call(id, name, args, *span)?,
            Expr::If { condition, yes, no } => {
                let cond = self.expr(*condition)?;
                self.expect(cond, Type::Bool, *span)?;
                let before = self.live.clone();
                let a = self.block(yes, true)?;
                let after = std::mem::replace(&mut self.live, before);
                let b = match no {
                    Some(block) => self.block(block, true)?,
                    None => Type::Unit,
                };
                let joined = self.join((a, after), b, *span)?;
                if cond == Type::Never {
                    Type::Never
                } else {
                    joined
                }
            }
            Expr::Match { input, ok, err } => {
                let t = self.expr(*input)?;
                self.expect(t, Type::Result, *span)?;
                let before = self.live.clone();
                let a = self.arm(ok)?;
                let after = std::mem::replace(&mut self.live, before);
                let b = self.arm(err)?;
                let joined = self.join((a, after), b, *span)?;
                if t == Type::Never {
                    Type::Never
                } else {
                    joined
                }
            }
        };
        self.types[id] = ty;
        self.depth -= 1;
        Ok(ty)
    }

    fn call(&mut self, id: Id, name: &str, args: &[Id], span: Span) -> Result<Type, Diagnostic> {
        let (params, result, target): (Vec<Type>, _, _) = if let Some(op) = Builtin::resolve(name) {
            let (params, result, effects) = op.signature();
            self.effects.include(effects);
            (params.to_vec(), result, Target::Builtin(op))
        } else {
            let index = *self.names.get(name).ok_or_else(|| {
                Diagnostic::new("E_NAME", format!("unknown function '{name}'"), span)
            })?;
            self.calls.push(index);
            let f = &self.ast.functions[index];
            (
                f.params.iter().map(|p| p.1).collect(),
                f.result,
                Target::Function(index),
            )
        };
        self.sites[id] = Some(CallSite {
            owner: self.owner,
            target,
        });
        if params.len() != args.len() {
            return Err(Diagnostic::new("E_ARITY", "incorrect argument count", span));
        }
        let saved = self.pending;
        let mut diverges = false;
        for (id, expected) in args.iter().zip(params) {
            let actual = self.expr(*id)?;
            self.expect(actual, expected, self.ast.nodes[*id].span)?;
            self.pending += usize::from(actual.linear());
            diverges |= actual == Type::Never;
        }
        self.pending = saved;
        Ok(if diverges { Type::Never } else { result })
    }
}
