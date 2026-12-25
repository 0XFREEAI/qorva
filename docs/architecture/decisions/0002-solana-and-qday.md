# ADR 0002 — Solana first, versioned Q-Day integration

Accepted as roadmap direction. Backend and adapter are not yet implemented.

Solana is the first blockchain execution backend. Its future acceptance gate requires generation of guarded program source, official SBF compilation, local validator tests and negative account/authorization tests. A host adapter that calls an SDK does not complete this backend.

Q-Day Continuity is a separate project and future versioned dependency. Start with read-only, provenance-scoped transaction evidence. Later inspect and validate complete enrollment, lock and recovery plans before signing. Guest programs receive no persistent signer secrets.

Retained ML-DSA-44 preparation must remain bound to the key, relay, program and account format required by the selected Q-Day version. Measure recovery fees separately from setup, lock, refundable rent and priority settings. Historical wallet-test reductions are not QORVA benchmarks.

Select exact Solana and Q-Day dependencies after inspecting actual versions and compatibility at the relevant milestone. No on-chain transaction, dependency upgrade or deployment is authorized by this decision alone. Sui and native code targets remain deferred.
