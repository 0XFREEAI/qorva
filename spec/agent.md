# M8 · Agent settlement

The [qorva-agent crate](../crates/qorva-agent) runs outside the compiler and guest interpreter. It manages **one fixed payment policy and one authoritative local SQLite ledger per vault**. A model can propose a typed operation. The trusted scheduler selects proposals, advances local work and requests external decisions. The host includes no model API key, model provider, production transaction sender or wallet.

## Try it

```sh
cargo build --locked --release --bin qorva-agent
node tools/agent/demo.mjs
cargo test --locked -p qorva-agent
```

The [demo](../tools/agent/demo.mjs) adds four disposable Ed25519 public keys to the [example policy](../examples/agent.json). It checks a wrong-unit proposal, exercises a payment in separate CLI processes, simulates a lost response and applies the same synthetic receipt twice. It removes its temporary database on exit.

## API and isolation

Use `qorva-agent operator PATH` with one schema-defined JSON command on stdin. The Rust entry points are [execute, propose and decode](../crates/qorva-agent/src/lib.rs). An operator initializes a new file with `{"command":"init","policy":...}`. A second initialization is refused. Only initialization creates a ledger. Use a private local directory with reliable SQLite file locking and synchronization.

An untrusted model should reach **only** the proposal function via an isolated broker. The equivalent CLI mode is `qorva-agent propose PATH`. The broker fixes both arguments and forwards just the JSON. The model must never receive a shell, database path control, filesystem access, approval keys or an operator command channel. Apply ingress rate limits and storage quotas at the broker. The word `operator` is a CLI selector, not an authentication mechanism.

Each CLI request is at most 8,192 bytes. The strict [wire types](../crates/qorva-agent/src/model.rs) reject duplicates, unexpected fields, unsupported units, floating point numbers, negatives where unsigned values are required and integer strings. Quantities and clock values are bounded by 2^53 − 1. With raw SPL units and lamports no rounding occurs. Identifiers are nonzero lowercase hex strings of exactly 32 bytes, except signatures of 64 bytes. Exit codes are 0 for success, 2 for invalid JSON or shape, 3 for rejected commands and 5 for storage errors. A missing response always requires a read before deciding what to do.

| Command | Fields | Meaning |
| --- | --- | --- |
| `init` | `policy` | Immutable vault, limits and four public keys |
| `propose` | `intent` | Insert or find an exact operation |
| `tick` | `id` | Advance bounded local work or select the next external role |
| `validate`, `reserve` | `id` | Drive the two local checks separately |
| `authorize` | `statement`, `proof` | Check role signature and apply its typed action |
| `uncertain` | `id`, `attempt` | Acknowledge a missing response and keep the hold |
| `expire` | `id` | Close an expired operation that has never received a permit |
| `get`, `history` | `id` | Return the operation or latest 64 events in reverse order |
| `audit` | none | Replay the full event journal against the projections without advancing the clock or issuing a permit |
| `budget` | none | Current accounting and available allowances |
| `pending` | `after` | Up to 32 open rows in creation order, starting after cursor 0 |

The [recorded workflow](../docs/evidence/m8-localnet.json) includes a full policy, intent, role proofs and journal for offline inspection. Never use the fixture keys or identifiers for a new vault.

## Identity and authorization

An intent binds schema 1, scope, nonce, exclusive expiry, raw transfer amount, fee cap in lamports and compute limit. Scope binds principal, operation `vault_transfer`, chain genesis, program, source, mint, destination, `spl_raw` unit, policy version and artifact digest. In the validator harness the artifact is the M6 manifest binding. The generated program fixes the accepted amount. A different proposal cannot select a different amount, destination or compute limit.

Policy and operation IDs use SHA-256 over domain-prefixed compact JSON in Rust struct field order. The operation preimage includes the policy ID and the complete intent. A blockhash or transaction signature has no part in the operation ID. A nonce is unique across reservations in this ledger. A settled nonce remains occupied. Unsent closures and proven rejections free it for a different intent. Every signed transaction identity stays bound to its original operation.

The signer of a host action signs the ASCII prefix `qorva/agent/authorization/v1`, one zero byte and the compact JSON serialization of the statement in Rust field order. Use `Statement::message` as the reference. A statement consists of `id` followed by the tagged action object. See the [demo signer](../tools/agent/demo.mjs) for interoperable encoding. Only public keys, signed statements and public transaction identifiers are stored.

| Role | Allowed action | Obligation |
| --- | --- | --- |
| Approver | `approve`, `cancel` | Review the full intent and policy ID. Cancellation ends before any dispatch. |
| Signer | `signed` | Independently validate the real transaction, chain, account privileges, budget, amount, deadline and fees. Retain the signed bytes and attest to the transaction signature, SHA-256 wire digest and last valid block height. |
| Submitter | `dispatch` | Authorize a numbered attempt for that digest. Send only the matching bytes on a new committed permit. |
| Observer | `absent`, `settle` | Read signature history and replay state. Authenticate finalized results and actual fees before settlement. |

Role signatures are host attestations. The external signer verifies the Solana wire. The observer must verify actual network evidence. The host alone cannot prove that those services are honest. The test harness controls all four distinct keys in one process. Independent production custody remains out of scope.

## Scheduling and recovery

```text
proposed → validated → reserved → approved → signed → submitted
                                                        ↓
                                           reconciliation_required
                                                ↓              ↓
                                           retry_ready    finalized / failed
                                                ↓
                                            submitted
```

1. Enumerate `pending` pages using the last returned cursor, restarting at zero on a new scan. Persist application scheduling choices separately. Call `tick` for the selected ID. It validates and reserves atomically, expires unsent work or identifies the next external service. It returns `request_approval`, `request_signature`, `request_submission`, `request_retry`, `reconcile` or `closed`. It never sends a transaction.
2. Only a fresh dispatch transition returns `broadcast: true`. The host commits `submitted` before returning this permit. The sender checks wire digest, expiry, live block height and operation state immediately before sending. A crash on either side of this boundary leaves the same durable obligation. After restart a tick treats a submitted operation as uncertain. A duplicate request cannot release another permit.
3. For a retry, check signature history, the vault binding and the live nonce. The observer attests to the same signature and attempt, a nonce exactly one below the requested nonce and a height within validity. Its observation must be at or after dispatch, no later than the trusted clock and less than ten seconds old. Dispatch requires a new submitter signature, the same wire digest and the exact next attempt. At most three permits can be issued. The host never rebuilds an ambiguous payment.
4. A missing or expired transaction, unavailable RPC, exhausted retry allowance or ambiguous nonce leaves funds reserved. A matching late receipt can still settle. A successful finalized receipt requires the exact amount and requested post-payment nonce. A finalized rejection requires zero transfer and the unadvanced nonce. Either outcome charges the attested fee once, bounded by its reservation. A conflicting result is rejected. Same-request replays return current state without reapplying changes.

## Clock and accounting

The operator trusts the OS Unix clock in seconds. Within the same SQLite write lock the host rejects time earlier than the last committed reading. It accepts new proposals for up to 86,400 seconds. The configured period is 60 to 31,536,000 seconds, indexed by floor division from the Unix epoch. A forward clock jump can trigger early rollover. Solana slot expiry and block height remain separate constraints.

```text
available asset = period limit − current period settled − all outstanding asset holds
available fees  = period fee limit − current period paid fees − all outstanding fee holds
```

The [ledger](../crates/qorva-agent/src/schema.sql) uses WAL, FULL synchronization and immediate write transactions. State, nonce claim, signature binding, budget and journal changes commit together. There is no network call inside the database transaction. Late receipts book against the original reservation period. The cap limits authorizations by period. Finalizations from several prior periods can land within one later wall-clock period. Never distribute independent writable copies or restore an old snapshot as a live spending authority.

## Reproduce the local validator test

Build both executables on the host, then use Linux or WSL with the [M6 tools](solana.md) and solders 0.29.0. Use a fresh output directory. On WSL, add the `.exe` suffix for Windows binaries.

```sh
cargo build --locked --release --bin qorva --bin qorva-agent
python3 tools/solana/agent_localnet.py --compiler target/release/qorva --host target/release/qorva-agent --out target/agent-localnet
```

The test loads two independent generated SBF binaries in a disposable Agave 4.4.2 validator. It routes the first guarded payment through the agent. The first permit is dropped before broadcast. After an absence check the second permit sends identical bytes. The sender exits after RPC acceptance, before forwarding the response. The observer retrieves the finalized wire, checks metadata, token deltas and program return data, then attests to the receipt. A repeat settlement leaves all counters unchanged.

The [tests](../crates/qorva-agent/src/tests.rs) replay the published authorizations against a new database, check spending races, malformed intents, expiry, stale observations, unauthorized roles, duplicate commands and fee reconciliation. A separate child-process test exits immediately before and after each commit in successful and rejected workflows, including initialization. This checks process loss on working storage. It does not simulate physical disk loss or prove public chain finality.


## Ledger reconciliation

Run `echo '{"command":"audit"}' | target/release/qorva-agent operator PATH` against the authoritative ledger. Compare the returned policy ID to the independently approved value. The command takes an immediate transaction lock and leaves persistent data unchanged.

Before `budget`, `reserve`, `tick` and every `authorize`, the [reconciler](../crates/qorva-agent/src/audit.rs) replays stored event requests in SQLite rowid order into a new in-memory database. It verifies time ordering and signed role statements, discards each simulated permit and compares operations, nonces, signatures, budgets and journal rows. The host checks time again before applying new work. A disagreement blocks the command. Ordinary reads, proposals and history are diagnostic or intake operations. They do not certify consistency.

The single writer holds the lock throughout replay. Cost and scratch memory grow with journal size. Limit broker traffic and benchmark realistic ledger histories before considering deployment. Preserve row order during backups. An independently provisioned checkpoint is still needed to detect a coherent rollback or fork. On disagreement stop transport, retain the database and WAL together, compare with independently verified receipts, and reconcile outstanding holds before re-enabling any sender. Never clear holds by deleting rows.
