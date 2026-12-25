# ADR 0003 — One simulated transfer per transaction

Accepted for M2. Author — 0xFree

Add a restricted resource profile to the same parser, checker and interpreter. Keep the original pure entry point. Use a separate explicit simulation command and Rust API so a normal run cannot supply authority. Admit a single host capability at the transaction boundary. Limit each invocation to one withdrawal and its matching deposit. This gives a small conservation invariant and a bounded event set.

The trusted embedding owns one vault, two accounts for one asset, an aggregate spending allowance and a current policy. Bind each issued grant to that vault instance and a snapshot of the policy. Restrict a grant by operation, amount and expiry. Moving it into execution consumes the host handle even on failure. A retry requires fresh host approval. Revocation and policy changes invalidate outstanding handles. There is no delegation across principals.

Stage a fixed-size working copy of balances, remaining allowance and one optional event. Check conservation and authorization independently of static effects. Commit only after a successful guest result and a final host cancellation check. Use exclusive Rust access and an in-memory commit. No file, journal or crash recovery protocol exists. Discard all state on process exit. A durable deployment would require a separately tested storage layer.

Use built-in Asset, Cap and Result types. Track ownership in the checker, including partially evaluated calls. Preserve the stricter rule that every ordinary function exit accounts for linear values, even when returning a guest error. Keep arbitrary user-defined aggregates, borrowing, generic results, policy proofs and external settlement outside this gate.
