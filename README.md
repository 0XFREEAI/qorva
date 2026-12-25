# QORVA

**A research language for explicit authority, linear assets and transactional execution.**

[![CI](https://github.com/0XFREEAI/qorva/actions/workflows/ci.yml/badge.svg)](https://github.com/0XFREEAI/qorva/actions/workflows/ci.yml)

By **0xFree** · **Public developer beta** `0.1.0-beta.1` for the browser platform · Solana devnet only

## Developer platform

[![QORVA browser editor and animated compiler illustration](platform/preview.png)](https://0xfreeai.github.io/qorva/)

[Developer beta guide](docs/developer-beta.md) · [Open the browser IDE](https://0xfreeai.github.io/qorva/#ide) · [Try the playground](https://0xfreeai.github.io/qorva/#playground) · [Check a policy](https://0xfreeai.github.io/qorva/#security) · [Deploy with Phantom or Solflare](platform/README.md)

Run **Guarded vault** with Guardian and Backup selected. The example transfers 25 units. Remove one approval and run it again to see the payment rejected. The IDE runs the Rust compiler and interpreter in WebAssembly, shows generated QIR and Rust, and exports a policy report. No wallet is needed for simulation.

### Verified browser deployments

Both Chrome extensions published the same example with different payers. Each deployed program matched its 81,736-byte build, retained its intended upgrade authority and closed its upload buffer. Amounts are in devnet SOL.

| Extension | Finalized slot | Transactions | Network fees | Total with rent |
| --- | ---: | ---: | ---: | ---: |
| Phantom | [537069964](https://explorer.solana.com/tx/4asvJLm5E3hYwHe2RtZpj19pecD6q65gY4B2tiXNJ6n2EyjAGaZE7GT2RHzxjVei7eMG3JhS6ftVaWw4yKfSxry7?cluster=devnet) | 88/88 | 0.00044 | 0.211777975 |
| Solflare | [537076381](https://explorer.solana.com/tx/P3yMu7biKX4XsuNAZUNaJLwe6zMSTRbxtGj9MY2wJTrst5TgYaeWwtzTpm2wGLSXJcpacuvitwaE2GMJCv4JpAj?cluster=devnet) | 88/88 | 0.00088 | 0.212217975 |

[Verify both receipts](docs/developer-beta.md#verify-the-default-example-independently-of-the-browser-session) · [Report a beta issue](https://github.com/0XFREEAI/qorva/issues/new?template=developer-beta.md) · [Report security issues privately](SECURITY.md)

The beta publishes uninitialized test programs. Use disposable accounts only. The compiler and CLI remain research preview `0.1.0-dev`.

## Research preview

**Mainnet remains blocked.** The [security review and release criteria](docs/mainnet-readiness.md) cover custody, agent ledger reconciliation, evidence and operational prerequisites.

[Start here](docs/preview.md) · [Rebuild the artifacts](docs/preview.md#rebuild-the-release-artifacts) · [Benchmarks](docs/benchmarks.md) · [Independent review brief](docs/security-review.md)

QORVA checks who may move an asset, compiles guarded payments to Wasm and Solana, and records what happened when a payment response goes missing. Start with a scalar program, then compare the same payment across two engines.

```sh
cargo run --locked --bin qorva -- run examples/hello.qorva
cargo run --locked --bin qorva -- differential examples/guarded.qorva --policy examples/treasury.json --approve guardian,backup --trust-host --json
```

| Evidence | Recorded result |
| --- | --- |
| [Reproducible build](docs/evidence/m9-rebuild.json) | Two clean Linux builds, 12 byte-identical files and matching ZIPs |
| [Validator rehearsal](docs/evidence/m9-localnet.json) | 108 vault transactions, 83 expected rejections, one recovered agent payment and two separate Q-Day recoveries |
| [Process latency](docs/evidence/m9-benchmarks.json) | 310 measured samples across ten workloads |
| [Dependency inventory](docs/evidence/m9-dependencies.json) | Host, generated program and adapter locks with zero advisory exceptions |

Use disposable assets only. External review is pending. The release fixture uses a public account mapping and has no associated signing keys.

## Recover a payment after a lost response

A model proposes a payment. The [Rust agent host](crates/qorva-agent) checks the policy, reserves tokens and fees in SQLite, and waits for signed instructions from the operator roles. If the sender exits before reporting the result, the next worker can find the payment by ID and reconcile it without spending again.

```sh
cargo build --locked --release --bin qorva-agent
node tools/agent/demo.mjs
```

The [offline demo](tools/agent/demo.mjs) starts a fresh process for every command, generates disposable Ed25519 role keys and simulates the network. It needs no wallet or API credentials.

| [Generated Solana vault on localnet](docs/evidence/m8-localnet.json) | Result |
| --- | --- |
| First dispatch | Dropped before broadcast |
| Retry | Same signed transaction after checking the signature and vault nonce |
| Sender failure | Process exited after RPC acceptance |
| Finalized transfer | 25 raw units, balances 100 / 0 → 75 / 25 |
| Fee | 15,000 lamports charged once, 5,000 released |
| Outstanding reservations | 0 |

[Host protocol and recovery procedure](spec/agent.md) · [Crash and concurrency tests](crates/qorva-agent/src/tests.rs) · [Local validator harness](tools/solana/agent_localnet.py)

## Verify a recovery on Solana devnet

Two vaults each locked **0.001 devnet SOL and 100 classic SPL units**. After the cutoff, the relay and a new destination signed the final claim. The original owner signed none of the recovery transactions. QORVA's [Node adapter](adapters/qday) reconstructs both ML-DSA-44 proofs from signed uploads and checks every transaction against the intended vault.

| Preparation | Lock | Claim | Recovery transactions | Recovery fees |
| --- | --- | --- | ---: | ---: |
| Fresh | [536984068](https://explorer.solana.com/tx/5nXjfnGFVTQRw9rYyr9ZDiPRDSt5zYTz2pckojXLjJUF5d5TSdVjPw878ehKUG1DzQ3CEdzPHRWRjkFej62CJpdB?cluster=devnet) | [536984315](https://explorer.solana.com/tx/5NPrLiJ4SFqS65teQNhZyfiaeAPGmPJ53H9dFSSErxavfayF1pZaeCW1Vb6UXvcFtzAUe1EyKhb2dGkDdWqc8YhF?cluster=devnet) | 8 | 50,000 lamports |
| Retained | [536984227](https://explorer.solana.com/tx/46waygn3mfwwPV6Zsv4NUcGkbk2qjU8746S42MMynwmP5LQ9Gk8CgnbzHzQk1uR394T3EYCq7ReQ9dWGTFM9uLSH?cluster=devnet) | [536984438](https://explorer.solana.com/tx/3jLzT5EzwQEVAAHQQJVVUjPSCQaQvxLDg4bAyJeg6QjeUY15BGzsh2mWTu8F7EPBGjYAoUUVdA1ntCyH5kY8PXyV?cluster=devnet) | 7 | 40,000 lamports |

The retained cache saved one preparation transaction and 10,000 lamports in this run. Both paths verified the claim and refunded temporary account rent. The comparison covers recovery only, with zero priority fees.

Replay the [33 signed transactions](docs/evidence/m7-devnet.json) offline with Node 26.1.0. No wallet is needed.

```sh
cd adapters/qday
npm ci --ignore-scripts
npm test
node verify.mjs fixtures/fresh.json
node verify.mjs fixtures/retained.json
```

Add `--refresh` to either verifier command to compare with finalized devnet records and current state. [See verification scope, trust assumptions and reproduction steps](spec/qday.md).

## Generate a native Solana vault

QORVA now compiles a restricted guarded program from validated QIR to inspectable Rust. The generated vault checks signer domains, account ownership, the PDA, mint, policy version, budget, expiry and replay nonce before a classic SPL Token transfer.

```sh
cargo run --locked --bin qorva -- build examples/guarded.qorva --target solana --out vault-build --policy examples/treasury.json --deployment examples/solana-public.json
cd vault-build
cargo-build-sbf --tools-version v1.57 --arch v3 -- --locked
```

The public mapping reproduces a local build. To execute payments, [run the validator harness with disposable keys](spec/solana.md). It builds two programs, loads their SBF binaries into Agave, verifies the installed bytes and checks signed transactions against the reference results.

| Localnet program | Successful payments | Final source / destination | Remaining budget | First payment |
| --- | ---: | ---: | ---: | ---: |
| [Guarded transfer](examples/guarded.qorva) | 2 × 25 | 50 / 50 | 10 | 9,548 CU |
| [Loop, branch and result match](examples/solana.qorva) | 3 × 20 | 40 / 60 | 0 | 15,494 CU |

The [recorded run](docs/evidence/m6-localnet.json) includes 95 confirmed transactions across setup, payments and rejection tests. All 73 expected failures preserved the protected accounts, including the two transactions that failed after a successful transfer CPI. Compute costs vary with keys and runtime.

**Localnet payment rehearsal.** The v2 mapping supports unanimous [post-expiry return of source authority](spec/solana.md#opt-in-source-return). Legacy deployments cannot use it. Use disposable assets. [Inspect the emitter](crates/qorva/src/solana/emit.rs) and [account checks](crates/qorva/src/solana/vault.rs.in).

## Compile to WebAssembly and compare both engines

Run the [guarded vault](examples/guarded.qorva) through the reference interpreter and a compiled Wasm module. Each engine starts with its own fresh vault. The comparison checks the return value, balances, allowance, events and any error or trap.

```sh
cargo run --locked --bin qorva -- differential examples/guarded.qorva --policy examples/treasury.json --approve guardian,backup --trust-host
cargo run --locked --bin qorva -- differential conformance/rollback.qorva --fixture
```

| Run | Expected outcome in both engines | Source | Destination | Allowance | Events |
| --- | --- | ---: | ---: | ---: | ---: |
| Guardian and backup | Committed 25 | 75 | 25 | 35 | 1 |
| Guest returns an error | Rolled back with `G_ERR` | 100 | 0 | 60 | 0 |

To inspect the intermediate representation, compile the [scalar example](examples/hello.qorva) into a new directory. The bundle contains `program.qir.json`, `program.wasm` and `manifest.json`.

```sh
cargo run --locked --bin qorva -- build examples/hello.qorva --target wasm --out hello-build
cargo run --locked --bin qorva -- validate examples/hello.qorva hello-build
cargo run --locked --bin qorva -- run-wasm examples/hello.qorva hello-build
# {"schema_version":1,"status":"executed","wasm":{"status":"returned","value":42}}
```

The [QIR validator](crates/qorva/src/qir/validate.rs) checks the graph before code generation. The [Wasm backend](crates/qorva/src/wasm) emits checked integer operations and runs with zero linear memory, bounded fuel and a closed host interface. [Read the execution profile and comparison rules](spec/qir-wasm.md).

## Migrate a vault after a payment

The managed vault checks which approval combinations gain or lose access before changing policy. Its [v2 policy](examples/treasury-v2.json) tightens the entry rule and lowers the grant limit. The demo transfers 25 units under v1, then applies v2 to the same vault.

```sh
cargo run --locked --bin qorva -- diff examples/guarded.qorva examples/treasury.json examples/guarded.qorva examples/treasury-v2.json
cargo run --locked --bin qorva -- migrate examples/guarded.qorva examples/treasury.json examples/guarded.qorva examples/treasury-v2.json --governors guardian,backup --approve guardian,backup --expires-at 80 --trust-host --prepay owner,guardian
```

The receipt shows 75 source units, 25 destination units and 35 units of remaining allowance on both sides of migration. A [different v2 candidate](conformance/expanded-v2.json) passes its own scenarios but grants two new permissions. The comparison rejects that transition. [Read the migration contract](spec/migration.md).

## Verify a guarded transfer

The [guarded vault](examples/guarded.qorva) requires two of three approval domains to move funds. The verifier runs the interpreted program under each scenario, including an offline owner and an adversary-controlled owner. Only a committed transfer counts.

```sh
cargo run --locked --bin qorva -- verify examples/guarded.qorva examples/treasury.json
cargo run --locked --bin qorva -- simulate examples/guarded.qorva --policy examples/treasury.json --approve guardian,backup --trust-host
```

| Fixture | Expected result |
| --- | --- |
| [Two approvals](examples/treasury.json) | All eight obligations checked |
| [One approval](conformance/weak_quorum.json) | The owner vote alone allows an unauthorized 25-unit transfer in the owner-controlled scenario |
| [Missing helper guard](conformance/missing_guard.qorva) | Coverage identifies both unguarded operations |

[Reproduce the counterexample, inspect the Security ABI and review assumptions](spec/policy.md). The host flag accepts simulated votes for this local experiment. No wallet signatures are involved.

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

Rustup installs the pinned Rust 1.98.1 toolchain from `rust-toolchain.toml`. Windows needs the MSVC build tools. Linux needs a C linker. Cargo.lock pins dependencies including Serde, serde_json and RustCrypto SHA-256. Build the CLI with `cargo build --release --locked --bin qorva`. Run `target/release/qorva` on Unix or `target/release/qorva.exe` on Windows.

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
- Executable guards, finite vote scenarios, artifact-bound reports and counterexample replay.
- Versioned in-memory migration with source-governed approvals, replay rejection and authority comparison.
- Typed QIR, independent structural checks, source-bound WebAssembly and differential execution.
- Native Solana generation, explicit account schemas, classic SPL Token CPI and replay-protected local vaults.
- Human-readable errors and versioned JSON diagnostics.

`qorva check` validates syntax, types, resource use and transitive effects. Use `qorva verify` for strict policy coverage and scenario evaluation. Static checking alone cannot predict every runtime trap. `qorva run` always compiles and checks before execution.

## Scope

Milestones 0–6 cover the core language, interpreted and Wasm simulations, and a restricted Solana localnet backend. The generated vault uses on-chain state and ordinary transaction signatures. Policy migration remains an in-memory host feature.

M7 uses the existing [Q-Day Continuity](https://github.com/0XFREEAI/q-day-continuity) devnet program through a separate host adapter. ML-DSA-44 authorizes the vault operation. Solana transaction signing remains Ed25519. The M6 payment harness stays on localnet. The developer platform separately supports disposable devnet program publication. M8 coordinates one vault per durable ledger. Operators supply the external signer, submitter and trusted receipt observer.

See [status](STATUS.md), [roadmap](ROADMAP.md), [limitations](KNOWN_LIMITATIONS.md), the [engineering contract](docs/master-engineering-prompt.md) and [language specification](spec/grammar.md).

## Verify

```sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo test --workspace --locked
cargo test --workspace --release --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
python tools/check_cli.py
python tools/preview/verify.py
```

The CLI conformance script builds and executes the actual binary. Tests cover arithmetic boundaries, resource limits, malformed inputs, branch typing, lexical scope, recursion, loop behavior, capability checks, conservation, cancellation, rollback, guard coverage, finite scenarios, migration receipts, replay, malformed QIR, artifact substitution, Wasmtime limits, differential outcomes and diagnostic exit codes. CI runs on Linux and Windows. The [preview checks](docs/preview.md#run-the-regression-gates) add seeded differential, malformed-input and artifact rejection tests. Coverage-guided fuzzing remains deferred.

Licensed under [Apache-2.0](LICENSE). Copyright 2026 0xFree. Internal tests do not establish production security or formal soundness.
