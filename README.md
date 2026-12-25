# QORVA

**A research language for explicit authority, linear assets and transactional execution.**

[![CI](https://github.com/0XFREEAI/qorva/actions/workflows/ci.yml/badge.svg)](https://github.com/0XFREEAI/qorva/actions/workflows/ci.yml)

By **0xFree**. Research preview `0.1.0-dev`.

## Try the simulated vault

```qorva
module vault

fn main(permission: Cap) -> Result effects(read, write, move, spend) {
    let funds = withdraw(permission, 1, 7, 25)
    ok(deposit(funds, 2))
}
```

```sh
cargo run --locked --bin qorva -- simulate examples/vault.qorva
# Committed simulation, returned 25
# source=75 destination=25 remaining=35 events=1

cargo run --locked --bin qorva -- simulate conformance/rollback.qorva --json
# Expected exit 5. Source 100, destination 0, allowance 60, no events.
```

The [example](examples/vault.qorva) passes the capability through a helper. The checker rejects copying or dropping an asset. At runtime the host verifies transfer scope and commits balances, allowance and the event together. Every CLI invocation starts with a fresh in-memory vault. See [the vault specification and failure cases](spec/vault.md).

## Run a scalar program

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
- Linear assets, scoped capabilities, result matching and transitive effect checking.
- Atomic in-memory transfers with cancellation, allowance tracking and committed events.
- Human-readable errors and versioned JSON diagnostics.

`qorva check` validates syntax, types, resource use and transitive effects. It does not execute the program or prove that arithmetic cannot trap. `qorva run` always compiles and checks before execution.

## Scope

Milestones 0–2 cover the core language and a restricted simulated vault with one asset, two accounts and at most one transfer per transaction. The interpreter exposes no guest filesystem, network, process, environment, signing or blockchain operations.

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

The CLI conformance script builds and executes the actual binary. Tests cover arithmetic boundaries, resource limits, malformed inputs, branch typing, lexical scope, recursion, loop behavior, capability checks, conservation, cancellation, rollback and diagnostic exit codes. CI runs on Linux and Windows. The deterministic malformed-input corpus is a smoke test, with coverage-guided fuzzing deferred.

Licensed under [Apache-2.0](LICENSE). Copyright 2026 0xFree. Internal tests do not establish production security or formal soundness.
