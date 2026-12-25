use super::*;
use crate::syntax::{self as ast, Builtin, Expr, Stmt, Target};
use std::collections::HashMap;

pub(super) fn module(p: &Program) -> Module {
    let tree = &p.ast;
    let functions = tree
        .functions
        .iter()
        .enumerate()
        .map(|(index, f)| {
            let mut lower = Lower {
                tree,
                blocks: vec![],
                next: f.params.len(),
                names: f
                    .params
                    .iter()
                    .enumerate()
                    .map(|(r, (n, _, _))| (n.as_str(), r))
                    .collect(),
            };
            lower.region(&f.body, None, true, false);
            Function {
                name: f.name.clone(),
                span: f.span,
                params: f.params.iter().map(|p| p.1).collect(),
                result: f.result,
                guard: f.guard.clone(),
                effects: tree.resolution.effects[index],
                blocks: lower.blocks,
            }
        })
        .collect();
    Module {
        schema: 1,
        source_sha256: p.source_digest.clone(),
        entry: tree
            .functions
            .iter()
            .position(|f| f.name == "main")
            .unwrap(),
        functions,
    }
}

struct Lower<'a> {
    tree: &'a ast::Ast,
    blocks: Vec<Block>,
    next: usize,
    names: HashMap<&'a str, usize>,
}

impl<'a> Lower<'a> {
    fn register(&mut self) -> usize {
        let r = self.next;
        self.next += 1;
        r
    }
    fn block(&mut self, span: Span, payload: Option<usize>) -> usize {
        let id = self.blocks.len();
        self.blocks.push(Block {
            span,
            payload,
            code: vec![],
            exit: Exit::Yield(None),
        });
        id
    }
    fn emit(&mut self, b: usize, span: Span, ty: Type, op: Code) -> Option<usize> {
        let out = (!matches!(ty, Type::Unit | Type::Never)).then(|| self.register());
        self.blocks[b].code.push(Inst { span, ty, out, op });
        if ty == Type::Never {
            self.blocks[b].exit = Exit::Diverge;
        }
        out
    }
    fn continuing(&self, b: usize) -> bool {
        matches!(self.blocks[b].exit, Exit::Yield(_))
    }
    fn unit(&mut self, b: usize, span: Span, op: Code) {
        self.emit(b, span, Type::Unit, op);
    }
    fn region(
        &mut self,
        body: &'a ast::Block,
        payload: Option<&'a str>,
        root: bool,
        loop_body: bool,
    ) -> usize {
        let outer = self.names.clone();
        let input = payload.map(|n| {
            let r = self.register();
            self.names.insert(n, r);
            r
        });
        let b = self.block(body.span, input);
        self.unit(b, body.span, Code::Step);
        for stmt in &body.stmts {
            if !self.continuing(b) {
                break;
            }
            self.unit(b, body.span, Code::Step);
            match stmt {
                Stmt::Let {
                    name,
                    value,
                    mutable,
                    span,
                    ..
                } => {
                    if let Some(v) = self.expr(b, *value) {
                        let ty = self.tree.resolution.types[*value];
                        let r = self.emit(b, *span, ty, Code::Bind(v, *mutable)).unwrap();
                        self.names.insert(name, r);
                    }
                }
                Stmt::Assign { name, value, span } => {
                    if let Some(v) = self.expr(b, *value) {
                        self.unit(b, *span, Code::Set(self.names[name.as_str()], v));
                    }
                }
                Stmt::Return(id) => {
                    if let Some(v) = self.expr(b, *id) {
                        self.blocks[b].exit = Exit::Return(v);
                    }
                }
                Stmt::Expr(id) => {
                    if let Some(v) = self.expr(b, *id) {
                        self.unit(b, self.tree.nodes[*id].span, Code::Discard(v));
                    }
                }
                Stmt::Repeat { count, body } => {
                    if let Some(n) = self.expr(b, *count) {
                        let child = self.region(body, None, false, true);
                        self.unit(b, self.tree.nodes[*count].span, Code::Repeat(n, child));
                    }
                }
            }
        }
        if self.continuing(b) {
            let tail = body.tail.and_then(|id| self.expr(b, id));
            if self.continuing(b) {
                if loop_body {
                    if let Some(v) = tail {
                        self.unit(b, body.span, Code::Discard(v));
                    }
                } else if root {
                    self.blocks[b].exit = Exit::Return(tail.expect("checked function result"));
                } else {
                    self.blocks[b].exit = Exit::Yield(tail);
                }
            }
        }
        self.names = outer;
        b
    }
    fn expr(&mut self, b: usize, id: usize) -> Option<usize> {
        let ast::Node { expr, span } = &self.tree.nodes[id];
        let s = *span;
        self.unit(b, s, Code::Enter);
        let op = match expr {
            Expr::Int(n) => Code::Int(*n),
            Expr::Bool(v) => Code::Bool(*v),
            Expr::Var(n) => Code::Read(self.names[n.as_str()]),
            Expr::Unary(op, x) => Code::Unary(*op, self.expr(b, *x)?),
            Expr::Binary(op @ (Op::And | Op::Or), l, r) => {
                let test = self.expr(b, *l)?;
                let right = self.block(s, None);
                let val = self.expr(right, *r);
                if self.continuing(right) {
                    self.blocks[right].exit = Exit::Yield(val);
                }
                let skip = self.block(s, None);
                let constant = self.emit(skip, s, Type::Bool, Code::Bool(*op == Op::Or));
                self.blocks[skip].exit = Exit::Yield(constant);
                if *op == Op::And {
                    Code::If(test, right, skip)
                } else {
                    Code::If(test, skip, right)
                }
            }
            Expr::Binary(op, l, r) => Code::Binary(*op, self.expr(b, *l)?, self.expr(b, *r)?),
            Expr::If { condition, yes, no } => {
                let test = self.expr(b, *condition)?;
                let a = self.region(yes, None, false, false);
                let c = if let Some(no) = no {
                    self.region(no, None, false, false)
                } else {
                    self.block(s, None)
                };
                Code::If(test, a, c)
            }
            Expr::Match { input, ok, err } => {
                let result = self.expr(b, *input)?;
                let a = self.region(&ok.body, Some(&ok.binding.0), false, false);
                let c = self.region(&err.body, Some(&err.binding.0), false, false);
                Code::Match(result, a, c)
            }
            Expr::Call(_, args) => {
                let mut values = Vec::new();
                for a in args {
                    values.push(self.expr(b, *a)?);
                }
                match self.tree.resolution.sites[id].unwrap().target {
                    Target::Function(f) => Code::Call(f, values),
                    Target::Builtin(op) => {
                        self.unit(b, s, Code::Step);
                        match op {
                            Builtin::Withdraw => Code::Withdraw(values.try_into().unwrap()),
                            Builtin::Deposit => Code::Deposit(values.try_into().unwrap()),
                            Builtin::Ok | Builtin::Err => {
                                Code::Pack(values[0], matches!(op, Builtin::Ok))
                            }
                        }
                    }
                }
            }
        };
        let out = self.emit(b, s, self.tree.resolution.types[id], op);
        if self.continuing(b) {
            self.unit(b, s, Code::Leave);
        }
        out
    }
}
