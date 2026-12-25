# Known limitations

- R0 supports a single module and only public `Int` and `Bool` types.
- Strings, collections, imports, user structs/enums, generics, borrowing and recursion are unsupported.
- Static acceptance does not prove arithmetic safety, loop-bound validity or successful execution.
- Loop counts are evaluated at runtime. The checker conservatively assumes loops may not execute.
- Diagnostics stop at the first error. Semantic IDs are compilation-local.
- The interpreter uses bounded recursive visitors. Runtime depth traps may reject a statically valid program.
- There is no persistent state, asset ownership, capability system, rollback journal or agent host.
- No cryptographic provider, survival checker, Security ABI, migration verifier or formal proof exists yet.
- No QIR, Wasm generator, Solana backend or Q-Day integration exists yet.
- No coverage-guided fuzz campaign, performance benchmark or independent security audit has been completed.
- Local validation initially runs on Windows MSVC. CI exercises Linux and Windows; outcomes are visible in GitHub Actions.

See the [specification](spec/semantics.md) for exact configured limits and [threat model](spec/threat-model.md) for the trusted computing base.
