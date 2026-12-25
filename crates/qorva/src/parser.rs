use crate::{
    lexer::{Kind, Token},
    syntax::*,
    Diagnostic, Span, MAX_FUNCTIONS, MAX_NESTING,
};

pub fn parse(tokens: Vec<Token>) -> Result<Ast, Diagnostic> {
    let mut p = Parser {
        tokens,
        pos: 0,
        nodes: Vec::new(),
        depth: 0,
    };
    p.expect("module")?;
    p.name()?;
    p.take(";");
    let mut functions = Vec::new();
    while p.current().kind != Kind::Eof {
        if functions.len() >= MAX_FUNCTIONS {
            return Err(p.error("E_LIMIT", "function limit exceeded"));
        }
        let span = p.current().span;
        p.expect("fn")?;
        let (name, _) = p.name()?;
        p.expect("(")?;
        let mut params = Vec::new();
        if !p.is(")") {
            loop {
                let (n, s) = p.name()?;
                p.expect(":")?;
                params.push((n, p.ty()?, s));
                if !p.take(",") {
                    break;
                }
            }
        }
        p.expect(")")?;
        p.expect("->")?;
        let result = p.ty()?;
        let mut effects = Effects::default();
        if p.take("effects") {
            p.expect("(")?;
            if !p.is(")") {
                loop {
                    let (effect, span) = p.name()?;
                    if !effects.insert(&effect) {
                        return Err(Diagnostic::new(
                            "E_EFFECT",
                            "unknown or duplicate effect",
                            span,
                        ));
                    }
                    if !p.take(",") {
                        break;
                    }
                }
            }
            p.expect(")")?;
        }
        let guard = if p.take("guard") {
            p.expect("(")?;
            let policy = p.name()?.0;
            p.expect(",")?;
            let rule = p.name()?.0;
            p.expect(")")?;
            Some(Guard { policy, rule })
        } else {
            None
        };
        let body = p.block()?;
        functions.push(Function {
            name,
            params,
            result,
            effects,
            guard,
            body,
            span,
        });
    }
    Ok(Ast {
        functions,
        nodes: p.nodes,
        resolution: Resolution::default(),
    })
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    nodes: Vec<Node>,
    depth: usize,
}

impl Parser {
    fn current(&self) -> &Token {
        &self.tokens[self.pos]
    }
    fn error(&self, code: &'static str, msg: &str) -> Diagnostic {
        Diagnostic::new(code, msg, self.current().span)
    }
    fn is(&self, s: &str) -> bool {
        match &self.current().kind {
            Kind::Word(w) => w == s,
            Kind::Symbol(w) => *w == s,
            _ => false,
        }
    }
    fn take(&mut self, s: &str) -> bool {
        if self.is(s) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> Result<(), Diagnostic> {
        if self.take(s) {
            Ok(())
        } else {
            Err(self.error("E_PARSE", &format!("expected '{s}'")))
        }
    }
    fn name(&mut self) -> Result<(String, Span), Diagnostic> {
        if let Kind::Word(n) = &self.current().kind {
            if [
                "module", "fn", "let", "mut", "return", "repeat", "if", "else", "true", "false",
                "Int", "Bool", "Asset", "Cap", "Result", "match", "effects",
            ]
            .contains(&n.as_str())
            {
                return Err(self.error("E_PARSE", "reserved word cannot be an identifier"));
            }
            let out = (n.clone(), self.current().span);
            self.pos += 1;
            Ok(out)
        } else {
            Err(self.error("E_PARSE", "expected identifier"))
        }
    }
    fn ty(&mut self) -> Result<Type, Diagnostic> {
        if self.take("Int") {
            Ok(Type::Int)
        } else if self.take("Bool") {
            Ok(Type::Bool)
        } else if self.take("Asset") {
            Ok(Type::Asset)
        } else if self.take("Cap") {
            Ok(Type::Cap)
        } else if self.take("Result") {
            Ok(Type::Result)
        } else {
            Err(self.error("E_TYPE", "unknown type"))
        }
    }
    fn arm(&mut self, tag: &str) -> Result<Arm, Diagnostic> {
        self.expect(tag)?;
        self.expect("(")?;
        let binding = self.name()?;
        self.expect(")")?;
        Ok(Arm {
            binding,
            body: self.block()?,
        })
    }
    fn block(&mut self) -> Result<Block, Diagnostic> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(self.error("E_LIMIT", "nesting limit exceeded"));
        }
        let span = self.current().span;
        self.expect("{")?;
        let mut stmts = Vec::new();
        let mut tail = None;
        while !self.is("}") {
            if self.current().kind == Kind::Eof {
                return Err(self.error("E_PARSE", "unterminated block"));
            }
            if self.take("let") {
                let mutable = self.take("mut");
                let (name, span) = self.name()?;
                let annotation = if self.take(":") {
                    Some(self.ty()?)
                } else {
                    None
                };
                self.expect("=")?;
                let value = self.expr(0)?;
                stmts.push(Stmt::Let {
                    name,
                    mutable,
                    annotation,
                    value,
                    span,
                });
            } else if self.take("return") {
                stmts.push(Stmt::Return(self.expr(0)?));
            } else if self.take("repeat") {
                let count = self.expr(0)?;
                stmts.push(Stmt::Repeat {
                    count,
                    body: self.block()?,
                });
            } else if matches!(&self.current().kind, Kind::Word(_))
                && matches!(
                    self.tokens.get(self.pos + 1).map(|t| &t.kind),
                    Some(Kind::Symbol("="))
                )
            {
                let (name, span) = self.name()?;
                self.expect("=")?;
                stmts.push(Stmt::Assign {
                    name,
                    value: self.expr(0)?,
                    span,
                });
            } else {
                let id = self.expr(0)?;
                if self.is("}") {
                    tail = Some(id);
                    break;
                }
                stmts.push(Stmt::Expr(id));
            }
            self.take(";");
        }
        self.expect("}")?;
        self.depth -= 1;
        Ok(Block { stmts, tail, span })
    }
    fn node(&mut self, expr: Expr, start: Span) -> Id {
        let id = self.nodes.len();
        self.nodes.push(Node {
            expr,
            span: Span {
                start: start.start,
                end: self.tokens[self.pos.saturating_sub(1)].span.end,
            },
        });
        id
    }
    fn expr(&mut self, min: u8) -> Result<Id, Diagnostic> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(self.error("E_LIMIT", "nesting limit exceeded"));
        }
        let span = self.current().span;
        let mut left = if self.take("-") {
            if matches!(&self.current().kind, Kind::Number(n) if n == "9223372036854775808") {
                self.pos += 1;
                self.node(Expr::Int(i64::MIN), span)
            } else {
                let value = self.expr(13)?;
                self.node(Expr::Unary(Op::Neg, value), span)
            }
        } else if self.take("!") {
            let value = self.expr(13)?;
            self.node(Expr::Unary(Op::Not, value), span)
        } else if self.take("(") {
            let value = self.expr(0)?;
            self.expect(")")?;
            value
        } else if self.take("match") {
            let input = self.expr(0)?;
            self.expect("{")?;
            let ok = self.arm("ok")?;
            let err = self.arm("err")?;
            self.expect("}")?;
            self.node(Expr::Match { input, ok, err }, span)
        } else if self.take("if") {
            let condition = self.expr(0)?;
            let yes = self.block()?;
            let no = if self.take("else") {
                Some(self.block()?)
            } else {
                None
            };
            self.node(Expr::If { condition, yes, no }, span)
        } else if self.take("true") {
            self.node(Expr::Bool(true), span)
        } else if self.take("false") {
            self.node(Expr::Bool(false), span)
        } else if let Kind::Number(n) = &self.current().kind {
            let v = n
                .parse::<i64>()
                .map_err(|_| self.error("E_INT", "integer literal out of range"))?;
            self.pos += 1;
            self.node(Expr::Int(v), span)
        } else {
            let (name, _) = self.name()?;
            if self.take("(") {
                let mut args = Vec::new();
                if !self.is(")") {
                    loop {
                        args.push(self.expr(0)?);
                        if !self.take(",") {
                            break;
                        }
                    }
                }
                self.expect(")")?;
                self.node(Expr::Call(name, args), span)
            } else {
                self.node(Expr::Var(name), span)
            }
        };
        while let Kind::Symbol(s) = &self.current().kind {
            let (op, power) = match *s {
                "||" => (Op::Or, 1),
                "&&" => (Op::And, 3),
                "==" => (Op::Eq, 5),
                "!=" => (Op::Ne, 5),
                "<" => (Op::Lt, 7),
                "<=" => (Op::Le, 7),
                ">" => (Op::Gt, 7),
                ">=" => (Op::Ge, 7),
                "+" => (Op::Add, 9),
                "-" => (Op::Sub, 9),
                "*" => (Op::Mul, 11),
                "/" => (Op::Div, 11),
                "%" => (Op::Rem, 11),
                _ => break,
            };
            if power < min {
                break;
            }
            self.pos += 1;
            let right = self.expr(power + 1)?;
            left = self.node(Expr::Binary(op, left, right), span);
        }
        self.depth -= 1;
        Ok(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arena_captures_precedence_and_original_expression_span() {
        let source = "module t fn main()->Int{return 2 + 3 * 4}";
        let ast = parse(crate::lexer::lex(source).unwrap()).unwrap();
        let Stmt::Return(id) = ast.functions[0].body.stmts[0] else {
            panic!("return expected")
        };
        let Expr::Binary(Op::Add, left, right) = ast.nodes[id].expr else {
            panic!("add expected")
        };
        assert!(left < id && right < id);
        assert!(matches!(ast.nodes[left].expr, Expr::Int(2)));
        assert!(matches!(ast.nodes[right].expr, Expr::Binary(Op::Mul, _, _)));
        assert_eq!(
            &source[ast.nodes[id].span.start..ast.nodes[id].span.end],
            "2 + 3 * 4"
        );
    }
    #[test]
    fn semicolon_discards_a_tail_value() {
        let a = parse(crate::lexer::lex("module t fn main()->Int{42}").unwrap()).unwrap();
        let b = parse(crate::lexer::lex("module t fn main()->Int{42;}").unwrap()).unwrap();
        assert!(a.functions[0].body.tail.is_some());
        assert!(b.functions[0].body.tail.is_none());
        assert_eq!(b.functions[0].body.stmts.len(), 1);
    }
}
