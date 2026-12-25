# Reference grammar

This is the implemented language. Source is UTF-8. Identifiers and numeric syntax are ASCII. Identifiers match `[A-Za-z_][A-Za-z0-9_]*`. Reserved words cannot be identifiers. A `//` comment runs to newline and may contain Unicode. Whitespace and comments are ignored. Semicolons are optional after statements, except when needed to distinguish an expression statement from a block's value. No automatic newline insertion occurs.

```ebnf
program    = "module", identifier, [";"], {function};
function   = "fn", identifier, "(", [parameters], ")", "->", type, [effects], [guard], block;
guard      = "guard", "(", identifier, ",", identifier, ")";
effects    = "effects", "(", [effect, {",", effect}], ")";
effect     = "read" | "write" | "move" | "spend";
parameters = identifier, ":", type, {",", identifier, ":", type};
type       = "Int" | "Bool" | "Cap" | "Asset" | "Result";
block      = "{", {statement, [";"]}, [expression], "}";
statement  = "let", ["mut"], identifier, [":", type], "=", expression
           | identifier, "=", expression
           | "return", expression
           | "repeat", expression, block
           | expression;
expression = integer | "true" | "false" | identifier
           | identifier, "(", [arguments], ")"
           | "(", expression, ")"
           | ("-" | "!"), expression
           | expression, binary_operator, expression
           | "if", expression, block, ["else", block]
           | "match", expression, "{", "ok", arm, "err", arm, "}";
arm        = "(", identifier, ")", block;
arguments  = expression, {",", expression};
```

Expression parsing determines statement boundaries. A final expression immediately before `}` is the block value. Adding `;` discards it. There are no imports, strings, arrays, user-defined types, generics, references or arbitrary host calls. See [vault semantics](vault.md) for the four built-in functions and ownership rules.

Binary precedence from low to high is `||`, `&&`, `== !=`, `< <= > >=`, `+ -`, `* / %`. Binary operators associate left. Unary operators bind more tightly than binary operators. Chained comparisons consequently fail type checking when a Boolean is compared numerically.

Integers use decimal digits. Leading zeros are accepted and interpreted as decimal. Positive literals must fit `i64`. The token sequence `-9223372036854775808` is accepted as the minimum integer. Parenthesizing the positive magnitude first is invalid because that positive literal is out of range.

Programs have exactly one `main` definition with either zero parameters and an `Int` or `Bool` result, or one `Cap` parameter and a `Result` return type. Other definitions may precede or follow calls. Unknown functions, duplicate function names and recursive call cycles are errors. Unreachable code is still parsed and checked.


The contextual keyword `guard` binds a policy and rule at a function boundary. Resolution against the external model happens during [policy verification](policy.md). Any guarded definition requires the strict execution profile.
