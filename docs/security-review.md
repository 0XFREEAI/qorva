# Independent security review brief

**Status** — Prepared for external review. No independent audit, production approval or mainnet release has been completed. Original project author and technical contact on GitHub — **0xFree**.

## Intake

1. Agree on an exact commit and record `git rev-parse HEAD` in the engagement. Compare the [build inputs and hashes](evidence/m9-rebuild.json), [dependency inventory](evidence/m9-dependencies.json) and [benchmark record](evidence/m9-benchmarks.json) with that checkout. A record copied from an untrusted checkout is not an independent trust anchor.
2. Read the [threat model](../spec/threat-model.md), [known limitations](../KNOWN_LIMITATIONS.md), [decision records](architecture/decisions) and [verification instructions](preview.md). Record deviations in OS, tool versions, target, fixture identity, assumptions and evidence provenance.
3. Reproduce the release gates in an isolated environment. Use disposable local assets and local validator keys. No access to production wallets, third-party accounts or funded networks is necessary. Treat public Q-Day receipts as historical inputs. External service interaction, deployment changes and live fund movement are outside this handoff.
4. Return a scope statement, assumptions, evidence of independent reproduction, prioritized findings, remediation advice, unresolved limitations and a retest report bound to a new revision. Record any area left unreviewed.

## Scope and review questions

| Priority | Component | Properties to review | Starting evidence |
| --- | --- | --- | --- |
| 1 | [Agent state machine](../crates/qorva-agent/src/transition.rs), [journal](../crates/qorva-agent/src/lib.rs), [accounting](../crates/qorva-agent/src/budget.rs) | Atomic hold before signing, concurrency, period rollover, role separation, lost acknowledgment, immutable attempt identity and one settlement | [Recorded signed journal](evidence/m8-localnet.json), [process termination tests](../crates/qorva-agent/src/tests.rs) |
| 1 | [Generated Solana runtime](../crates/qorva/src/solana/vault.rs.in) and [emitter](../crates/qorva/src/solana/emit.rs) | Deployment binding, top-level entry, distinct accounts, signer domains, canonical PDA, mint authorities, CPI conservation, nonce, expiry and runtime/CLI agreement | [Local validator tests](../tools/solana/localnet.py), [execution profile](../spec/solana.md) |
| 1 | [Linear grants and vault](../crates/qorva/src/vault.rs), [policy](../crates/qorva/src/policy), [migration](../spec/migration.md) | Grant scope, one consumption, rollback at each stage, guard extraction, exact approvals, no privilege expansion, asset and obligation preservation | [Vault](../crates/qorva/tests/vault.rs), [policy](../crates/qorva/tests/policy.rs), [migration](../crates/qorva/tests/migration.rs) |
| 1 | [Q-Day adapter](../adapters/qday) | Intent and plan equivalence, current program identity, key and relay binding, signature handling, refund destinations, interrupted proofs and trust in RPC | [Receipt verification](../adapters/qday/evidence.mjs), [devnet record](evidence/m7-devnet.json), [scope](../spec/qday.md) |
| 2 | [Frontend](../crates/qorva/src), [QIR](../crates/qorva/src/qir), [Wasm](../crates/qorva/src/wasm) | Strict decoding, bounds, typed control flow, checked integer semantics, host imports, source binding, failure equivalence and shared implementation assumptions | [Cross-engine tests](../crates/qorva/tests/wasm.rs), [mutation gate](../tools/preview/mutate.py) |
| 2 | [Build controls](../tools/preview), [CI](../.github/workflows/ci.yml) | Supply chain, lockfile provenance, executable identity, deterministic generation, archive allowlist and evidence freshness | [Preview guide](preview.md), [M9 decision](architecture/decisions/0010-research-preview.md) |

## Explicit trust and attention areas

- A principal, symbolic vote, CLI flag or matching hash cannot establish the human controller. Review how an integrating host selects the policy, artifacts, signers and approved intent.
- The agent ledger assumes a single authoritative database, consistent time, trustworthy storage, correct role services and a transport respecting issued permits. Restore from a stale backup, database forks and disk loss need independent operational controls. Unknown outcomes can keep holds indefinitely.
- A completed simulated transaction, finalized application receipt and cluster finality are separate facts. The local validator and offline verifier share some implementation dependencies with the host. Assess common-mode errors and unsupported profiles explicitly.
- A generated Solana vault has no rescue path and uses the classic SPL Token program. Compiler output and its loaded bytes both require review. The Q-Day adapter trusts the separately maintained SDK and selected deployment. This engagement covers integration, not an audit of the upstream SDK, signature primitives, consensus, browser wallets or hardware.
- The SBF dependency lock includes `bincode 1.3.3`. [RUSTSEC-2025-0141](https://rustsec.org/advisories/RUSTSEC-2025-0141.html) records an unmaintained package with no patched version. The system instruction interface uses the bincode feature. Preserve wire compatibility when evaluating replacements and repeat compilation, byte checks and validator tests after any change. The gate keeps this exact maintenance warning visible and rejects additional warnings. No exception is granted for vulnerability findings.

## Reporting and retest

Send findings using the [private reporting process](../SECURITY.md). Keep credentials, seeds, confidential traces and personal data out of public issues. Use the following fields for each finding.

| Field | Required record |
| --- | --- |
| Identity | Finding ID, reviewer, review date, commit, artifact and dependency digests |
| Impact | Affected property, trust boundary, necessary preconditions, affected profiles, severity rationale |
| Evidence | Minimal disposable fixture, expected and observed results, reproduction command, redacted output |
| Remediation | Change owner, tracking reference, regression test, fix commit and outstanding dependencies |
| Verification | Independent retest on exact revision, outcome, reviewer, date and residual uncertainty |

Keep unresolved custody, incorrect settlement, authority bypass, artifact substitution or loss of asset conservation as release blockers for financial use. Preserve the initial finding alongside remediation evidence. Do not infer an audit opinion from test counts.
