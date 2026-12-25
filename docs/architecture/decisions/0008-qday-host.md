# ADR 0008 — Q-Day recovery belongs in the host

Accepted for M7. Extends [ADR 0002](0002-solana-and-qday.md).

## Decision

Use a private Node package with an exact npm lock and an explicit deployment profile. Keep signer handles and network access outside the guest. Reconstruct allowable instructions from a bounded intent and compare them to the SDK plan before signing. Treat unknown versions, policy accounts and transaction shapes as unsupported.

## Consequences

A final transaction pair alone lacks the public key and signature chunks. Keep signed enrollment, lock and recovery records together so an offline verifier can reconstruct both proofs. Retain a separate read-only refresh path for finalized RPC metadata and current accounts. The stronger live check depends on history availability and unchanged deployment and destination state.

The [M7 profile](../../../spec/qday.md) deliberately separates application recovery authority, transaction signing, upgrade authority and RPC trust. It adds no Rust runtime dependency, compiler target or production custody. SDK upgrades require reviewing the bindings and rerunning both preparation paths.
