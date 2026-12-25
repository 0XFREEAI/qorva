use crate::{Diagnostic, Span, MAX_TOKENS};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Word(String),
    Number(String),
    Symbol(&'static str),
    Eof,
}
#[derive(Debug, Clone)]
pub struct Token {
    pub kind: Kind,
    pub span: Span,
}

pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let bytes = source.as_bytes();
    let mut pos = 0;
    let mut out = Vec::new();
    while pos < bytes.len() {
        let start = pos;
        let b = bytes[pos];
        if b.is_ascii_whitespace() {
            pos += 1;
            continue;
        }
        if bytes[pos..].starts_with(b"//") {
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }
        let kind = if b.is_ascii_alphabetic() || b == b'_' {
            pos += 1;
            while pos < bytes.len() && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                pos += 1;
            }
            Kind::Word(source[start..pos].to_owned())
        } else if b.is_ascii_digit() {
            pos += 1;
            while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                pos += 1;
            }
            Kind::Number(source[start..pos].to_owned())
        } else {
            let symbol = [
                "->", "==", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/", "%", "!", "<", ">",
                "=", "(", ")", "{", "}", ":", ",", ";",
            ]
            .into_iter()
            .find(|s| source[pos..].starts_with(s));
            match symbol {
                Some(s) => {
                    pos += s.len();
                    Kind::Symbol(s)
                }
                None => {
                    return Err(Diagnostic::new(
                        "E_LEX",
                        "unsupported character",
                        Span {
                            start,
                            end: start + source[start..].chars().next().unwrap().len_utf8(),
                        },
                    ))
                }
            }
        };
        out.push(Token {
            kind,
            span: Span { start, end: pos },
        });
        if out.len() > MAX_TOKENS {
            return Err(Diagnostic::new(
                "E_LIMIT",
                "token limit exceeded",
                Span { start, end: pos },
            ));
        }
    }
    out.push(Token {
        kind: Kind::Eof,
        span: Span {
            start: pos,
            end: pos,
        },
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn operators_use_longest_match_and_spans_are_bytes() {
        let text = "// Ω\na<=12 && b!=false";
        let tokens = lex(text).unwrap();
        assert_eq!(
            tokens
                .iter()
                .map(|t| text.get(t.span.start..t.span.end).unwrap())
                .collect::<Vec<_>>(),
            ["a", "<=", "12", "&&", "b", "!=", "false", ""]
        );
        assert_eq!(tokens[1].kind, Kind::Symbol("<="));
        assert_eq!(tokens[2].kind, Kind::Number("12".into()));
    }
    #[test]
    fn unsupported_character_has_exact_utf8_span() {
        let d = lex("fn Ω").unwrap_err();
        assert_eq!(d.span, Span { start: 3, end: 5 });
    }
}
