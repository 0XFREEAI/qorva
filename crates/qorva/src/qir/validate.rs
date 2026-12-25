use super::*;
use crate::syntax::Builtin;
use std::collections::{BTreeMap, BTreeSet};

type Check<T> = Result<T, Diagnostic>;
type Live = BTreeMap<usize, (Type, bool)>;

pub(super) fn check(m: &Module, p: &Program) -> Check<()> {
    if m.schema != 1
        || m.source_sha256 != p.source_digest
        || m.functions.len() != p.ast.functions.len()
        || m.functions.get(m.entry).is_none_or(|f| f.name != "main")
    {
        return Err(err(
            "Q_HEADER",
            "unsupported schema, entry or source identity",
        ));
    }
    let mut edges = vec![vec![]; m.functions.len()];
    let mut effects = vec![Effects::default(); m.functions.len()];
    for (i, f) in m.functions.iter().enumerate() {
        let src = &p.ast.functions[i];
        if f.name != src.name
            || f.result != src.result
            || f.params.iter().copied().ne(src.params.iter().map(|a| a.1))
        {
            return Err(err("Q_SIGNATURE", "function signature mismatch"));
        }
        let valid_span = |s: Span| s.start <= s.end && s.end <= p.source_len;
        if f.span != src.span
            || f.blocks
                .iter()
                .any(|b| !valid_span(b.span) || b.code.iter().any(|i| !valid_span(i.span)))
        {
            return Err(err("Q_SPAN", "invalid source map"));
        }
        if f.guard != src.guard || (p.ast.guarded() && i == m.entry && f.guard.is_none()) {
            return Err(err("Q_GUARD", "missing or substituted guard"));
        }
        if f.blocks.len() > 1024
            || f.params.len() > 64
            || f.blocks.iter().map(|b| b.code.len()).sum::<usize>() > 8192
        {
            return Err(err("Q_LIMIT", "function exceeds QIR profile"));
        }
        let mut c = Checker {
            m,
            f,
            seen: BTreeSet::new(),
            defs: BTreeSet::new(),
            edges: &mut edges[i],
            effects: &mut effects[i],
            guarded: p.ast.guarded(),
        };
        let mut live = Live::new();
        for (id, t) in f.params.iter().enumerate() {
            c.define(&mut live, id, *t, false)?;
        }
        if c.region(0, &mut live, false, 0)? != Type::Never || c.seen.len() != f.blocks.len() {
            return Err(err(
                "Q_FLOW",
                "root must return and every block must be reachable",
            ));
        }
    }
    fn visit(
        i: usize,
        edges: &[Vec<usize>],
        marks: &mut [u8],
        fx: &mut [Effects],
        m: &Module,
    ) -> Check<()> {
        if marks[i] == 1 {
            return Err(err("Q_FLOW", "recursive QIR call graph"));
        }
        if marks[i] == 2 {
            return Ok(());
        }
        marks[i] = 1;
        for &j in &edges[i] {
            visit(j, edges, marks, fx, m)?;
            let child = fx[j];
            fx[i].include(child);
        }
        // Source checking includes dead code after unconditional return.
        if !fx[i].missing(m.functions[i].effects).is_empty() {
            return Err(err("Q_EFFECT", "undeclared transitive effect"));
        }
        marks[i] = 2;
        Ok(())
    }
    let mut marks = vec![0; m.functions.len()];
    for i in 0..marks.len() {
        visit(i, &edges, &mut marks, &mut effects, m)?;
    }
    Ok(())
}

fn expect(t: Type, want: Type) -> Check<()> {
    if t != want {
        return Err(err("Q_TYPE", format!("expected {want:?}, found {t:?}")));
    }
    Ok(())
}
fn take(live: &mut Live, id: usize) -> Check<Type> {
    let (ty, _) = *live
        .get(&id)
        .ok_or_else(|| err("Q_USE", "operand does not dominate use or was moved"))?;
    if ty.moves() {
        live.remove(&id);
    }
    Ok(ty)
}
struct Checker<'a> {
    m: &'a Module,
    f: &'a Function,
    seen: BTreeSet<usize>,
    defs: BTreeSet<usize>,
    edges: &'a mut Vec<usize>,
    effects: &'a mut Effects,
    guarded: bool,
}
impl Checker<'_> {
    fn define(&mut self, live: &mut Live, id: usize, ty: Type, mutable: bool) -> Check<()> {
        if id >= 1024 || !self.defs.insert(id) {
            return Err(err("Q_DEF", "invalid or duplicate register definition"));
        }
        if ty.moves() && mutable {
            return Err(err("Q_MOVE", "mutable resource"));
        }
        live.insert(id, (ty, mutable));
        Ok(())
    }
    fn region(&mut self, id: usize, live: &mut Live, payload: bool, depth: usize) -> Check<Type> {
        if depth > 64 || !self.seen.insert(id) {
            return Err(err("Q_FLOW", "cyclic, shared or deeply nested block"));
        }
        let block = self
            .f
            .blocks
            .get(id)
            .ok_or_else(|| err("Q_FLOW", "invalid block reference"))?;
        if block.payload.is_some() != payload {
            return Err(err("Q_FLOW", "invalid match payload"));
        }
        let outer = live.clone();
        if let Some(r) = block.payload {
            self.define(live, r, Type::Int, false)?;
        }
        let mut diverged = false;
        let mut nesting = 0;
        for ins in &block.code {
            if diverged {
                return Err(err("Q_FLOW", "instruction after divergent branch"));
            }
            match ins.op {
                Code::Enter => nesting += 1,
                Code::Leave if nesting > 0 => nesting -= 1,
                Code::Leave => return Err(err("Q_FLOW", "unbalanced expression exit")),
                _ => {}
            }
            let ty = self.operation(&ins.op, live, depth)?;
            expect(ty, ins.ty)?;
            diverged = ty == Type::Never;
            if matches!(ty, Type::Unit | Type::Never) != ins.out.is_none() {
                return Err(err("Q_DEF", "invalid destination"));
            }
            if let Some(id) = ins.out {
                self.define(live, id, ty, matches!(ins.op, Code::Bind(_, true)))?;
            }
        }
        // Returning paths restore the saved depth of the caller.
        if matches!(block.exit, Exit::Yield(_)) && nesting != 0 {
            return Err(err("Q_FLOW", "unbalanced expression on yield"));
        }
        if diverged != matches!(block.exit, Exit::Diverge) {
            return Err(err("Q_FLOW", "invalid termination"));
        }
        let result = match block.exit {
            Exit::Return(r) => {
                expect(take(live, r)?, self.f.result)?;
                Type::Never
            }
            Exit::Diverge => return Ok(Type::Never),
            Exit::Yield(Some(r)) => take(live, r)?,
            Exit::Yield(None) => Type::Unit,
        };
        if live
            .iter()
            .any(|(r, (t, _))| t.linear() && (result == Type::Never || !outer.contains_key(r)))
        {
            return Err(err(
                "Q_MOVE",
                "linear value escapes its scope without a move",
            ));
        }
        live.retain(|r, _| outer.contains_key(r));
        Ok(result)
    }

    fn operation(&mut self, op: &Code, live: &mut Live, depth: usize) -> Check<Type> {
        use Code::*;
        let int = |l: &mut Live, r| expect(take(l, r)?, Type::Int);
        Ok(match op {
            Step | Enter | Leave => Type::Unit,
            Int(_) => Type::Int,
            Bool(_) => Type::Bool,
            Read(r) | Bind(r, _) => take(live, *r)?,
            Discard(r) => {
                if take(live, *r)?.linear() {
                    return Err(err("Q_MOVE", "discarded linear value"));
                }
                Type::Unit
            }
            Set(r, v) => {
                let Some(&(ty, true)) = live.get(r) else {
                    return Err(err("Q_DEF", "assignment requires mutable storage"));
                };
                expect(take(live, *v)?, ty)?;
                Type::Unit
            }
            Unary(operator, r) => {
                let t = match operator {
                    Op::Not => Type::Bool,
                    Op::Neg => Type::Int,
                    _ => return Err(err("Q_TYPE", "invalid unary operator")),
                };
                expect(take(live, *r)?, t)?;
                t
            }
            Binary(operator, a, b) => {
                let t = take(live, *a)?;
                expect(take(live, *b)?, t)?;
                match operator {
                    Op::Eq | Op::Ne if matches!(t, Type::Bool | Type::Int) => Type::Bool,
                    Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem if t == Type::Int => Type::Int,
                    Op::Lt | Op::Le | Op::Gt | Op::Ge if t == Type::Int => Type::Bool,
                    _ => return Err(err("Q_TYPE", "invalid binary operands")),
                }
            }
            Call(index, args) => {
                let callee = self
                    .m
                    .functions
                    .get(*index)
                    .ok_or_else(|| err("Q_FLOW", "invalid callee"))?;
                if args.len() != callee.params.len() {
                    return Err(err("Q_TYPE", "call arity mismatch"));
                }
                for (&r, &t) in args.iter().zip(&callee.params) {
                    expect(take(live, r)?, t)?;
                }
                self.edges.push(*index);
                callee.result
            }
            Pack(v, _) => {
                int(live, *v)?;
                Type::Result
            }
            Withdraw(_) | Deposit(_) => {
                if self.guarded && self.f.guard.is_none() {
                    return Err(err("Q_GUARD", "unprotected state operation"));
                }
                let (builtin, args): (_, &[usize]) = match op {
                    Withdraw(args) => (Builtin::Withdraw, args),
                    Deposit(args) => (Builtin::Deposit, args),
                    _ => unreachable!(),
                };
                let (params, result, fx) = builtin.signature();
                for (&r, &t) in args.iter().zip(params) {
                    expect(take(live, r)?, t)?;
                }
                self.effects.include(fx);
                result
            }
            Repeat(n, b) => {
                int(live, *n)?;
                let mut body = live.clone();
                let t = self.region(*b, &mut body, false, depth + 1)?;
                if t != Type::Never && (t != Type::Unit || body != *live) {
                    return Err(err("Q_JOIN", "invalid loop back edge"));
                }
                Type::Unit
            }
            If(test, yes, no) | Match(test, yes, no) => {
                let payload = matches!(op, Match(..));
                expect(
                    take(live, *test)?,
                    if payload { Type::Result } else { Type::Bool },
                )?;
                let mut left = live.clone();
                let a = self.region(*yes, &mut left, payload, depth + 1)?;
                let b = self.region(*no, live, payload, depth + 1)?;
                if a == Type::Never {
                    b
                } else if b == Type::Never {
                    *live = left;
                    a
                } else if a == b && left == *live {
                    a
                } else {
                    return Err(err("Q_JOIN", "inconsistent result or ownership at join"));
                }
            }
        })
    }
}
