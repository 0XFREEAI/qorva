# ADR 0005 — Migrate the live interpreted vault in place

Accepted for M4. Author — 0xFree

A managed vault owns the M2 instance and an immutable M3 review. Never recreate balances from a target policy. Only the host can create a managed vault. It fixes a migration electorate at inception, requiring unanimous votes from at least two distinct domains and principals trusted across all admitted source scenarios. No target declaration may change that electorate.

Separate static comparison, live eligibility, proposal, approval and atomic publication. Permit the next version only. Require reviewed policies with the same interpreter program, identities, genesis, scenario assumptions and budget. Check every vote subset at every guarded function, including dead code. Admit equivalent or narrower authority only. Return UNKNOWN for incomparable programs. Arbitrary code edits, renames, schema conversion and rights expansion require future profiles.

Bind the plan to the exact reviewed artifacts and live state, with a per-instance capability in addition to its digest. Advancing the host clock cannot extend the exclusive deadline. Successful publication consumes the nonce and revokes outstanding grants. Pending obligations, state drift and revoked approvers block publication. Failed validation or cancellation leaves the live vault untouched.

Scope is the in-memory interpreter. There are no serialized approval credentials, persistent replay guarantees, external signing or cross-system transactions. The CLI demonstrates a transition in one invocation. The Rust embedding keeps a single managed vault alive across calls.
