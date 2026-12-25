# Interpreter and vault threat model

The input program is untrusted. The compiler library, interpreter, Rust standard library, toolchain and operating system form the current trusted computing base. Dependency substitution and a compromised compiler host remain outside current guarantees.

The implementation uses safe Rust and forbids unsafe code in its crates. It bounds source size, token count, parser and evaluation depth, functions, local declarations, loop counts and execution steps. Guest programs cannot request I/O, imports, native execution, signing, networking, time or randomness. The CLI reads source, policies, evidence and bundles, writes requested build files and prints results.

Limits reduce denial-of-service exposure but do not constitute an operating-system sandbox or a proof of bounded host memory consumption. Run adversarial compilation as a separately limited host process where needed. Library APIs do not promise a wall-clock deadline or recover from process termination, allocation failure or defects in trusted components.

The [simulated vault](vault.md) additionally trusts the embedding to configure the initial policy and balances, identify principals, supply logical time, control grant issuance and revocation, and isolate cancellation callbacks. The guest cannot supply an issuer, slot or new capability. A malicious host can construct a different vault or misrepresent time. The host must bound retained event history over many runs. Atomic rollback applies to interpreter outcomes within a live process. There is no persistent log or crash recovery.

The [M3 verifier](policy.md) models approval decisions symbolically. A trusted host defines principal identities, credential domains, policy, executable path and current binary. SHA-256 binds local artifacts for reproducibility. A substituted host, fraudulent approval or misleading domain assumption falls outside this guarantee. Only strict verification establishes the reported conditional results. The ordinary M2 fixture accepts unannotated source. The interpreter profile has no secret handles, financial operations or signing.

The [M4 migration profile](migration.md) trusts the host to select and authenticate the original governors, report revocations and external obligations, advance time and retain one managed instance. The CLI accepts symbolic names only. A receipt conveys no execution rights. A restarted process cannot recover replay history. The bare M2 vault remains a separate host-controlled fixture.

The [M5 backend](qir-wasm.md) adds the QIR and Wasm validators, encoder, Wasmtime, Cranelift and host bindings to the trusted base. Source, policy selection and host votes require independent review. A valid bundle proves local reproducibility against those inputs. It conveys no approval or publisher identity. Compiler and validator work occurs outside guest fuel metering. Use separate OS limits for untrusted builds. Both engines share the same vault and policy implementation, so comparisons may miss common defects.

[M6](solana.md) trusts the operator to authenticate domain keys, beneficiary, asset mapping and loader configuration. It also trusts the SBF toolchain, validator, RPC, system and classic token programs. The harness runs top-level transactions against a disposable ledger. A signed approval authorizes the whole transaction message. Failed transactions may still charge fees. Distinct public keys cannot establish independent human control. No quantum resistance, production custody, authenticated remote RPC or public cluster finality is claimed.

Current assurance consists of executable tests and specified behavior. Formal soundness, completeness, sandbox escape resistance, production hardening and independent review are outstanding.
