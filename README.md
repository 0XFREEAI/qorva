# QORVA

**A small, executable language core for a larger research project in explicit authority and trust continuity.**

[![CI](https://github.com/0XFREEAI/qorva/actions/workflows/ci.yml/badge.svg)](https://github.com/0XFREEAI/qorva/actions/workflows/ci.yml)

By **0xFree**. Research preview `0.1.0-dev`.

```qorva
module hello

fn add(a: Int, b: Int) -> Int {
    return a + b
}

fn main() -> Int {
    return add(20, 22)
}
```

```sh
cargo run --locked --bin qorva -- run examples/hello.qorva
# 42
cargo run --locked --bin qorva -- check examples/bounded.qorva
cargo run --locked --bin qorva -- run examples/boolean.qorva --json
# {"schema_version":1,"status":"returned","value":true}
```

Rustup installs the pinned Rust 1.98.1 toolchain from `rust-toolchain.toml`. Windows needs the MSVC build tools. Linux needs a C linker. The workspace has no third-party Rust dependencies. Build the CLI with `cargo build --release --locked --bin qorva`. Run `target/release/qorva` on Unix or `target/release/qorva.exe` on Windows.

## Implemented

- Handwritten lexer and Pratt parser with byte spans and an expression arena.
- Named functions, forward calls and explicit `Int` / `Bool` signatures.
- Lexical bindings, local inference, mutation checks and nested shadowing.
- Conditional expressions, branch returns and bounded `repeat` loops.
- Checked signed 64-bit arithmetic and short-circuit Boolean evaluation.
- Static rejection of direct and indirect recursion, including dead code.
- Reference interpretation with step, iteration, call and evaluation depth limits.
- Human-readable errors and versioned JSON diagnostics.

`qorva check` validates syntax and types. It does not execute the program or prove that arithmetic cannot trap. `qorva run` always compiles and checks before execution.

## Scope

Milestones 0 and 1 cover the R0 language. Resource types, capability enforcement, transactional asset state, cryptographic providers, survival checking, Wasm, Solana generation and Q-Day integration are future milestones. The interpreter exposes no guest filesystem, network, process, environment, signing or blockchain operations.

**Solana is the planned first blockchain backend.** [Q-Day Continuity](https://github.com/0XFREEAI/q-day-continuity) is the planned versioned SDK integration case. This repository currently neither generates Solana programs nor calls the Q-Day SDK.

See [status](STATUS.md), [roadmap](ROADMAP.md), [limitations](KNOWN_LIMITATIONS.md), the [engineering contract](docs/master-engineering-prompt.md) and [language specification](spec/grammar.md).

## Verify

```sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
python tools/check_cli.py
```

The CLI conformance script builds and executes the actual binary. Tests cover arithmetic boundaries, resource limits, malformed inputs, branch typing, lexical scope, recursion, loop behavior and diagnostic exit codes. CI runs on Linux and Windows. The deterministic malformed-input corpus is a smoke test, with coverage-guided fuzzing deferred.

Licensed under [Apache-2.0](LICENSE). Copyright 2026 0xFree. Internal tests do not establish production security or formal soundness.
