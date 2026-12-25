# QORVA — Master Engineering Prompt

Author — 0xFree
Scope — Research preview, Solana-first blockchain backend, Q-Day integration
Source extension — `.qorva`

## 1. Role and execution contract

Act as the principal compiler and runtime engineer for QORVA. Build real, executable software through small, tested milestones. Use this document as the engineering contract. Resolve ambiguities through documented architecture decisions before implementing affected behavior.

Inspect the actual repository, applicable AGENTS.md files, available toolchains and existing work before editing. Preserve unrelated user files. Keep the repository buildable. Do not create empty crates or placeholder commands to imply progress.

Report implemented capabilities, commands run, test results, limitations and the next concrete step. Never report a planned feature as complete. A green internal test suite does not establish production security or backend equivalence.

At the start of an implementation session, select one vertical slice with an executable acceptance test. Complete and verify it before expanding scope. Follow existing user authorization for repository changes, pushes and development environments. Publishing packages, creating external repositories, modifying deployed programs and using funded accounts require authorization covering those actions. Default chain execution to localnet. Never initiate mainnet deployment under this prompt.

## 2. Product and research objective

QORVA is a statically typed language and execution ecosystem for applications whose authorization policies and approved state migrations must remain explicit as implementations and trust assumptions change.

Its research hypothesis is that resource semantics, scoped authority, explicit trust policies and artifact-bound verification reports can form a coherent programming model. Treat originality, soundness, usability and performance as claims requiring evidence.

The initial demonstration is QORVA Agent Vault, using simulated assets and a deterministic interpreter. The first blockchain backend targets a restricted Solana program subset. Q-Day Continuity supplies a concrete integration case for enrolled asset recovery and policy inspection.

Keep QORVA in a separate repository. Treat Q-Day as a versioned external dependency. Never rename or restructure Q-Day as an incidental part of building QORVA.

## 3. Non-negotiable principles

- Correctness and explicit semantics precede optimization.
- Privileged operations require explicit capabilities. Guest programs receive no ambient authority.
- Untrusted model output cannot grant authority, change budgets or become validated evidence by assertion.
- No silent algorithm substitution, policy weakening or target fallback.
- Use established cryptographic libraries and supported platform implementations. Do not implement new primitives, signature schemes or protocol combiners.
- Model authentication failures symbolically as explicit assumptions. Do not develop cryptanalytic attacks, research primitive weaknesses or estimate cryptographic hardness.
- Persistent private keys remain in an authorized external signer or provider. Guest code receives opaque, scoped handles.
- Unsupported or inconclusive verification never becomes success.
- Bind verification reports to exact inputs and executable artifacts.
- Optimize only with reproducible measurements and behavior-preservation tests.
- Production financial use remains outside the research preview and requires appropriate independent review.

## 4. Scope and release boundaries

Implement releases in the following order. Do not advertise later releases as supported by earlier ones.

### R0 — Executable language core

One source file containing one module, named functions, local immutable and mutable bindings, `Int`, `Bool`, conditionals, explicit return, function calls and bounded iteration. Provide parsing, static checking, deterministic interpretation and structured diagnostics.

Exclude imports, generics, strings, arrays, user structs, enums, resource types, borrowing, closures, inference beyond local bindings, external effects, agents and backends from R0. A diagnostic message may contain host strings without adding a guest string type.

### R1 — Assets and authority

Add nominal structs and enums, explicit `Result`, linear assets, affine capabilities, effects, transactional state and a simulated vault. Introduce only the generics needed by built-in types before considering user-defined generic functions.

### R2 — Policy and migration preview

Add artifact-bound authorization models, finite scenario checks, policy versioning, migration eligibility and conservative authority diffs.

### R3 — Execution targets

Add a small validated QIR, Wasm differential execution and the first restricted Solana backend. Solana is the first blockchain backend. Sui and native code generation are deferred until its acceptance gates pass.

### R4 — Agent and Q-Day integration preview

Add typed agent intents, budget reservations, external signing, durable operation receipts and a versioned Q-Day adapter. Read-only Q-Day inspection may begin earlier as a separate tooling experiment.

LSP, incremental compilation, portable state, renewable evidence and package admission follow the validated core. Do not make them dependencies of the first runnable program.

## 5. Implementation stack and repository

Use stable Rust, a Cargo workspace, a committed lockfile and an explicitly pinned toolchain. Verify actual compiler and dependency compatibility before selecting versions. Record supported operating systems and minimum Rust version.

Start with a CLI crate and a compiler library. Split crates when interfaces or independent testing justify it. Potential modules include spans, diagnostics, lexer, parser, AST, resolver, types, interpreter and runtime. Add QIR, policy, Wasm, Solana and integration crates when their phases begin.

Use a handwritten lexer, Pratt expression parser, typed source spans and explicit evaluation order. Arena-local indexes identify syntax nodes during one compilation only. Do not present them as persistent semantic IDs.

Maintain `README.md`, `STATUS.md`, `ROADMAP.md`, `KNOWN_LIMITATIONS.md`, `SECURITY.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `spec/`, `examples/`, `conformance/`, `docs/architecture/decisions/` and CI as implementation warrants. Credit original project work to 0xFree and preserve third-party attribution and licenses.

## 6. R0 semantics

Specify grammar, name resolution, evaluation, errors and resource limits before or alongside implementation.

- `Int` is a signed 64-bit integer. Overflow traps with a structured arithmetic diagnostic. Division by zero and the minimum integer divided by negative one trap.
- Operands and arguments evaluate left to right. Boolean operators short circuit.
- Bindings use lexical scope. Reject duplicate bindings in one scope and assignment to immutable bindings.
- Functions have explicit argument and return types. Check every return path.
- Iteration uses a bounded construct whose iteration count is evaluated once. Reject negative counts and counts above a configured limit.
- Reject direct and indirect recursive call cycles in the initial release. Support an explicit interpreter step limit and call depth limit.
- Integer formatting, diagnostics and result serialization are deterministic.
- Termination, a returned value, a language error and a runtime trap are distinct outcomes.

Document limits on source bytes, tokens, nesting, function count, locals, call depth and execution steps. Reject excess input with diagnostics instead of panics.

The first acceptance program is

```qorva
module hello

fn add(a: Int, b: Int) -> Int {
    return a + b
}

fn main() -> Int {
    return add(20, 22)
}
```

`qorva run examples/hello.qorva` must print `42` and exit successfully. Printing a constant from the CLI without executing the checked program does not satisfy this gate.

All additional syntax in this document is illustrative until admitted by a specification and parser tests.

## 7. Resource and capability semantics

Define separate categories for copyable values, owned values, linear assets, affine capabilities, untrusted data, validated data, opaque secret handles and evidence.

Linear assets cannot be copied or implicitly discarded on a successful path. Trusted asset constructors and destructors require explicit permissions and recorded conservation rules. Prevent asset forgery through ordinary constructors, decoding, pattern matching or imports.

Affine capabilities may be dropped but cannot be copied or forged. Possession is distinct from permission to delegate. Record principal, operation scope, asset scope, destination restrictions, limit, expiry, policy version and revocation domain where applicable.

Define moves across branches, loop iterations, calls, early returns and pattern matches. Require compatible resource states at control-flow joins. Initially reject borrowing and aliasing patterns that the checker cannot establish safely.

`Validated<T>` values are constructible only by identified validators whose success conditions are specified. Parsing untrusted bytes is not equivalent to validating a transaction or signature.

## 8. Atomic execution and failure behavior

The simulated asset runtime executes each top-level entry as one transaction against a working state. Define the observable result as outcome, committed state, committed events and declared external obligations.

- On success, commit all state changes and events together.
- A caught `Result` error follows ordinary checked control flow.
- An unhandled top-level error, trap, cancellation or resource exhaustion rolls back the entire transaction and its tentative events.
- A moved asset in a failed transaction remains in its pre-transaction owner state after rollback.
- Recovery from process failure uses committed records only. A partly written journal must never be replayed as a committed transaction.
- External network calls and signing are prohibited within the atomic simulated transaction. Represent them as durable obligations executed through the host protocol.

Specify conservation over committed state, accounting for authorized minting and burning. Test rollback after every mutation stage. Clearly distinguish durable host receipts from guest transaction events.

## 9. Effects and enforcement

Separate pure operations, state reads, state writes, asset movement, capability changes, signing requests, model inference, network access, clock reads and randomness.

Infer the effects of every function and compare them with its declarations. Check effects transitively through calls. An empty declaration does not suppress an actual effect.

Effect permission and business authorization are separate checks. Permission to request signing does not authorize an arbitrary destination or amount.

Contract profiles reject external nondeterministic effects. Agent hosts implement only explicitly granted, typed interfaces with bounded inputs, outputs, deadlines and charges. Unsupported host imports are rejected at admission.

## 10. Policy models and finite scenario evaluation

Define a small finite authorization model independently of any cryptographic primitive internals.

Each scenario explicitly sets authentication decisions to trusted, unavailable, adversary-controlled or unspecified. Adversary-controlled means the model may satisfy the affected authentication predicate without the intended principal's approval. Unavailable means legitimate use cannot satisfy it. These assumptions do not demonstrate an attack on the mechanism.

Model principals, credential domains, capabilities, protected assets, entrypoints, guarded transitions, delegation, revocation, upgrade rights, recovery rights and external assumptions. Support AND, OR and threshold conditions with defined empty-set behavior and duplicate-vote rejection.

Different key identifiers do not establish independent failure domains. Require declared domains and expose unknown relationships.

For each property specify the initial state set, allowed transitions, adversary actions, environmental assumptions, finite bounds and success condition. Integrity concerns unauthorized committed changes. Availability concerns existence or progress of an authorized path under explicit scheduling and environmental assumptions.

Check cycles through a defined fixed-point or bounded exploration semantics. State explosion, missing transitions, unknown guards and exhausted limits produce an inconclusive result. Report the explored state count and bound.

A counterexample contains a reproducible trace through the model. It is evidence about that model. Do not describe it as an exploit of cryptographic mathematics.

## 11. Connect declarations to executed behavior

Extract authorization-relevant operations from the resolved, typed program and QIR. Inventory every public entrypoint, state mutation, asset movement, capability constructor, policy update and external privileged call.

Require each protected operation to reference a defined guard and policy. Reject unresolved guards and operations missing from the model in strict mode. Imported code requires a supported adapter or evidence with a declared coverage boundary.

Initially support a restricted guard language whose semantics are shared by the checker and generated enforcement. Arbitrary application predicates require a supported verification method or receive `UNSUPPORTED`.

Introduce deliberately faulty programs with omitted guards to test coverage. Model graph consistency alone cannot satisfy executable coverage.

## 12. Verification results and Security ABI

Every property receives one of four statuses

- `CHECKED` means the stated obligation succeeded under the reported method, bounds and assumptions.
- `VIOLATED` includes a failing condition or reproducible trace.
- `UNKNOWN` indicates insufficient information, timeout or an inconclusive method.
- `UNSUPPORTED` identifies a construct or target without a supported checking method.

Strict admission rejects any required obligation whose status is not `CHECKED`. External assumptions are visible predicates requiring explicit admission policy. An assumption is never silently converted to a verified guarantee.

Define a canonical, versioned Security ABI and companion verification report. Include

- Source and dependency identities, compiler identity and settings.
- Exact executable digest and target profile digest.
- QIR identity and schema version.
- Operation IDs, input schemas, effects and authority requirements.
- Asset lifecycle and conservation rules.
- Policy versions, revocation rules and external assumptions.
- Per-property results, methods, coverage, bounds and evidence references.
- Verification limitations and invalidation rules.

The ABI is descriptive metadata until a supported verifier establishes its binding and evidence. Do not trust a package's self-description. Avoid a single artifact-wide status that hides individual unsupported properties.

`qorva inspect --security-abi <artifact>` must expose this scope clearly. Include negative tests for mismatched executables, altered reports, stale dependencies and unsupported schemas.

## 13. Trust policies and cryptographic providers

Policy compatibility is a relation over explicit requirements. Never use one scalar security score.

Define permitted mechanisms, parameter sets, context binding, principal mapping, key domains, approval thresholds, expiry, revocation, encoding versions and target support. Alternative implementations must satisfy all applicable requirements before admission.

Use versioned provider interfaces and established implementations for signatures, authenticated encryption, hashing and key establishment when actually needed. Separate parameter selection from implementation validation. Only deterministic symbolic fixtures may use mock authentication. Reject mock providers in configurations intended for real signing or verification.

A `SecretHandle` is opaque, non-serializable by default and bound to a principal, host and operation scope. It cannot expose the underlying key or become portable merely by encoding its identifier.

## 14. Migration and code evolution

Represent migration eligibility, approval and execution as distinct states. Bind approvals to the exact source policy version, destination policy version, affected state identity, artifact identities, operation nonce and expiry.

Check ownership, balances, permissions, pending obligations, old authority revocation and version consistency. A compromised or revoked credential cannot become an independently trusted migration approver by self-attestation.

For multi-step migrations specify checkpoints, interruption recovery and irreversible boundaries. Do not promise atomicity across independent systems.

Semantic diffs report changed definitions, effects, authorities, guards, dependencies, state layouts, budget rules and invalidated evidence. Compilation alone cannot approve additional authority. Inconclusive behavioral comparisons remain `UNKNOWN`.

Stable semantic IDs are separate from syntax indexes. Assign persistent definition IDs in a revision manifest. Require explicit identity-preserving move or rename operations. New definitions get fresh IDs. Expression IDs are revision-scoped initially. Reject ambiguous mappings.

Machine patches bind the exact base revision digest and expected node identity. Parse, resolve, type-check and rerun affected security obligations before admission. Stale patches fail without mutation.

## 15. QIR, interpreter and Wasm

Keep QIR small with typed values, blocks, control-flow edges, source mappings, resource operations, explicit effects, guard references and state operations. Provide an independent structural validator. Reject malformed dominance, type, ownership, control-flow and policy references.

Use a single documented observable semantics for the interpreter and backends. Differential tests compare returned values, errors, traps, committed state and events on the supported subset. Testing provides evidence and does not establish universal equivalence.

The initial Wasm profile excludes floating point, threads, shared memory, unrestricted imports and dynamic memory growth. Use fixed bounded memory and deterministic fuel interruption. Pin the runtime configuration and version in the target profile. Host calls consume explicit quotas as well as guest fuel.

External cancellation may abort execution, but an aborted transaction cannot commit. Do not claim identical fuel accounting across runtime versions or platforms without measurement and a compatible cost model.

Do not enable WASI or ambient filesystem, environment, process, network, clock or random imports. Validate generated modules with wasmparser and execute through a compatible pinned Wasmtime configuration.

## 16. Solana-first blockchain backend

Solana is the first blockchain execution target. Implement a documented restricted backend from checked QIR to readable, inspectable Rust program source plus instruction schemas, account schemas and tests. Choose native Solana Rust or Anchor through an architecture decision based on actual toolchain support. Compile through the supported Solana SBF toolchain.

An SDK adapter that calls Q-Day is an integration milestone. It does not establish implementation of the QORVA code-generation backend.

The first subset includes checked integers, bounded control flow, explicit owned accounts, SPL token movement through validated interfaces, guarded vault transitions, policy versions and replay state. Reject unsupported language constructs before code generation.

Generated enforcement must validate signer requirements, program ownership, account roles, writable privileges, PDA derivation and bumps, expected program identities, token program identities, mint and authority relationships, account aliasing and state versions. Validate CPI targets and supplied accounts explicitly. Document initialization and closure behavior.

Enforce protected balances, budgets, policy changes and replay state on chain whenever the generated program owns those protections. Host policy checks provide additional evidence and cannot replace those guards.

Define a `TargetCapabilityProfile` that records toolchain identity, runtime assumptions, supported types, operations and cryptographic adapters, serialization limits, transaction format, account limits, compute ceilings and deployment assumptions. Verify actual active limits and APIs when implementing. Reject programs that cannot fit or enforce their requirements.

Application-level post-quantum authentication does not establish post-quantum security for transaction admission, validator consensus, program upgrades, RPC responses or every dependency. Expose those assumptions separately.

Initially target classic SPL Token. Token-2022 extensions and DeFi adapters each require explicitly tested support. Split large proofs into supported operations only when the receiving program defines secure staging, binding, expiry and cleanup semantics.

A multi-transaction workflow has atomicity per transaction. Define intermediate states, retries, replay rejection and cleanup across the workflow. Never present the entire workflow as an atomic transaction.

Gate progression through generated-source inspection, official compilation, local validator tests, negative authorization tests, resource measurements and an explicitly authorized devnet run.

## 17. Q-Day Continuity integration

Use the existing project at `https://github.com/0XFREEAI/q-day-continuity` as a versioned dependency and integration case.

At preparation of this prompt, the local SDK identifies itself as `@qdayguy/q-day-continuity@0.3.0-rc.6`, with `/client`, `/devnet` and `/web3` exports. The documented devnet program is `8TBPZA3Fn7vyUtJHVKmPDBf4fh1vY8cXQwzNyeB4tGmn`. Confirm the selected commit, package integrity, schemas, deployment identity and cluster before implementation. These values are a baseline for inspection, not permission to trust future versions automatically.

Begin with a Node or TypeScript host adapter around the existing SDK. Keep the Rust compiler independent of its runtime dependencies. Exchange bounded, strictly decoded, versioned records. Never pass executable JavaScript or signer secrets through the guest ABI.

### Integration A — Read-only evidence

Inspect Q-Day instructions and account layouts. Map registration, lock, recovery, cache preparation, cache release and supported policy operations into typed operations. Model application recovery authority separately from fee payer, transaction signer, upgrade authority and chain assumptions.

Import a recorded transaction pair and independently verify its signed messages and supported receipt invariants using the established verifier. Keep signature validation distinct from the trust placed in RPC execution metadata and finality. For offline inputs, report the provenance and freshness limitations.

Produce an artifact-bound report with original owner, destination, vault identity, token account, asset amount, slots, signer roles and verification scope. A shared certificate demonstrates a transaction pair and does not identify its publisher or establish a general security guarantee.

### Integration B — Plan construction and policy checks

Adapt the supported SDK planning functions, including `createEnrollmentPlan`, `createLockPlan` and `createRecoveryPlan`, after confirming their actual signatures. Treat `sendPlan` as an external execution boundary.

Before requesting signatures, validate every instruction, program, account role, required signer, destination, deposit, token identity, compute-budget policy and policy version against the admitted operation. Reconcile signer-returned bytes with the authorized transaction message. Any rewrite requires renewed validation and applicable authorization.

Keep QORVA intent IDs separate from expiring Solana blockhashes and wire signatures. A rebuilt transaction must preserve the approved semantic intent and independently satisfy replay controls.

### Integration C — Prepared key reuse

Exercise a sponsored lock with a distinct recovery relay. Model owner and sponsor roles independently. Verify any retained prepared cache against the exact program, account format, key binding and relay required by the selected SDK and deployed program.

Test both a fresh preparation path and a valid retained-cache recovery path. Cache reuse skips supported preparation work and must preserve full claim verification. Reject wrong-key, wrong-relay, wrong-owner, malformed, missing and obsolete caches. Revalidate eligibility after policy or key changes. Never treat a client-side cached success flag as authorization.

Track cache rent ownership, explicit release permissions, abandoned workflows and claim cleanup. Releasing preparation rent cannot confer asset recovery rights. A new recipient may require a fresh preparation path.

### Integration D — Verification gates

Use local fixtures and localnet first. Test real Phantom and Solflare only in an authorized browser environment using disposable devnet accounts. Label synthetic Wallet Standard tests separately from actual extension signing. Never export wallet keys to automate compatibility tests.

Verify completed recovery through finalized transaction records, original-owner absence from recovery signers, destination authority, asset continuity and the rent/fee reconciliation. Inspect account closure and policy state as applicable.

The existing observed wallet runs reported eight recovery transactions and 410,000 lamports versus seven and 265,000 lamports with retained preparation. The observed reduction is approximately 35.37%. Treat these as historical recovery-only measurements including priority fees, excluding setup, lock and refundable rent. They are not a performance guarantee or an established matched benchmark. New claims require controlled, reproducible comparison.

Do not modify Q-Day's cryptographic arithmetic or deployed program as a side effect of integrating QORVA. A necessary integration change requires its own scope, compatibility analysis and tests.

## 18. Agent host and durable settlement

Add agents only after the language, capabilities and atomic state model work. Models propose typed intents and receive no direct signing, budget, policy or deployment authority.

An intent binds principal, operation, asset identity, destination, amount, chain identity, policy version, artifact identity, nonce, expiry and transaction constraints. Strictly decode amounts and units. Reject unknown fields where schema ambiguity could affect authorization.

Use a durable operation state machine with at least proposed, validated, reserved, approved, submitted, finalized, failed and reconciliation-required states. Keep a stable operation ID across retries. Reserve budget atomically before signing. Maintain separate reserved and settled amounts. Reject concurrent requests exceeding the aggregate limit.

Before rebroadcast or rebuilding, reconcile known signatures and on-chain replay state. A timeout does not demonstrate failure. Unknown settlement retains its reservation until a defined reconciliation rule resolves it. Refund budget exactly once only after supported evidence permits it.

Specify clock authority, accounting period, period rollover, expiry, rounding, fee allowance and refunds. Test crashes between each durable step, duplicate requests, concurrent requests and delayed receipts. External signing and submission are independently authorized operations.

## 19. Later continuity features

Portable `.qstate` records contain schema, program identity, policy version, explicit application state, checkpoint and pending obligations. Include integrity and provenance references, never persistent raw keys. Import requires admission under the destination policy. Serialization does not transfer blockchain assets or establish signer authority.

Evidence lifecycle includes creation, verification, expiry, revocation and renewal eligibility. External time and attestation sources are explicit assumptions. Renewal cannot recover authenticity already lost under the admitted model.

Introduce incremental compilation only after a correct complete pipeline and profiling. Cache keys include all semantic inputs, target profile, compiler identity, policies and assumptions. Any missing security-relevant dependency invalidates cached evidence. Introduce Salsa only when justified.

## 20. CLI and diagnostics

Implement commands only as their features become executable. Begin with `qorva check <file>`, `qorva run <file>` and version/help output. Later add `test`, `build`, `fmt`, `explain`, inspection commands, scenario checks, migration eligibility, semantic diff and benchmarks.

Use documented exit codes. Invalid syntax, static errors, verification rejection, runtime failure and unavailable external services must be distinguishable in structured output. Unsupported commands return an explicit error.

Emit versioned JSON diagnostics with stable diagnostic codes, severity, spans, related locations and actionable messages. Do not claim exact implementation details or guarantees that the diagnostic cannot establish.

## 21. Test strategy and measurements

Build positive and negative tests for implemented semantics, parser recovery, resource joins, forbidden copies, forged capabilities, unauthorized transfer, rollback, effect propagation, missing guard coverage, strict admission, malformed artifacts and stale patches.

Add property tests for arithmetic, resource conservation and encoding invariants. Add fuzz targets for bounded decoding and parsing. Differential tests compare execution observables across the interpreter and supported backends. Run official Solana compilation and local validator tests for generated programs.

Q-Day integration tests must cover plan validation, signer changes, stale transaction state, cache binding, rent release and interrupted multi-transaction execution. Never use real secrets or mainnet funds in automated tests.

Keep CI proportional to implemented functionality. Start with formatting, checking, tests and clippy. Add advisories, dependency policy, fuzzing, backend conformance and reproducibility gates as they become meaningful. Do not suppress failures to obtain green CI.

For performance claims record hardware, OS, toolchains, source workload, verification scope, cache state, optimization, sample count and distributions. Publish raw measurements and scripts. Compare equivalent work. Separate compute units, base fees, priority fees, retained rent, setup cost and recovery cost.

## 22. Milestones and acceptance gates

| Milestone | Required result |
| --- | --- |
| M0 — Foundation | A specified R0 grammar, limits, threat model, architecture decisions and compiling workspace. |
| M1 — Runnable R0 | `hello.qorva` executes to 42 through parsing and static checking. Invalid programs and arithmetic traps fail correctly. |
| M2 — Transactional resources | A simulated vault conserves assets, enforces capability scope and rolls back fully after injected failures. |
| M3 — Bound policy evidence | Protected operations are extracted from executable IR. Missing guards fail coverage. Finite models report per-property results and reproducible traces. |
| M4 — Migration | Exact-version authorized transitions preserve specified committed state. Replays, unapproved expansion and stale approvals fail. |
| M5 — QIR and Wasm | Validated artifacts execute equivalently for the supported corpus under the documented runtime profile. |
| M6 — First Solana backend | Generated guarded program compiles through the official toolchain and passes local validator success and rejection tests. |
| M7 — Q-Day adapter | Pinned SDK integration validates records and plans, exercises fresh and retained-cache recovery, and reconciles completed transactions. Authorized devnet and real-wallet tests are separately reported. |
| M8 — Agent settlement | Concurrent bounded spending, durable reservations, retries and uncertain settlement behave correctly under crash tests. |
| M9 — Research preview | Reproducible artifacts, scope documentation, conformance tests, benchmark evidence and independent review preparation. |

Q-Day read-only inspection can proceed before M7, but it cannot mark the Solana backend or full integration complete. Sui, native compilation, general cross-chain settlement and universal equivalence proofs remain deferred.

## 23. Begin implementation

When the user invokes this document to build QORVA, inspect the repository and environment, identify existing milestone status and propose a short concrete work plan. Implement M0 and the smallest M1 slice within the authorized workspace. Run the real example and relevant checks. Preserve a tested checkpoint when blocked.

This document is a specification, not evidence that any QORVA feature already exists. An implementation session must finish with a truthful record of changed files, commands and outcomes, supported behavior, unresolved limitations and the next executable acceptance gate.
