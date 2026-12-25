# M3 · Authorization and finite policy evidence

Author — 0xFree

The [guarded vault](../examples/guarded.qorva) makes one 25-unit transfer. Its entry accepts any one of three domains. Its payment helper requires two distinct approvals. The [policy](../examples/treasury.json) names the domains, initial balances, transfer limits and three scenarios. Each verification attempts real interpreter executions with disposable state.

## Run and reproduce

Build once with `cargo build --locked --release --bin qorva`. Use `target/release/qorva.exe` on Windows or `target/release/qorva` on Linux. The commands below assume the chosen binary is on PATH. Use the same binary and byte-identical inputs throughout a replay.

```sh
qorva verify examples/guarded.qorva examples/treasury.json
qorva inspect --security-abi examples/guarded.qorva examples/treasury.json
qorva simulate examples/guarded.qorva --policy examples/treasury.json --approve owner,guardian --trust-host
```

The successful simulation commits one event. Source and destination balances are 75 and 25. With only `--approve owner`, admission of the policy still succeeds, then the payment guard rejects execution with `R_GUARD`. The host flag explicitly accepts this simulated approval source. Anyone running the CLI can name a domain. This command provides no identity authentication or signing.

```sh
qorva verify conformance/missing_guard.qorva examples/treasury.json
qorva verify examples/guarded.qorva conformance/weak_quorum.json --json > counterexample.json
qorva replay examples/guarded.qorva conformance/weak_quorum.json counterexample.json
```

The first two commands intentionally exit 6. Use a shell that preserves UTF-8 output when redirecting. The third exits 0 and reports `properties_passed: false`. Reproducing a rejection confirms the evidence matches, while the original policy remains rejected.

| Property under owner control by the adversary | Two approvals | One approval |
| --- | --- | --- |
| Unauthorized committed transfer reachable | No, both reachable masks evaluated | Yes, mask 1 |
| Authorized transfer reachable | Yes, guardian and backup | Yes, guardian |
| Strict admission | Accepted under the listed assumptions | Rejected |

The failing trace starts at zero approvals. The adversary supplies the owner vote, mask 1. The entry and payment rules now both pass. Submission commits 25 units to account 2. The report contains the resulting balances and host-generated event. This is an authorization-model counterexample under an explicit assumption about a credential.

## Binding and runtime enforcement

`guard(policy_name, rule_name)` follows the optional effects clause. It binds a function to one named rule in the supplied policy. The complete policy, including its vault version, enters the evidence digest. A changed policy requires a fresh review. The source name by itself pins no version.

1. Type checking resolves every call to a function index or built-in and records its owning function. The interpreter dispatches through this table. The inventory includes the public entry, guarded helpers and each withdrawal and deposit, including dead code and nested argument expressions.
2. Strict coverage requires an explicit rule on the entry and every function directly performing a protected operation. Calling through a guarded parent does not cover an unguarded helper. Each operation references its function record, rule and source byte span. Withdrawal accounts for allowance and source mutation. Deposit accounts for credit and event staging. Publication belongs to the entry transaction.
3. The same rule evaluator supplies permissions to both scenario exploration and strict execution. The runtime checks entry to each guarded function and rechecks protected built-ins at dispatch. Existing grant, balance, conservation and rollback checks remain in force.
4. `check` performs language checks only. `verify` checks coverage and scenarios. A guarded program is rejected by ordinary `run` and unreviewed `simulate`. Unannotated M2 simulations remain explicitly available as a compatibility profile. Passing a policy to `simulate` always requires strict review.
5. Only a fresh in-process review with all obligations checked and explicit host trust can run a submitted vote set. Reviewing the fixture never modifies an external vault. Reports cannot grant permission. The Rust API is `qorva::policy::verify(&program, policy_bytes)` followed by `review.simulate(&["owner", "guardian"], true)` for this fixture.

## Finite model v1

Use [treasury.json](../examples/treasury.json) as the full input schema example. UTF-8 JSON records require named fields. Unknown fields, duplicate fields, duplicate identifiers, undeclared domains, repeated votes and invalid thresholds are rejected. The source, policy and report have separate size limits.

- `vault` identifies the principal receiving a single transfer grant, two different accounts, one asset, cumulative budget, policy version and revocation domain. `initial` sets the two balances, grant limit, expiry and fixed logical slot.
- `domains` lists credential failure domains with explicit principal labels. One domain casts at most one vote, regardless of key count. A domain reused across rules has the same state. Distinct domain declarations are host assumptions. The verifier does not establish independent custody. Model common control by sharing a domain or setting correlated decisions explicitly.
- Rules use `all` (AND), `any` (OR) or `threshold` (at least k distinct domains). Empty sets are invalid for every operator. Only threshold takes a count, in 1 through the number of listed domains. Arbitrary predicates are unsupported.
- Each scenario names one decision per domain. A trusted domain is available to the legitimate actor alone. An adversary-controlled domain is available to the adversary alone, with the legitimate path conservatively assuming it can be withheld. Unavailable grants neither actor a vote. An unspecified or omitted decision makes both properties unknown.
- The vault host is modeled as issuing a scoped grant to the configured principal for each attempt. Both actors can submit through that same entry. Authentication of the principal's approval is modeled by the vote guards. There is no additional hidden signer check. A separate test revokes a fresh outstanding grant and submits all votes, requiring rejection with `R_REVOKED`.
- The guest profile exposes no delegation, capability issuance, policy updates, upgrade, recovery or external privileged calls. Issuance and revocation remain trusted host operations. No conclusion is available about other entrypoints, other state snapshots, real credentials, future transactions or blockchain execution.

### Search and interpretation

Start each actor at the empty vote set. A transition adds or removes one enabled domain approval. Submission at a state executes the resolved program against a fresh copy of the specified initial vault. Time and policy stay fixed. Submission ends that attempt. Only a successful commit **with a transfer event** counts. A returned integer, a staged event or an execution that rolls back cannot witness a transfer.

Breadth-first search processes domains in input order with a visited set for cycles. Identical masks share execution outcomes only within this review. A shortest witness lists approvals in declaration order and includes the submission outcome. Exhaustion without a witness records the final all-enabled submission and explored count. Replay recomputes the entire search.

| Obligation | CHECKED | VIOLATED |
| --- | --- | --- |
| Coverage | Resolved guards and transfer operations present | Missing guard with operation ID and span |
| Revocation | Stale grant rejected | Expected rejection absent |
| Integrity | Fixed point without an adversary transfer | Adversary transfer witnessed |
| Availability | At least one legitimate transfer witnessed | Fixed point without a legitimate transfer |

Availability assumes any enabled votes can be scheduled and submitted. It establishes existence under these conditions. It gives no deadline or fairness guarantee. Unknown guards, missing transitions, unspecified decisions, unfinished searches and unresolved interpreter limits produce `UNKNOWN`. Unsupported targets or predicates produce `UNSUPPORTED`. A concrete witness can decide an existential query before exhaustion. Strict admission rejects every required result other than `CHECKED`.

| Bound | Value |
| --- | ---: |
| Policy bytes / replay bytes | 65,536 / 8,388,608 |
| Domains / rules / scenarios | 8 / 32 / 16 |
| States per actor per scenario | `state_bound` in 1–256 |
| Distinct vote sets in one review | At most 256 |
| Interpreter steps / iterations per loop / call depth | 4,096 / 1,024 / 64 |

## Artifact identity and replay

The schema v1 Security ABI records SHA-256 digests of source bytes, exact policy bytes, checked AST with resolved call sites and inferred effects, embedded Cargo.lock, interpreter host executable and target profile. The compiler package version, toolchain pin, debug setting, operations, signatures, authority references, policy, assumptions and limitations are visible. Operation IDs belong to this artifact. QIR is explicitly null in M3.

The canonical report uses compact UTF-8 JSON with sorted object keys from the pinned serializer, ordered arrays and integer amounts. Replay compares a newly computed report byte for byte, allowing trailing CR/LF line endings. A rebuild, changed checkout line endings, altered trace, stale dependency lock, unsupported schema or substituted program can invalidate replay. Hashes bind inputs under a trusted local build and host. They do not authenticate the publisher. Inspection exports descriptive metadata only.

See [ADR 0004](../docs/architecture/decisions/0004-bound-vault-policy.md), [policy tests](../crates/qorva/tests/policy.rs) and [CLI checks](../tools/check_cli.py).
