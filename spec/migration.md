# M4 · Exact-version vault migration

Author — 0xFree

## Run the transition

Build with `cargo build --release --locked --bin qorva`. Use `target/release/qorva.exe` on Windows or `target/release/qorva` on Linux. Commands below assume the binary is on PATH.

```sh
qorva diff examples/guarded.qorva examples/treasury.json examples/guarded.qorva examples/treasury-v2.json
qorva migrate examples/guarded.qorva examples/treasury.json examples/guarded.qorva examples/treasury-v2.json --governors guardian,backup --approve guardian,backup --expires-at 80 --trust-host --prepay owner,guardian
```

The [source policy](../examples/treasury.json) permits any one domain to enter the program and requires two to pay. The [target policy](../examples/treasury-v2.json) raises entry to two and lowers the per-grant ceiling from 40 to 30. The payment rule still requires two. The optional prepayment runs the real [guest program](../examples/guarded.qorva) under v1 before proposing v2.

| Observable | Genesis | After payment | After migration |
| --- | ---: | ---: | ---: |
| Source balance | 100 | 75 | 75 |
| Destination balance | 0 | 25 | 25 |
| Remaining allowance | 60 | 35 | 35 |
| Transfer event count | 0 | 1 | 1 |
| Policy version | 1 | 1 | 2 |
| Revocation epoch | 0 | 0 | 1 |
| Last committed nonce | 0 | 0 | 1 |

```sh
qorva diff examples/guarded.qorva examples/treasury.json examples/guarded.qorva conformance/expanded-v2.json
```

Expect exit 6. The [expanded policy](../conformance/expanded-v2.json) passes its own three M3 scenarios. Comparing all eight vote sets exposes two new permissions. Guardian alone and backup alone could each authorize payment. Either change blocks migration.

## Eligibility and comparison

`migration::compare` compares two immutable [M3 reviews](policy.md). An eligible static difference still requires live state checks and explicit approval. Both reviews must pass. Version arithmetic uses checked unsigned addition and requires exactly v → v+1.

The profile keeps the same resolved interpreter executable, state layout, profile, dependencies, policy name, source and destination accounts, owner principal, asset, revocation domain, original budget, initial balances, initial slot, ordered credential domains and scenario assumptions. The target may shorten grant lifetime or lower its per-grant ceiling. The profile rejects budget changes, including increases that might reset spent allowance.

The verifier evaluates each function's actual approval predicate for every vote subset, including unreachable functions and combinations absent from the scenarios. A single new grant blocks the transition, even if another guard would still stop a payment. Changes to unused declarations remain visible in the comparison. Function IDs refer to the compared artifact. Unsupported code or layout changes return an inconclusive comparison and cannot migrate. Names in changed function records are diagnostic labels. This profile supports policy-only updates. It supplies no rename inference, code patching, persistent definition identity or layout conversion.

A new report binds the target policy. The old report remains evidence for the old artifact alone. Machine-readable differences contain the two artifact records, changed fields, function interface changes, checked mask count, expanded and narrowed witnesses, invalidated evidence flag, blockers and status.

## State and authority

The embedding opens one `ManagedVault` from the reviewed source. The wrapper owns the live M2 vault. It exposes guarded transfers and host operations without exposing a raw mutable vault. The legacy M2 version setter has no access to managed state.

- The host explicitly designates a fixed electorate at inception. All designated domains must approve. At least two distinct domains with distinct principal labels are required. The profile rejects ambiguous principal aliases and requires every governor to be trusted across every source scenario. Input labels alone cannot establish independent custody. The host supplies authentication, independence and logical time.
- The destination cannot nominate its own approvers. A revoked governor blocks migration. Revoking a payment domain survives the upgrade. A grant issued before migration cannot spend under the new version. Real credential signing, governance recovery and governor replacement are outside this profile.
- The live owner, policy and account identities must agree with the active review. Cumulative source debit, destination credit and allowance consumption must agree. The vault retains both balances, spent allowance, revoked domains and the original transfer events. No migration mint, burn, transfer or event rewrite occurs.
- The host tracks outstanding obligations by ID. Any pending obligation blocks publication. Opening or settling one advances the epoch, invalidating outstanding grants and earlier proposals even if the pending set returns to empty. Guest code has no external settlement interface.

## Lifecycle and replay

1. **Propose.** Check eligibility and live invariants. Capture the exact source and target versions, policy bytes and executable identities through their digests, both report digests, the affected snapshot, next nonce, issue slot and exclusive expiry. The expiry cannot exceed either grant lifetime.
2. **Approve.** Recheck the instance, nonce, outstanding obligations, deadline and live snapshot. Require the exact original electorate with no missing, additional or duplicate domain. An opaque in-process approval is bound to this proposal. No public constructor or deserializer accepts approval bytes.
3. **Execute.** Repeat freshness and approval checks under exclusive access. Stage the receipt and epoch increment. A cancellation callback may stop execution at the last point before publication. Once publication begins, there are no remaining fallible operations or callbacks. Install the new policy version, epoch, nonce and target review while retaining the vault's assets and history.
4. **Retry or reject.** Cancellation leaves state and nonce unchanged. A payment, revocation or obligation change requires a fresh proposal. A successful transition consumes its nonce and invalidates competing proposals for that nonce. An approval for a different expiry, policy digest or source artifact cannot substitute for the original.

The receipt contains the intent, commitment, approvals bitmask, execution slot and resulting snapshot. Domain bit positions follow the policy's ordered domain list. For independent comparison, the commitment is SHA-256 over compact UTF-8 JSON of `["qorva.migration.v1", intent]` with recursively sorted object keys. The [CLI conformance harness](../tools/check_cli.py) recomputes this in Python. A private process-local identity also prevents approval reuse between distinct vaults with identical labels and snapshots.

Each CLI invocation is disposable. Use one live Rust instance for multiple transactions, revocation, cancellation and replay tests. Host approval names are symbolic and the receipt is unsigned. No state survives process exit. Repeating the CLI command constructs a fresh simulation. No crash recovery or atomicity across independent systems is claimed.

See [ADR 0005](../docs/architecture/decisions/0005-managed-migration.md) and the [executable migration tests](../crates/qorva/tests/migration.rs).
