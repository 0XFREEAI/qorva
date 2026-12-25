# Implementation status

Author — 0xFree

## M0 — Implemented

The repository contains a Cargo workspace, Rust 1.98.1 toolchain pin, committed lockfile, R0 grammar and semantics, diagnostic schema, resource limits, threat model, architecture decisions, contribution and security policies, and Linux/Windows CI.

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

## M3 — Implemented for the interpreted vault

[Policy verification](spec/policy.md) inventories the resolved operations dispatched by the interpreter. Named guards enforce domain votes. Strict admission checks entry and operation coverage, revocation, integrity and availability. The Security ABI and deterministic reports bind the program, policy and interpreter. Replay recomputes the result.

Local Windows validation passed 56 Rust tests in debug and release, workspace checking, strict Clippy, formatting and CLI conformance. The finite search matched a vote-count oracle across 81 cases. Release execution reproduced the two-of-three policy result, the one-of-three counterexample and the omitted-guard failure.

## M4 — Implemented for live in-memory vaults

[Managed migration](spec/migration.md) compares all domain vote sets, requires exact source and target artifacts, enforces the next policy version, and checks the original migration electorate. Approvals bind a live snapshot, expiry and nonce. Publication invalidates old grants while retaining balances, allowance, payment history and revoked domains.

Local Windows validation passed 71 Rust tests in debug and release, strict Clippy, formatting, workspace checking and CLI conformance. Fifteen migration tests include 32 balance configurations, replay, stale state, cross-instance approval rejection, cancellation, outstanding obligations and expansion detection. The CLI test independently recomputes the approval commitment.

## M5 — Implemented for scalar programs and simulated vaults

The [QIR and WebAssembly profile](spec/qir-wasm.md) adds a typed graph, independent structural validation, source-bound artifacts, a closed Wasmtime host and comparison against the reference interpreter. The CLI builds and validates bundles, runs Wasm and reports differential results.

Local Windows validation passed 88 Rust tests in both debug and release, formatting, workspace checks, strict Clippy, CLI conformance and an optimized build. Tests include malformed graphs, alternate policies, modified bundles, an intentionally divergent module, 225 arithmetic expressions, execution limits, guarded approvals, denials and rollback. The release binary committed one simulated 25-unit transfer with two approvals and published no events for a denied call or guest error. Node also ran the standalone scalar Wasm and returned 42.

## M6 — Implemented for disposable Solana localnet vaults

The [native backend](spec/solana.md) validates QIR against source, admits a restricted reviewed graph, binds a public deployment map and emits Rust, a lockfile and account and instruction schemas. Two generated SBF binaries ran on Agave 4.4.2 under WSL after compilation with cargo-build-sbf 4.5.0 and platform-tools v1.57. The validator harness verified installed ProgramData bytes, SPL Token balance deltas, return data, nonce and remaining allowance.

The [localnet report](docs/evidence/m6-localnet.json) records 95 confirmed transactions. The 22 successful transactions include setup, two initializations and five payments. The 73 expected rejections include replays, an expired grant, incorrect accounts, one-vote attempts, insufficient allowance and atomic rollback after CPI. Maximum observed wire size was 748 bytes, maximum message keys 12 and peak consumption 28,443 CU for a two-instruction rollback. The ledger was temporary. These observations are specific to the recorded deployments.

Local Windows builds passed 92 Rust tests each in debug and release, workspace checks, strict Clippy, formatting and CLI conformance. Localnet execution is a separate Linux gate.

## M7 — Implemented for delayed Q-Day v4 recovery

The [host integration](spec/qday.md) pins the SDK, program deployment and vault profile. It executed fresh and retained preparation on a temporary Agave validator and public Solana devnet. The [devnet report](docs/evidence/m7-devnet.json) records 33 finalized workflow transactions across two vaults, two additional setup IDs and four unsigned negative simulations. Both vaults recovered after the cutoff with the original owner absent. The relay received the temporary rent refunds.

The suite covers signed upload reconstruction, proof verification, plan mutation, signer behavior, cache and refund binding, stale state, expiry and receipt reconciliation. Offline replay runs in CI. Live checks used disposable Node signers. Phantom, Solflare and hardware signing remain untested in this adapter.

## M8 — Implemented for a single durable agent vault

The [agent host](spec/agent.md) accepts bounded payment proposals, reserves asset and fee allowances together, verifies four distinct operator roles, journals state in SQLite and recovers pending obligations after a restart. The operator can run a scheduler step or drive each transition explicitly.

The 16 agent tests cover malformed intents, competing spend, nonce reuse, role substitution, rollover, late receipts, stale retries and process termination before and after commits. The [validator run](docs/evidence/m8-localnet.json) exercised a generated M6 payment with a dropped first dispatch and a lost response after broadcast. The recovered receipt settled once.

## M9 — Research preview implemented

The [rebuild report](docs/evidence/m9-rebuild.json) records two clean Linux x86_64 builds from separate paths. Twelve artifacts matched byte for byte, including the compiler, agent, QIR, Wasm, generated Rust, policy evidence and official SBF ELF. The resulting ZIP files matched. Windows and Linux generated the same six portable file hashes. The [benchmark](docs/benchmarks.md) includes 31 samples for each of ten workloads.

Local checks passed 112 Rust tests per profile, both CLI profiles, 18 adapter tests, nine release-gate tests, 256 arithmetic cases, 256 lexical rejections, 768 malformed JSON inputs and three artifact tampering cases. The [validator report](docs/evidence/m9-localnet.json) records 108 vault transactions with 83 expected rejections and two Q-Day recovery workflows on a separate disposable ledger. The agent settled the interrupted first payment once.

## Hardening after M9

Deployment schema 2 binds source return to all three voters plus the original refund signer. The agent reconciles signed events before authorizations. The adapter rechecks deployment during submission, and both published local recovery bundles replay offline. The SBF maintenance warning and its exception have been removed. See the [control review and mainnet blockers](docs/mainnet-readiness.md).

## Remaining assurance work

The ten engineering milestones now have scoped implementations. Independent review and any production decision remain separate. Reviewers should start with the [handoff](docs/security-review.md), [reproduction steps](docs/preview.md) and [known limitations](KNOWN_LIMITATIONS.md).
