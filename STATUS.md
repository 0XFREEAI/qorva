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

## M2 — Implemented

The [simulated vault](spec/vault.md) accepts checked QORVA programs using linear assets, affine capabilities, explicit results, exhaustive result matching and declared effects. The Rust host issues single-use grants. Only a successful transaction can publish a transfer and spend its allowance.

Local Windows validation passed 44 Rust tests in both debug and release profiles, formatting, workspace checking, strict Clippy, the release build and the CLI conformance script. The tests cover 7,680 deterministic transfer attempts across 256 initial configurations, five cancellation checkpoints, invalid scope and stale grants, ownership errors, caught and propagated errors, and rollback after traps. The CLI conformance script checks actual committed and rolled-back JSON. All balances and events remain in memory.

## Next gate

M3 will extract protected operations, check missing guard coverage and produce bounded policy evidence. General user-defined structs and enums are outside this restricted M2 implementation.

Solana generation, Q-Day integration, cryptographic survival checks and all later roadmap features remain unimplemented. See [known limitations](KNOWN_LIMITATIONS.md).
