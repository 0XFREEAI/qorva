# ADR 0009 — One durable ledger per agent vault

Accepted for M8.

## Context

A signer, a Solana validator and the QORVA host cannot commit one atomic transaction together. A process may die after a send succeeds. Immediately releasing the budget or signing a replacement could allow spending twice.

## Decision

Keep the [agent host](../../../spec/agent.md) in its own Rust crate. Give a proposal no keys or host capabilities. Use bundled SQLite with a local WAL, full synchronization and immediate write transactions to serialize competing reservations. Commit the state, accounting, identity claims and event together. Release a dispatch permit only after commit. A repeated request returns current state with no new permit.

Require separate Ed25519 attestations from the approver, signer, submitter and observer. Bind the signed wire by its digest and transaction signature. A retry requires fresh evidence of absence for that specific attempt and an unchanged vault nonce. Never auto-rebuild a transaction. Only a signed final receipt resolves a dispatched operation.

## Consequences

The ledger remains usable across worker exits. The transport must retain the exact signed bytes and enforce the one-use permit. A permanent loss of evidence can strand a reservation. The host trusts the clock, external services and integrity of local storage. Replication, backup rollback protection, distributed leasing and production key management require separate designs.
