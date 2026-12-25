use crate::{
    qir::{err, Code, Exit, Function, Module},
    syntax::{Op, Type},
    Diagnostic,
};
use std::fmt::Write;

// This admission pass follows the independent graph validator. No calls
// inside loops and a single call site per helper bound the expanded cost.
pub(super) fn admit(ir: &Module) -> Result<usize, Diagnostic> {
    let unsupported = |why| err("S_SUBSET", why);
    if ir.functions.len() > 8 {
        return Err(unsupported("at most eight functions"));
    }
    let mut calls = vec![0; ir.functions.len()];
    let mut cost = 0;
    let mut moves = [0, 0];
    for f in &ir.functions {
        if f.params.len() > 8 || f.blocks.len() > 16 {
            return Err(unsupported("too many arguments or regions"));
        }
        for b in &f.blocks {
            cost += b.code.len();
            for ins in &b.code {
                match ins.op {
                    Code::Call(id, _) => calls[id] += 1,
                    Code::Withdraw(_) => moves[0] += 1,
                    Code::Deposit(_) => moves[1] += 1,
                    Code::Repeat(r, child) => {
                        let Some(Code::Int(n @ 0..=16)) =
                            b.code.iter().find(|i| i.out == Some(r)).map(|i| &i.op)
                        else {
                            return Err(unsupported(
                                "repeat requires a literal count from 0 to 16",
                            ));
                        };
                        let body = &f.blocks[child];
                        if !matches!(body.exit, Exit::Yield(None))
                            || body.code.iter().any(|i| {
                                matches!(
                                    i.op,
                                    Code::Repeat(..)
                                        | Code::Call(..)
                                        | Code::If(..)
                                        | Code::Match(..)
                                        | Code::Withdraw(_)
                                        | Code::Deposit(_)
                                )
                            })
                        {
                            return Err(unsupported("only straight-line local repeat bodies"));
                        }
                        cost += *n as usize * body.code.len();
                    }
                    _ => {}
                }
            }
        }
    }
    if moves != [1, 1]
        || calls
            .iter()
            .enumerate()
            .any(|(i, n)| *n != usize::from(i != ir.entry))
    {
        return Err(unsupported(
            "one transfer pair and one call site per helper required",
        ));
    }
    if cost > 512 {
        return Err(unsupported("expanded QIR exceeds 512 instructions"));
    }
    Ok(cost)
}

fn ty(t: Type) -> &'static str {
    match t {
        Type::Int => "i64",
        Type::Bool => "bool",
        Type::Cap => "Cap",
        Type::Asset => "Asset",
        Type::Result => "Answer",
        Type::Unit | Type::Never => unreachable!("validated signature"),
    }
}

fn binary(op: Op, a: usize, b: usize) -> String {
    let method = match op {
        Op::Add => "checked_add",
        Op::Sub => "checked_sub",
        Op::Mul => "checked_mul",
        Op::Div => "checked_div",
        Op::Rem => "checked_rem",
        _ => {
            let cmp = match op {
                Op::Lt => "<",
                Op::Le => "<=",
                Op::Eq => "==",
                Op::Ne => "!=",
                Op::Gt => ">",
                Op::Ge => ">=",
                _ => unreachable!("validated binary operator"),
            };
            return format!("_r{a} {cmp} _r{b}");
        }
    };
    format!("_r{a}.{method}(_r{b}).ok_or(Fault::Arithmetic)?")
}

fn block(f: &Function, id: usize, depth: usize, out: &mut String) {
    let b = &f.blocks[id];
    let pad = "    ".repeat(depth);
    for ins in &b.code {
        use Code::*;
        // Rust lexical scopes preserve the validated register dominance.
        let expr = match &ins.op {
            Step | Enter | Leave => continue,
            Int(n) => format!("{n}i64"),
            Bool(v) => v.to_string(),
            Read(r) | Bind(r, _) => format!("_r{r}"),
            Set(r, v) => format!("_r{r} = _r{v}"),
            Discard(r) => format!("let _ = _r{r}"),
            Unary(Op::Not, r) => format!("!_r{r}"),
            Unary(_, r) => format!("_r{r}.checked_neg().ok_or(Fault::Arithmetic)?"),
            Binary(op, a, b) => binary(*op, *a, *b),
            Call(i, regs) => {
                let args = regs.iter().map(|r| format!(", _r{r}")).collect::<String>();
                format!("q{i}(_plan{args})?")
            }
            Pack(r, ok) => format!("{}(_r{r})", if *ok { "Ok" } else { "Err" }),
            Withdraw([c, s, a, n]) => format!("_plan.withdraw(_r{c}, _r{s}, _r{a}, _r{n})?"),
            Deposit([a, d]) => format!("_plan.deposit(_r{a}, _r{d})?"),
            Repeat(n, body) => {
                writeln!(out, "{pad}for _ in 0.._r{n} {{").unwrap();
                block(f, *body, depth + 1, out);
                writeln!(out, "{pad}}}").unwrap();
                continue;
            }
            If(test, a, b) | Match(test, a, b) => {
                let mut text = String::new();
                if matches!(ins.op, Match(..)) {
                    writeln!(text, "match _r{test} {{").unwrap();
                    for (tag, arm) in [("Ok", *a), ("Err", *b)] {
                        let reg = f.blocks[arm].payload.unwrap();
                        writeln!(text, "{pad}    {tag}(_r{reg}) => {{").unwrap();
                        block(f, arm, depth + 2, &mut text);
                        writeln!(text, "{pad}    }}").unwrap();
                    }
                } else {
                    writeln!(text, "if _r{test} {{").unwrap();
                    block(f, *a, depth + 1, &mut text);
                    writeln!(text, "{pad}}} else {{").unwrap();
                    block(f, *b, depth + 1, &mut text);
                }
                format!("{text}{pad}}}")
            }
        };
        if let Some(r) = ins.out {
            let mutable = if matches!(ins.op, Bind(_, true)) {
                "mut "
            } else {
                ""
            };
            writeln!(out, "{pad}let {mutable}_r{r}: {} = {expr};", ty(ins.ty)).unwrap();
        } else {
            writeln!(out, "{pad}{expr};").unwrap();
        }
    }
    match b.exit {
        Exit::Return(r) => writeln!(out, "{pad}return Ok(_r{r});").unwrap(),
        Exit::Yield(Some(r)) => writeln!(out, "{pad}_r{r}").unwrap(),
        Exit::Yield(None) | Exit::Diverge => {}
    }
}

pub(super) fn functions(ir: &Module, guards: &[u8], out: &mut String) {
    for (i, f) in ir.functions.iter().enumerate() {
        writeln!(out, "\n// QIR function {i}, source byte {}", f.span.start).unwrap();
        write!(out, "fn q{i}(_plan: &mut Plan").unwrap();
        for (r, t) in f.params.iter().enumerate() {
            write!(out, ", _r{r}: {}", ty(*t)).unwrap();
        }
        writeln!(out, ") -> Result<{}, ProgramError> {{", ty(f.result)).unwrap();
        if f.guard.is_some() {
            writeln!(out, "    _plan.guard({:#010b})?;", guards[i]).unwrap();
        }
        block(f, 0, 1, out);
        writeln!(out, "}}").unwrap();
    }
    writeln!(out,"\nfn guest(plan: &mut Plan, cap: Cap) -> Result<Answer, ProgramError> {{\n    q{}(plan, cap)\n}}",ir.entry).unwrap();
}
