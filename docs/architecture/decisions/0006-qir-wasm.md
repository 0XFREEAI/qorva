# ADR 0006 — Typed regions and a bounded Wasm backend

Accepted for M5. Author — 0xFree

Lower checked programs to a typed register representation. Structured branches, matches and repeats reference child block IDs. A child can yield a value or return from the function. Registers are function-local, mutable storage is explicit and no arbitrary jumps are needed. A separate verifier reconstructs scope, definite initialization, ownership, call edges and effects before code generation. Canonical re-lowering additionally binds the artifact to the exact checked source. Source checking alone cannot validate modified QIR.

Generate WebAssembly directly with wasm-encoder. Pin wasmparser and Wasmtime with a restricted feature set. Use zero linear memory, checked integer operations, typed function calls, bounded loops, fuel and a closed host interface for guarded simulated transfers. Never admit foreign executable bytes through the build or comparison commands. Bind a separate target manifest to the source, QIR, Wasm, host profile and any policy review.

Compare semantic observables with the reference interpreter on fresh fixtures. Keep the accounting of backend instructions distinct from language steps. M5 does not provide a Solana target or production sandbox.
