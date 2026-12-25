# Mainnet readiness and security controls

**Decision — hold.** This is a maintainer review of the research preview. There is no mainnet deployment profile, independent audit opinion or authorization for financial use. The comparison starts at [f7dce53](https://github.com/0XFREEAI/qorva/commit/f7dce53c465f67459cae6fd2de867e584edb157d). Review the exact current revision together with its [build record](evidence/m9-rebuild.json).

## What changed

| Area | Baseline | Control and regression evidence |
| --- | --- | --- |
| Vault custody | The original source account relied on PDA control before initialization. After expiry, payments stopped with no exit. | [Deployment schema 2](../spec/solana.md#opt-in-source-return) requires a distinct refund key. The initial owner signs the handoff in the same transaction as initialization. After expiry the same owner and all voters must sign. Source ownership returns, the balance is preserved, and the state remains terminal. [Localnet](evidence/m9-localnet.json) covers rollback, wrong signer, early exit, insufficient quorum, stale nonce, changed destination, replay and reuse. |
| Agent accounting | Persistent projections were trusted when an operator made a decision. | [Replay](../crates/qorva-agent/src/audit.rs) checks every recorded action against a clean SQLite ledger under the writer lock. It verifies signed statements and compares all five projections including events. [Tests](../crates/qorva-agent/src/tests.rs) check inconsistent balances, lost records, time drift, role approvals, crashes and duplicate settlement. |
| Q-Day | Evidence input relied on path checks before a separate read. A signer could wait across deployment changes. | [Single-descriptor reads](../adapters/qday/evidence.mjs) enforce a size ceiling. [Submission](../adapters/qday/adapter.mjs) checks deployment again on the first and final signed batch and block height on every batch. [Tests](../adapters/qday/test.mjs) replay local and historical devnet records. |
| Supply chain | The SBF dependency gate allowed one maintenance warning. CI used moving action tags. | The [generated crate](../crates/qorva/src/solana/program.toml) uses the system interface's wincode feature. The [inventory](evidence/m9-dependencies.json) has 134 host, 110 generated program and 65 npm external entries. [CI](../.github/workflows/ci.yml) pins action commits and [dependency checks](../tools/preview/dependencies.py) allow no Rust warnings or known vulnerability exceptions. |
| Release evidence | Aggregate counts could stay unchanged while an individual case changed. | [Validation](../tools/preview/localnet.py) checks 108 named outcomes, error codes, instruction indices, execution limits, expiry, settlement, fee accounting, runner digests and signed bundle hashes. Rust replays the agent history and Node verifies the Q-Day transactions. |

## Other reviewed boundaries

- The [language and resource model](../spec/semantics.md) relies on a trusted host. Compiler checks, the interpreter and [Wasm](../spec/qir-wasm.md) exercise arithmetic, rollback, authenticity of generated artifacts and differential outcomes. Host resource isolation remains an operator responsibility.
- The [policy verifier](../spec/policy.md) checks finite scenarios. The [migration profile](../spec/migration.md) uses process-local state and simulated governors. Neither establishes real governance approval, durable migration or general program correctness.
- The [validator harness](../tools/solana/localnet.py) checks the deployed ELF, account snapshots and individual transaction results on a disposable validator. In the v2 run, three payments moved 60 of 100 units. The refund signer regained the remaining 40. The beneficiary retained 60. V1 stays unchanged for existing mappings. Use no real funds.
- The [agent rehearsal](../tools/solana/agent_localnet.py) settles a separate 25-unit payment once after an interrupted response. Its journal contains eleven events. The separate Q-Day [fresh](evidence/m9-fresh-evidence.json) and [retained](evidence/m9-retained-evidence.json) recoveries use a different disposable ledger. These exercises do not demonstrate a combined production custody system.
- The [reproduction guide](preview.md) covers isolated builds, CLI tests, conformance, dependency checks and benchmarks. To repeat expanded input coverage, use `python tools/preview/conformance.py --cases 256` and `python tools/preview/mutate.py --cases 256`. The [release tests](../tools/preview/test_preview.py) reject stale source, incorrect hashes, incorrect payment and custody results, missing cases and changed recovery evidence.

## Required before a production decision

| Owner | Evidence still required | Stop condition |
| --- | --- | --- |
| Independent reviewers | Signed scope, exact revision, artifact digests, findings, fixes and independent retest using the [review brief](security-review.md) | Unresolved funds, authority, correctness or availability risks |
| Governance and custody | Approved identities and thresholds, separate custody of signer keys, loader authority policy, lost-signer and backup restoration rehearsal | One operator controls the required approvals or no validated recovery procedure exists |
| Solana operators | Reviewed mainnet profile and mapping, pinned deployment and genesis, trusted RPC/finality policy, reviewed rollout limits and emergency procedure | Only local identities exist, observed deployed bytes differ, or custody cannot exit safely |
| Agent operators | External ledger freshness checkpoint, single-writer fencing, durable signed packet retention, independent receipt reconciliation and tested restoration | Forked or stale ledger, unresolved settlement, unreliable clock or unbounded reconciliation latency |
| Integration owners | Approved Q-Day deployment and dependency revisions, resumable upload reconciliation, documented failure handling and signed intent verification by independent services | Unsupported chain, program change, stale evidence or unclear outcome |
| Release owners | Independently reproduced candidate, authenticated provenance, incident contacts, monitored rehearsal and recorded go/no-go decision | Missing approval or artifact mismatch |

No automated test in this repository grants deployment authority. The static build example remains a v1 local fixture. The agent performs full replay under a write lock, which needs capacity testing before high-volume use. The new exit requires every designated signer. There is no emergency administrator.

## Incident handling

1. Stop new signing and broadcasting. Preserve the current revision, build manifest, ledger plus WAL, receipt identifiers and trusted clock readings. Keep keys and private logs out of public reports.
2. Reconcile every pending operation against independent chain observations. Keep ambiguous reservations held. Do not issue replacement transactions until the old message and nonce are resolved.
3. Compare the authoritative policy ID, deployed bytes, accounts and independent checkpoint with approved records. A consistent local replay alone cannot detect a complete rollback.
4. Report privately under [SECURITY.md](../SECURITY.md). Resume only after an independent retest, explicit approval and reconciliation of all outstanding obligations.
