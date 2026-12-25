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
| M7 | Versioned Q-Day adapter and authorized devnet workflows | Planned |
| M8 | Durable agent budgets and settlement | Planned |
| M9 | Research preview hardening and review preparation | Planned |

The [M4 migration profile](spec/migration.md) covers in-memory policy upgrades on the interpreted vault. The [M5 profile](spec/qir-wasm.md) compares the reference interpreter with compiled WebAssembly. The [M6 backend](spec/solana.md) runs generated Rust programs on a local validator. M7 begins with read-only Q-Day evidence. No production release is scheduled.
