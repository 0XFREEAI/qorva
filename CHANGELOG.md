# Changelog

## Browser platform 0.1.0-beta.1

The [public developer beta](docs/developer-beta.md) adds a browser IDE, signer simulation, policy counterexamples, generated Rust and QIR views, project exports and resumable Solana devnet deployment through Phantom and Solflare. The [two deployment receipts](platform/devnet-beta.json) can be checked with `node platform/check-demo.mjs --beta` after building the site. The language, CLI and agent remain research previews. Mainnet is disabled.

## 0.1.0-dev

M9 adds a [research preview](docs/preview.md) with a double-build comparison, deterministic Linux archive, backend conformance checks, bounded JSON mutation tests, dependency inventory, advisory gates, measured process latency and an [independent review brief](docs/security-review.md). The public evidence includes fresh local validator and agent runs. No package or mainnet release is included.

M8 adds the [Rust agent host](spec/agent.md), separate token and fee reservations, role-signed actions, retry and reconciliation controls, crash tests and a [localnet receipt](docs/evidence/m8-localnet.json). The Solana test harness now isolates generated Cargo targets and rejects duplicate ELFs across distinct fixture programs.

M7 adds a [Q-Day host adapter](spec/qday.md) with exact SDK and deployment pins, plan validation, interrupted upload recovery, ML-DSA-44 proof checks, finalized devnet receipts and offline replay. The [two recorded runs](docs/evidence/m7-devnet.json) cover fresh and retained preparation.

M6 adds a restricted Solana Rust generator, deployment-bound manifest, native account runtime, classic SPL Token transfers and a two-program local validator harness. The CLI accepts `build --target solana` with a policy and public deployment map. The [recorded transactions](docs/evidence/m6-localnet.json) cover positive and negative cases.

M5 adds typed QIR, independent structural validation, canonical artifact binding, WebAssembly emission, Wasmtime execution and differential comparison with the reference interpreter. The CLI adds `build`, `validate`, `run-wasm` and `differential`. The target profile supports scalar programs, simulated transfers and reviewed guarded vaults.

M4 adds managed vault migration, exhaustive per-guard authority comparisons, exact-version approval commitments, deadline and replay checks, revocation, pending-obligation checks, cancellation and migration receipts. New CLI commands are `diff` and `migrate`. This profile changes policy on a live in-memory vault.

M3 adds function guards, a resolved interpreter dispatch table, strict coverage, finite scenario verification, Security ABI output, report replay and guarded simulation. Serde and RustCrypto SHA-256 provide record handling and artifact digests. Ordinary M2 execution remains available for unannotated programs.

M2 adds the simulated vault, scoped grants, ownership and effect checks, result matching, a `simulate` command with JSON output, injected cancellation tests and conservation checks. The new type names, `effects` and `match` become reserved words. Built-in function names are reserved for the interpreter.

Initial M0/M1 research implementation. Adds the single-module R0 grammar, checked integer and Boolean functions, lexical variables, bounded loops, branch expressions, recursion rejection, a reference interpreter, CLI diagnostics and conformance tests.

Solana is the first local blockchain backend. No package or production release is published by this checkpoint.
