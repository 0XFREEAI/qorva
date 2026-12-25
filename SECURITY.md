# Security

QORVA is a research language preview. Use disposable inputs and isolated development environments. No financial deployment, cryptographic assurance, production sandboxing or formal soundness is claimed.

Report suspected vulnerabilities privately through this repository's GitHub security advisory channel. If private reporting is unavailable, open a public issue asking for a private contact without including exploit details or secrets. Never post keys or recovery material.

The currently supported security boundary is described in [the interpreter and vault threat model](spec/threat-model.md). A successful language type check is not a complete security verification.

Guarded simulation accepts symbolic votes supplied by the local host. Treat a replay as an evidence comparison under the same trusted executable and inputs. Always review the [policy assumptions and bounds](spec/policy.md). Untrusted reports cannot authorize a transaction.

The managed migration API uses process-local authority and symbolic approvals. Its replay checks apply to one live vault. The host controls genesis, governor identity, revocation, external obligations and logical time. Review the [migration boundary](spec/migration.md) before interpreting receipts.

The [Wasm profile](spec/qir-wasm.md) trusts the pinned parser, compiler, engine and local host. Validate a bundle against trusted source and policy using the same executable. A matching comparison can include a rejected operation. Inspect the nested outcomes before relying on any result.


Run [Solana payment tests](spec/solana.md) on a disposable local validator. The [developer platform](platform/README.md) can separately publish an uninitialized test program to devnet. Use a dedicated devnet account in Phantom or Solflare. The connected account remains the upgrade and refund authority. Check the site origin and each wallet request. Never paste private keys. This preview trusts the served application, browser, wallet extension and public devnet RPC. Review public identities, policy, source and deployed program bytes together. Never use real assets. A v2 vault can return source authority only after expiry with all three voters and the pinned refund signer. V1 has no exit. The program assumes a trusted deployment and ordinary Solana signer checks.

The [Q-Day adapter](spec/qday.md) keeps signing in the host. Only use disposable test assets. A report authenticates no publisher and grants no spending rights. Verify the trusted program, deployment and intent before signing. The test driver discards its temporary keypairs, including the recovery key. Never supply a mainnet payer or a wallet export.

[Agent operators](spec/agent.md) must isolate the model from the host process, raw database, filesystem and privileged commands. Only forward bounded intent proposals. Keep the SQLite database, WAL and shared memory files together on local storage. Never open two independently restored copies for payments. Unknown outcomes require reconciliation. A timeout cannot authorize a refund.

The [independent review brief](docs/security-review.md) defines the scope, assumptions, dependency controls, evidence requirements and retest procedure. The [advisory gate](tools/preview/dependencies.py) checks both Rust lockfiles and the npm lock. Current results depend on the advisory databases available at run time. The gate accepts no advisory exceptions. Consult the [production blockers](docs/mainnet-readiness.md) before planning a release.
