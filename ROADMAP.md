# Roadmap

| Milestone | Scope | Status |
| --- | --- | --- |
| M0 | R0 specification, threat model, workspace, decisions and CI | Implemented |
| M1 | Lexer, parser, static checking, reference interpreter, CLI and real programs | Implemented |
| M2 | Transactional linear resources and capabilities | Implemented |
| M3 | Executable guard coverage and finite policy evidence | Implemented |
| M4 | Authorized migration and versioned evidence | Implemented |
| M5 | QIR validation and Wasm differential execution | Implemented |
| M6 | Restricted Solana backend and local validator tests | Implemented |
| M7 | Versioned Q-Day adapter and authorized devnet workflows | Implemented for delayed v4 recovery |
| M8 | Durable agent budgets and settlement | Implemented for one vault per ledger |
| M9 | Research preview hardening and review preparation | [Implemented](docs/preview.md) |

The [M4 migration profile](spec/migration.md) covers in-memory policy upgrades on the interpreted vault. The [M5 profile](spec/qir-wasm.md) compares the reference interpreter with compiled WebAssembly. The [M6 backend](spec/solana.md) runs generated Rust programs on a local validator. The [M7 host adapter](spec/qday.md) verifies Q-Day recovery locally and on devnet. The [M8 agent host](spec/agent.md) coordinates approved payments and crash recovery. M9 records scoped reproducibility and performance evidence. External review remains pending. No production release is scheduled.
