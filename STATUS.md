# Implementation status

Author — 0xFree

## M0 — Implemented

The repository contains a two-crate Cargo workspace, Rust 1.98.1 toolchain pin, committed lockfile, R0 grammar and semantics, diagnostic schema, resource limits, threat model, architecture decisions, contribution and security policies, and Linux/Windows CI.

## M1 — Implemented

Executable lexer, Pratt parser, expression arena, lexical static type checker, function-call cycle rejection, bounded reference interpreter and CLI. Public values are checked 64-bit integers and Booleans. Function calls, conditionals, lexical variables, mutation and bounded iteration run through the actual compiler pipeline.

Observed locally on Windows MSVC with the pinned toolchain

- `cargo fmt --all -- --check` passed.
- `cargo check --workspace --locked` passed.
- `cargo test --workspace --locked` passed 28 tests, including 1,600 arithmetic cases and 2,000 deterministic malformed-source cases within two corpus tests.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` passed.
- `cargo build --release --locked --bin qorva` passed.
- `python tools/check_cli.py` passed actual binary execution, JSON parsing, distinct exit codes, rejection and bounded input checks.
- Real `hello.qorva` and bounded-loop programs returned `42`; the Boolean short-circuit program returned `true`.

GitHub Actions supplies separate Linux/Windows results for each commit. Repository publication does not publish a package or production release. No unresolved local test failure remains at this checkpoint.

## Next gate

M2 starts with a specification for linear simulated assets, scoped capabilities and transaction rollback. Implement a conserved-balance vault and injected-failure tests before introducing real signing or blockchain state.

Solana generation, Q-Day integration, cryptographic survival checks and all later roadmap features remain unimplemented. See [known limitations](KNOWN_LIMITATIONS.md).
