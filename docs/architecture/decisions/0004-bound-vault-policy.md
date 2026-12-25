# ADR 0004 — Bind guard analysis to interpreted calls

Accepted for M3. Author — 0xFree

Use the type checker's resolved call table as the interpreter's call dispatch and inventory it before admission. Guard the vault entry and every function containing a protected operation, including unreachable code. Named function guards apply on entry and again immediately before their protected built-ins. Ordinary unannotated M2 simulation remains available for compatibility. Strict verification always checks coverage, including completely unannotated code. A guarded program cannot execute through the ordinary API.

For each explicit scenario, explore approval subsets for the intended actor and adversary independently. Each submission runs the exact checked program against a fresh simulated vault. A committed transfer is the observable. Include separate stale-grant rejection. This is finite single-transaction analysis. The trusted embedding authenticates votes and configures domains. Delegation, upgrade and recovery transitions are absent in the M2 guest profile and cannot be inferred from the model.

Bind reports to the source, resolved interpreter representation, policy bytes, host executable, lockfile and target profile using RustCrypto SHA-256. Use Serde for strict input records and deterministic structured output. Reports carry no authority. Replay recomputes the complete report locally. Keep QIR and other backends outside this schema until implemented.
