# Roadmap

| Milestone | Scope | Status |
| --- | --- | --- |
| M0 | R0 specification, threat model, workspace, decisions and CI | Implemented |
| M1 | Lexer, parser, static checking, reference interpreter, CLI and real programs | Implemented |
| M2 | Transactional linear resources and capabilities | Implemented |
| M3 | Executable guard coverage and finite policy evidence | Implemented |
| M4 | Authorized migration and versioned evidence | Planned |
| M5 | QIR validation and Wasm differential execution | Planned |
| M6 | Restricted Solana backend and local validator tests | Planned |
| M7 | Versioned Q-Day adapter and authorized devnet workflows | Planned |
| M8 | Durable agent budgets and settlement | Planned |
| M9 | Research preview hardening and review preparation | Planned |

The [M3 policy verifier](spec/policy.md) covers the interpreted vault. The next gate is authorized migration with exact-version approvals, replay rejection and state preservation. No production release is scheduled.
