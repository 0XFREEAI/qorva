# ADR 0001 — Deliver a small checked language first

Accepted for M0/M1.

Use two crates, a reusable compiler/interpreter library and a CLI, with no third-party dependencies. Pin Rust 1.98.1 and commit the workspace lockfile. Use a handwritten lexer, Pratt parser, expression arena, lexical type checker, explicit call-graph cycle check and reference interpreter.

Arena indexes identify expressions within one compilation. They do not survive edits. The public `Program` can be constructed only by successful compilation, and the interpreter accepts that checked type. Static checking covers every definition, including unreachable branches. The interpreter supports early returns and runtime limits without exposing privileged host interfaces.

The R0 scope in the engineering contract is the M1 acceptance boundary. Generics, imports, linear assets, policy analysis and blockchain generation are deferred. R0 is executable and separately testable before any of those features begin.

Conditional blocks may produce tail values. Statement separators are optional. `repeat` is the only loop form. Recursion is rejected. Integer overflow traps in all build profiles. Small deterministic malformed-source and arithmetic corpora provide regression evidence without adding a property-testing dependency during M1.

This architecture prioritizes a reviewable vertical slice. Recursive visitor implementations are bounded and may conservatively reject deep programs. Incremental analysis, an independent IR and an explicit execution stack can follow when justified.
