# M5 · QIR and WebAssembly

QORVA compiles checked source into typed QIR and emits a WebAssembly binary. The reference interpreter continues to evaluate the checked syntax tree directly. The two paths share the type checker, host policy model and in-memory transaction implementation. They evaluate control flow, arithmetic, calls and resource operations separately.

## Reproduce a run

Build the CLI with `cargo build --release --locked --bin qorva`. The commands below assume that binary is on PATH. Use a new output directory for every build.

```sh
qorva build examples/hello.qorva --target wasm --out hello-build
qorva validate examples/hello.qorva hello-build
qorva run-wasm examples/hello.qorva hello-build
qorva differential examples/boolean.qorva
qorva differential conformance/overflow.qorva
qorva differential conformance/rollback.qorva --fixture
```

The scalar run returns 42. Overflow produces matching `R_OVERFLOW` traps. The rollback program returns a guest error after a simulated transfer. Both paths retain the starting balances and publish zero events.

```sh
qorva build examples/guarded.qorva --target wasm --out guarded-build --policy examples/treasury.json
qorva validate examples/guarded.qorva guarded-build --policy examples/treasury.json
qorva run-wasm examples/guarded.qorva guarded-build --policy examples/treasury.json --approve guardian,backup --trust-host
qorva differential examples/guarded.qorva --policy examples/treasury.json --approve owner --trust-host
```

The first execution commits 25 units. The second compares two denials with code `R_GUARD`. Votes come from the local host. Every invocation starts from a fresh fixture.

## Bundle and admission

| File | Content | Maximum |
| --- | --- | ---: |
| `program.qir.json` | Canonical compact QIR v1 JSON with byte spans | 4 MiB |
| `program.wasm` | Core WebAssembly module | 4 MiB |
| `manifest.json` | Schema v1 build identities and runtime profile | 64 KiB |

The CLI creates a directory exclusively and writes the manifest last. A partial bundle fails validation. The manifest records SHA-256 digests of source, QIR, Wasm, the embedded lockfile, profile and QIR operation inventory. Guarded builds also include policy and [interpreter review](policy.md) digests. The review binds the host executable. Keep the same binary and exact source, policy and bundle bytes to validate a guarded build. Rebuild after changing them.

`build` and `validate` return the manifest alongside the QIR operation inventory. Sites identify the entry, guarded helpers, withdrawals and deposits by function, source span and, for individual instructions, block and instruction index. Coordinates are local to the QIR digest. Unreachable suffixes after unconditional return can disappear during lowering. The M3 interpreter ABI retains its own operation IDs and null QIR field.

`validate` and `run-wasm` check source and policy again, rebuild locally, validate the supplied graph and binary and compare the entire bundle byte for byte. Execution uses the identical locally generated module. No serialized machine code or externally supplied Wasm is loaded into Wasmtime. Hashes alone grant no authority.

## QIR v1

The [lowerer](../crates/qorva/src/qir/lower.rs) maps each function to a signature, inferred effects, optional guard and a vector of blocks. Block zero is the root. Function-local register IDs start with immutable parameters. An instruction records its source byte range, result type, optional output register and operation. Bindings and writes are explicit. Resource reads move ownership.

- `If` and `Match` select one child. A match arm receives the integer payload. A child can yield a value or return from the enclosing function. A divergent instruction ends its block.
- `Repeat` evaluates its count once and executes a child block with a checked back edge. Short-circuit expressions become conditional edges.
- `Withdraw` consumes a capability, creates an asset and stages a debit. `Deposit` consumes the asset and stages the credit and event. Function guard references protect entry and state operations in guarded mode.
- `Step`, `Enter` and `Leave` preserve [reference step and depth accounting](semantics.md). Early return restores the caller's evaluation depth.

The [structural validator](../crates/qorva/src/qir/validate.rs) uses checked source identities, signatures and guard declarations as its contract. It independently traverses the graph without calling the lowerer. It checks reachable blocks, unique parents, termination, dominance, branch joins, operand and result types, mutable storage, linear and affine moves, loop ownership, call cycles and transitive effects. Guarded entry and state operations require guards. A second check compares canonical encoding and exact re-lowering to reject structurally valid substitutions, including changed constants and metering. Policy admission additionally requires the matching in-process review to pass.

Per function the profile allows 64 parameters, 1,024 register IDs, 1,024 blocks, 8,192 instructions and region depth 64. The [source limits](semantics.md) also apply. Some accepted source programs exceed the backend limits.

## Runtime profile `qorva-wasm-v1`

The [emitter](../crates/qorva/src/wasm/emit.rs) uses wasm-encoder 0.264.0. wasmparser 0.264.0 validates the module with mutable globals and multi-value results enabled. A section and import allowlist further restricts the module. Wasmtime 52.0.1 with Cranelift runs a fresh store and instance per execution. There are zero linear memory pages and no memory growth, floats, SIMD, threads, shared memory, tables, start section, WASI, clock, randomness, process, filesystem or network services.

| Mode | Entry | Host imports | Steps / repeat bound |
| --- | --- | --- | --- |
| Scalar | `main() -> Int` or `Bool`, unguarded and effect-free | None | 1,000,000 / 10,000 |
| `--fixture` | Unguarded `main(Cap) -> Result` | Three vault calls | 1,000,000 / 10,000 |
| `--policy <file>` | Reviewed `main(Cap) -> Result` | Three vault calls | 4,096 / 1,024 |

Integers are signed i64. Booleans use 0 and 1. Results use an i64 payload and i64 success flag. Vault modules import only `qorva.withdraw`, `qorva.deposit` and `qorva.guard`. The host owns the actual capability, in-flight asset and working state. Integer handles are local to one execution. The [fixture](vault.md) starts with balances 100 and 0 and allowance 60. The guarded profile uses policy-defined initial state.

The Wasm stack limit is 512 KiB. An acyclic graph of at most 64 functions bounds call depth. The active expression limit is 128. A separate Wasmtime budget supplies 150,000,000 fuel units. Vault calls, including guard checks, also consume a quota of 4,096 host calls. The Rust API can reduce budgets and inject cancellation before vault publication. A trap, backend interruption, cancellation or guest error discards working state. Engine fuel is runtime-specific. No cross-version or cross-platform cost equivalence is assumed.

## Observable comparison

`differential` compares both runs on the same inputs and fresh state. It checks status, typed scalar or committed return value, trap code or guest error with its integer payload, balances, remaining allowance, ordered committed events and outstanding obligations. The single-transfer fixture permits no outstanding obligations at the boundary. Diagnostics, source locations, timing and engine-specific fuel consumption are excluded.

A match exits 0, including matching denials and guest errors. Inspect the nested `wasm.status` before interpreting a match as a payment. A divergence reports `W_MISMATCH` with both outcomes. Engine failures and quota exhaustion fail the comparison. See [CLI diagnostics](diagnostics.md).

The [differential corpus](../crates/qorva/tests/wasm.rs) and [graph mutations](../crates/qorva/src/qir/tests.rs) provide bounded evidence. They cannot establish universal equivalence or detect every defect in shared host code. Managed migrations stay in the interpreter host. This profile provides no persistent storage, real signing, on-chain execution or production isolation.
