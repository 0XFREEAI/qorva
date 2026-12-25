# ADR 0007 — Native Rust for the first Solana target

Accepted for M6 · 0xFree

QORVA already has a checked graph and a policy verifier. The first Solana target needs one account type, two instructions and one token movement. Generate native Rust with explicit byte offsets, account privileges and CPI checks. This keeps the mapping from validated operations to generated code inspectable without a second macro-based account schema.

Use modular Solana crates, the classic SPL Token interface and a separate Cargo lockfile. The generated crate compiles with cargo-build-sbf 4.5.0, platform-tools v1.57 and the v3 target. The harness loads the resulting ELF into Agave 4.4.2 at genesis. It verifies the executable's ProgramData against the build and uses real transaction signatures and token accounts.

The compiler emits functions for validated QIR and a shared native account runtime. Bind deployment identities and guard tables into the source. Require a fresh three-party initialization and an immutable policy per deployment. This deliberately excludes closure, upgrades and migration. Any stranded test balances disappear with the ledger. Use disposable localnet assets only.

The Rust and CLI suites exercise generation on Linux and Windows. Re-run the separate [local validator gate](../../../spec/solana.md) for every runtime, dependency, profile or emitter change. No devnet or production authority follows from this decision.
