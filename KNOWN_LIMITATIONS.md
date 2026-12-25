# Known limitations

- One module supports scalar programs and a restricted vault profile with built-in `Asset`, `Cap` and integer `Result`.
- Strings, collections, imports, user structs/enums, generics, borrowing and recursion are unsupported.
- Static acceptance does not prove arithmetic safety, loop-bound validity or successful execution.
- Loop counts are evaluated at runtime. The checker conservatively assumes loops may not execute.
- Diagnostics stop at the first error. Semantic IDs are compilation-local.
- The interpreter uses bounded recursive visitors. Runtime depth traps may reject a statically valid program.
- The in-memory vault supports one asset, two accounts and at most one transfer per invocation. Its host supplies trusted authority and time. The guest itself has no persistent state. M8 keeps durable obligations in a separate host.
- M3 checks one configured vault snapshot and the declared domain scenarios. Domain identities and approval authenticity are trusted inputs. Policy evidence is local to the exact compiled interpreter and inputs. No cross-build replay guarantee is provided.
- The v1 Security ABI covers interpreted programs only. No signature provider or formal proof exists yet.
- M4 migrates compatible policy versions within one live managed vault. It rejects new rights, budget changes, changed executable behavior and layout changes. Governance approvals and obligations are simulated by a trusted host. Replay protection is scoped to that instance. Each CLI invocation starts fresh.
- [M5](spec/qir-wasm.md) admits a bounded QIR subset and locally reproducible Wasm only. Guarded bundles depend on the exact host executable. The interpreter and Wasm backend share the policy and transaction host. Passing comparisons cover the tested inputs and can miss shared defects. Engine fuel is version-specific.
- [M6](spec/solana.md) emits only a restricted native Solana vault for localnet. The profile fixes three signer domains, one mint and one transfer pair. Policy changes, closure, recovery, Token-2022 and external DeFi programs are unsupported. Expiry can strand assets. Use only disposable local tokens.
- [M7](spec/qday.md) supports sponsored, delayed v4 Q-Day recovery on one classic SPL account. Guardian operations are inspection-only. Token-2022, browser signing, hardware custody, durable restart, production governance and mainnet remain outside this profile. RPC execution metadata and finality require trust. Devnet history can expire.
- [M8](spec/agent.md) expects one trusted local SQLite ledger per vault, a reliable clock and authenticated external services. A missing receipt can hold funds indefinitely. No autonomous private key custody, distributed consensus, live AI service, mainnet sender or rollback-resistant backup is provided.
- [M9](docs/preview.md) reproduces the full archive on one Linux x86_64 toolchain profile. Native executable and host-bound report hashes can vary across systems. The [benchmark](docs/benchmarks.md) covers fresh processes on one machine. It establishes no throughput or production service level.
- No coverage-guided fuzz campaign or independent security audit has been completed. The generated Solana dependency lock contains an [unmaintained bincode release](docs/security-review.md#explicit-trust-and-attention-areas).
- Local validation initially runs on Windows MSVC. CI exercises Linux and Windows; outcomes are visible in GitHub Actions.

See the [specification](spec/semantics.md) for exact configured limits and [threat model](spec/threat-model.md) for the trusted computing base.
