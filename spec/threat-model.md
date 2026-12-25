# Interpreter and vault threat model

The input program is untrusted. The compiler library, interpreter, Rust standard library, toolchain and operating system form the current trusted computing base. Dependency substitution and a compromised compiler host remain outside current guarantees.

The implementation uses safe Rust and forbids unsafe code in its crates. It bounds source size, token count, parser and evaluation depth, functions, local declarations, loop counts and execution steps. Guest programs cannot request I/O, imports, native execution, signing, networking, time or randomness. The CLI itself performs the explicitly requested source-file read and console output.

Limits reduce denial-of-service exposure but do not constitute an operating-system sandbox or a proof of bounded host memory consumption. Run adversarial compilation as a separately limited host process where needed. Library APIs do not promise a wall-clock deadline or recover from process termination, allocation failure or defects in trusted components.

The [simulated vault](vault.md) additionally trusts the embedding to configure the initial policy and balances, identify principals, supply logical time, control grant issuance and revocation, and isolate cancellation callbacks. The guest cannot supply an issuer, slot or new capability. A malicious host can construct a different vault or misrepresent time. The host must bound retained event history over many runs. Atomic rollback applies to interpreter outcomes within a live process. There is no persistent log or crash recovery.

No cryptographic algorithms, authentication scenarios, secret handles, real financial operations or blockchain backends are implemented. The future policy checker will model authentication decisions symbolically and will not implement cryptanalytic attacks.

Current assurance consists of executable tests and specified behavior. Formal soundness, completeness, sandbox escape resistance, production hardening and independent review are outstanding.
