# M7 · Q-Day recovery on Solana

The [host adapter](../adapters/qday) targets sponsored, delayed v4 vault recovery with one classic SPL account and a SOL deposit. A separate Node process handles signatures. Neither QIR nor the generated M6 SBF program receives keys, runs JavaScript or calls Q-Day. M7 uses the existing Q-Day deployment.

## Verify the recorded workflows

From the repository root with Node 26.1.0 and npm, install the locked dependencies and replay the public evidence.

```sh
cd adapters/qday
npm ci --ignore-scripts --no-fund
npm test
node verify.mjs fixtures/fresh.json
node verify.mjs fixtures/retained.json
```

The two [fixtures](../adapters/qday/fixtures) are schema 1 compact UTF-8 JSON without trailing whitespace, limited to 256 KiB each. Preserve the original bytes. The [report](../docs/evidence/m7-devnet.json) includes file hashes, roles, addresses, transaction IDs, slots, negative simulation results and the deployment snapshot. The test suite compares the report with the signed evidence.

For a read-only network check, run the following commands from the same directory.

```sh
node verify.mjs fixtures/fresh.json --refresh
node verify.mjs fixtures/retained.json --refresh
```

The verifier authenticates the wire messages offline, then retrieves every transaction at finalized commitment, compares the evidence digest and reads the current frame, token, policy, upload and cache accounts at or after the claim slot. The command can fail if history expires, the program changes, the RPC throttles requests or the destination later moves the assets. A failure needs investigation. Offline success cannot establish current state.

## What the verifier checks

1. [Admission](../adapters/qday/protocol.mjs) accepts an exact intent schema. It binds genesis, program, profile, owner, relay, destination, mint, token, raw amount, deposit, recovery key fingerprint, cutoff, cache selection and rent. A per-action SHA-256 ID includes the SDK integrity and ELF digest. It excludes recent blockhashes. This ID identifies approved semantics. The host must separately authenticate the approval.
2. [Plan validation](../adapters/qday/adapter.mjs) reads the deployment and current accounts. The devnet path calls `createEnrollmentPlan`, `createLockPlan` and `createRecoveryPlan`. The adapter reconstructs the expected sequence with the pinned SDK's lower-level builders and compares program IDs, bytes, ordered accounts, privileges, signers, budget and release policy. It sends reconstructed instructions through `sendPlan`. The two paths share SDK code.
3. The relay sponsors every transaction. Enrollment and lock also need the owner. Fresh preparation needs its cache account signer. The final recovery needs the relay and destination. The original owner is absent from all recovery messages. The signer wrapper compares message bytes and verifies returned signatures. The host rechecks block height before broadcast and polls status by transaction signature. Reconcile an uncertain submission before any retry.
4. [Evidence verification](../adapters/qday/evidence.mjs) checks canonical legacy transactions, Ed25519 signatures, message equality, ordering and phase. Five signed append instructions per proof carry a 1,312-byte ML-DSA-44 public key and 2,420-byte signature. The adapter reconstructs the asset state and v4 message, checks the enrolled key hash and uses the SDK's `prepareVaultProof` with Node crypto for both lock and recovery. The claim binds the new destination. Devnet also requires `verifyDevnetPair` for the final lock and claim.
5. Each transaction must balance fees, rent, refunds and deposit transfers. The verifier checks the same token account and mint, zero decimals, unchanged raw quantity and authority transitions from owner to frame to destination. The live read also checks recovered slot, destination commitment, remaining frame rent and temporary account closure.

Signed messages commit to transaction contents. They do not authenticate RPC balance arrays, execution results, slot numbers, deployment history, publisher identity or finality. The host trusts the selected RPC and currently installed program. A later upgrade is possible. ML-DSA-44 protects the Q-Day application authorization. Ordinary Solana transaction signatures, upgrade authority and consensus remain separate assumptions.

## Deployment and profile

- [SDK source](https://github.com/0XFREEAI/q-day-continuity/tree/7f9cbf836b286356b016ff4265e5b28bc7d914ed) matches the installed runtime for `@qdayguy/q-day-continuity@0.3.0-rc.6`. The [lockfile](../adapters/qday/package-lock.json) and [profile](../adapters/qday/protocol.mjs) pin npm integrity. Review upstream changes before updating either.
- [Devnet program](https://explorer.solana.com/address/8TBPZA3Fn7vyUtJHVKmPDBf4fh1vY8cXQwzNyeB4tGmn?cluster=devnet) uses the upgradeable loader. [Network checks](../adapters/qday/network.mjs) bind the endpoint, genesis, executable, ProgramData link, authority, deployment slot 536343229 and SHA-256 of the ELF. The local validator loads the same bytes under its own genesis with separate deployment checks.
- The driver uses a zero-decimal classic mint without mint or freeze authority after setup and no delegates or close authority. The host caps the deposit at 10 million lamports. Only legacy transactions with 5,000 lamports per signature and no priority fee are accepted. Preparation requests 1,350,000 CU and the final lock or claim requests 500,000 CU. These are limits.
- The instruction inspector recognizes registration, upload, append, preparation, lock, recovery, release, cancellation, guardian binding, rotation, guardian voting, veto, acceptance, exit voting and exit. Policy changes are inspection-only. A policy account or changed key invalidates this profile. There is no Token-2022 or DeFi dispatch.

## Cache, interruption and replay

A retained cache must match the admitted account, program owner, non-executable flag, rent, 20,616-byte layout, `QDAYKEY3` header, recovery key hash and sponsoring relay. The program validates the prepared data during execution. A matching header alone cannot authorize a claim. Fresh preparation allocates another account. Each path verifies the entire recovery proof.

The harness interrupts each lock after the begin instruction and two chunks. It rejects an alternate proof and resumes the original only at the 1,600-byte prefix, with the expected upload PDA, owner, layout, rent and bytes. Other partial states require manual reconciliation. The relay funds each upload and cache. A normal lock releases the upload and optionally retains its cache. The claim releases both temporary accounts. For abandoned attempts `inspectCleanup` produces separate unsigned cancellation or refund instructions for review. No automatic cleanup is sent. Releasing a cache revokes its reuse and grants no recovery authority.

## Measured results

Each independent test vault held 100 raw units of its own disposable mint and 1,000,000 lamports. Both used the same relay and recovery key with distinct owners and destinations. No original owner key was passed to the recovery stage.

| Devnet path | Enroll | Lock | Recover | Recovery fees | Claim slot |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fresh | 1 | 8 | 8 | 50,000 | 536984315 |
| Retained | 1 | 8 | 7 | 40,000 | 536984438 |

Recovery fees fell by 10,000 lamports (20%) in this pair. Reuse saved the two-signature preparation. Each enrollment cost 10,000 and each lock cost 50,000 lamports. Each released upload returned 9,970,400 lamports and each released cache returned 53,415,800. The retained cache stayed funded between lock and claim. Across both runs the dedicated test payer's net decrease was 6,566,000 lamports including setup, deposits, persistent accounts and fees. Setup IDs are recorded separately from the 33 signed workflow records. This observation is specific to the fee policy and test accounts.

Each devnet path also ran two unsigned RPC simulations before claim. A different refund relay returned `InvalidChunk` (6012) and a substituted destination returned `InvalidRecoveryProof` (6010). These transactions were never broadcast. Early recovery, inconsistent resumption and post-claim replay were rejected by host or SDK checks. The [offline suite](../adapters/qday/test.mjs) also mutates messages, signatures, caches, policy, receipts and fees.

## Reproduce with disposable assets

Run from `adapters/qday` on Linux or WSL with Python 3, Agave 4.4.2 and Node 26.1.0. The local harness accepts an ELF matching the pinned SHA-256 only. Obtain a copy from the reviewed deployment or a matching [source build](https://github.com/0XFREEAI/q-day-continuity/tree/4fa4969a6b44431135b54f0f3f027e5bfb332b57). The local harness runs a temporary ledger on loopback and uses the SDK instruction builders directly because the high-level planner requires devnet.

```sh
mkdir -p runs
python3 localnet.py /path/to/qday.so runs/local-attempt
```

**The following command spends test SOL.** Use it only for an authorized devnet run with a dedicated disposable payer funded with at least 0.25 devnet SOL for temporary rent. Set `QDAY_DEVNET_PAYER` to a protected Solana keypair file outside the repository and `QDAY_DEVNET_PAYER_ADDRESS` to its public address. Never export a browser wallet. Use a new output directory each time.

```sh
node run.mjs --devnet runs/devnet-attempt
```

The driver journals progress and writes public artifacts. It discards temporary owner, recipient, mint, account and ML-DSA-44 keys on exit. Interruption can strand disposable funds. There is no durable signer recovery. CI uses only offline replay. The reported devnet executions used Node signers. Real Phantom, Solflare and hardware signing require a separate authorized run.


## Signing and evidence boundaries

The adapter checks the pinned deployment while preparing the plan, then again after signing the first and last batches before submission. This includes resumed plans. Every batch checks block height after signing. The RPC view can still lag a change, and submission is a separate network operation. Reconcile partial completion before retrying.

The evidence reader opens one file descriptor, requires a regular file, and reads at most its initial size plus one byte within a 256 KiB payload limit. It rejects size drift and ambiguous JSON. The [fresh](../docs/evidence/m9-fresh-evidence.json) and [retained](../docs/evidence/m9-retained-evidence.json) bundles use disposable genesis identities. Run `npm test --prefix adapters/qday` to verify both against the localnet report. RPC finality and live account observations remain separate trust assumptions.
