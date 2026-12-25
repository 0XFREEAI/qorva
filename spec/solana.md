# M6 · Native Solana vault

**Localnet research only.** Use disposable assets. Version 1 mappings can strand balances after expiry. Version 2 adds a unanimous return of source authority. Neither version supports state closure, lost signer recovery or policy upgrades.

## Run the local validator gate

Use Linux or WSL with Python 3.12, Agave 4.4.2, cargo-build-sbf 4.5.0 and platform-tools v1.57. The [native Rust decision](../docs/architecture/decisions/0007-native-solana.md) describes the toolchain. Run from the repository root with a new output directory.

```sh
cargo build --release --locked --bin qorva
python3 -m pip install --target target/m6-python solders==0.29.0
PYTHONPATH="$PWD/target/m6-python" python3 tools/solana/localnet.py \
  --compiler target/release/qorva --out /tmp/qorva-localnet
```

When using a Windows-built CLI from WSL, pass `--compiler target/release/qorva.exe`. Keep the repository on a Windows-mounted drive in that case. The harness converts the paths for the executable. It creates ephemeral keys in memory, uses temporary build and ledger directories and stops its own validator after the test. RPC is fixed to loopback on port 18899. Port 18900, faucet port 18901 and dynamic ports 18910–18989 must be available. No wallet configuration or external RPC is needed. Initial builds may download packages and toolchain components.

[The harness](../tools/solana/localnet.py) builds a guarded Wasm bundle first, reuses its saved QIR for the Solana build, checks digests and executes the reference interpreter and Wasm comparison. It compiles **two** generated crates using the official SBF builder, starts a fresh validator with both executables at genesis and verifies the loader links and exact ProgramData ELF bytes. It submits signed legacy transactions and retrieves confirmed metadata, including expected failures. For each rejection it compares the raw state, both token accounts, owners and lamports before and after. Fees are paid separately.

The first successful payment is compared against both engines for value, amount, balances and remaining budget. Subsequent transactions test persistence. The rollback case performs a successful token CPI and then repeats the nonce in a second instruction in the same transaction. The whole transaction must fail without publishing the payment. The expiry case waits for the local slot clock to reach the recorded deadline.

Reports include local signatures, slots, fees, compute units, wire lengths, outcomes and return data. The ledger is disposable. Those signatures have no public Explorer records. Hosted CI checks the compiler, CLI, template formatting and driver syntax. Localnet is a separate execution gate.

## Inspect and rebuild

```sh
cargo run --locked --bin qorva -- build examples/guarded.qorva --target solana \
  --out vault-build --policy examples/treasury.json --deployment examples/solana-public.json
cd vault-build
cargo-build-sbf --tools-version v1.57 --arch v3 -- --locked
```

The [public mapping](../examples/solana-public.json) is a build example with disposable public identities. Its private keys are unavailable. Use the test harness for fresh signers. `--qir <file>` optionally provides the exact compact QIR from a separate build. Otherwise the compiler lowers source first. In either case it validates structure and canonical source binding before emission. The CLI requires a new directory and writes `src/lib.rs`, `Cargo.toml`, `Cargo.lock`, `program.qir.json` and `manifest.json`. Inspect the generated functions and runtime before compiling. The SBF builder may create a separate local deployment keypair. The harness uses only the bound program ID and ELF at genesis.

The deployment file is a strict JSON object, at most 16 KiB. The original mapping contains schema version 1, five distinct 32-byte public key arrays for program, mint, source, destination and beneficiary, a u8 decimals field and three ordered voter records with domain and public key. The compiler rejects zero and duplicate keys and mismatched domain order. The operator must authenticate the mapping and ensure key control. Runtime account validation and unanimous initialization enforce actual role possession for voters.

### Opt-in source return

Choose deployment schema version 2 and add `refund_authority`, a distinct nonzero 32-byte key array. This is independent of the policy version. The generated manifest commits the mapping and opcode set. A v1 mapping rejects the extra field and opcode 2. Upgrading the compiler does not alter an existing deployment.

For v2, keep the classic SPL source under the refund signer until initialization. This signer supplies account 8 alongside the three voters. The program verifies source ownership and expected balances and uses [SetAuthority](https://solana.com/docs/tokens/basics/set-authority) to assign the source to the PDA in the initialization transaction. The program reloads the account and checks the amount. A failed initialization rolls back the handoff. During ordinary execution, the payer role remains independent.

At or after the exclusive expiry slot, all three voters and the original refund signer can submit opcode 2 with the exact next nonce. Account 2 remains address-bound, but its token contents are irrelevant to return of account 1. This avoids imposing a beneficiary signature or a continued destination balance. The PDA reassigns only the source owner, reloads and checks the amount, zeros the budget and stores `u64::MAX` as a permanent terminal nonce. The program reserves that value and retains state rent. Retirement produces no payment receipt. It cannot redirect tokens or bypass an active grant. The returned owner controls all remaining source tokens, including unsolicited deposits.

This is a custody decision outside the guest payment policy. Review the signer set separately. Loss of any required signer can still strand assets. The public static example uses v1. The [local harness](../tools/solana/localnet.py) creates disposable examples of both versions and exercises rollback of both authority changes.

## Admission and lowering

The emitter accepts a checked `main(Cap) -> Result` with a passing review of the same program and three distinct principal identifiers. It evaluates all eight approval masks on fresh interpreter fixtures. Each must either deny access or commit one payment with at least two approvals. At least one payment must succeed. Bit `i` of a guard table indicates whether voter mask `i` is permitted. The target checks both the overall approval table and each generated guard on chain.

The [emitter](../crates/qorva/src/solana/emit.rs) maps typed registers to Rust locals, checked signed arithmetic to checked methods, and structured branches, matches, returns and literal repeats to native control flow. It stages one linear asset transition in a private plan. A successful guest result and matching debit and credit are prerequisites for CPI. The graph permits at most eight functions with eight parameters and 16 regions each, one call site per helper, one withdrawal and one deposit. Literal repeats from 0 to 16 permit only straight-line local work. The conservative expanded instruction count is capped at 512. This replaces interpreter metering for the admitted subset. Larger or unsupported graphs fail before writing source.

The manifest identity includes the source, policy, QIR, runtime, dependency digests, active guard tables, public mapping, schemas and target capability profile. The binding is SHA-256 over sorted compact JSON for that identity. The manifest separately hashes emitted Rust and the host-specific review. The validator harness checks the generated files and records the actual ELF hash. A digest provides identity evidence. Trust in the build host, compiler and installed program remains necessary.

## Wire and state

The 18-byte instruction encodes opcode u8, canonical bump u8, policy version u64 and nonce u64. Integers are little-endian. The top-level program checks its own ID and rejects CPI entry, missing or extra accounts, account aliases and unexpected flags.

| Index | Role | Required privileges |
| --- | --- | --- |
| 0 | State and token authority PDA from `[b"qorva-v1", mint]` | Writable |
| 1–2 | Bound source and destination token accounts | Writable |
| 3 | Bound classic mint | Read-only |
| 4 | Classic SPL Token program | Executable, read-only |
| 5–7 | Ordered policy voters | Read-only, signer flags supply the vote mask |
| 8 | Separate system funding account | Writable signer |
| 9 | System program | Executable, read-only |

- **Initialize (0)** requires all voters and nonce zero. The state must be an empty system account. The program funds rent, including the prefunded case, allocates and assigns the PDA and records the initial budget. Token balances must match the reviewed starting fixture. The authorization window lasts `expires_at - slot` slots from initialization.
- **Execute (1)** checks the live program owner, rent, state size, magic, bump, binding, version, exact next nonce and exclusive expiry. The program verifies the pinned token identities, mint precision, closed mint and freeze authorities, initialized token state, source PDA authority, destination beneficiary, and absence of delegates, native wrapping or close authorities. It signs a classic [TransferChecked](https://solana.com/docs/tokens/basics/transfer-tokens) CPI with the canonical PDA, reloads both accounts and checks conservation before publishing the new nonce and budget. The 32-byte return value encodes guest i64, amount u64, remaining u64 and nonce u64.
- **Retire (2)** is exclusive to the [opt-in mapping](#opt-in-source-return). It requires expiry, all votes, the pinned payer signature and the next nonce.
- **State** uses 72 bytes. Offsets 0–6 hold `QORVA01`, byte 7 holds the bump, 8–39 hold the binding and offsets 40, 48, 56 and 64 hold version, last nonce, remaining budget and exclusive expiry as u64.
- **Retries** require checking confirmed state first. Re-signing an already committed nonce fails. An unsuccessful transaction leaves that nonce available until expiry. Setup, funding, initialization and each payment are separate transactions. There is no cross-transaction rollback.

## Target capability profile

The local profile pins Agave 4.4.2 feature set 2681577653, builder 4.5.0, platform-tools v1.57, SBF Rust 1.95.0 and architecture v3. Genesis uses loader v3 with the zero address in the upgrade-authority field. The harness verifies that representation. The program has no upgrade interface. Classic SPL Token is the only supported token program.

The harness enforces the [legacy transaction ceiling](https://solana.com/docs/core/transactions) of 1,232 bytes, a narrower limit of 12 message keys and an explicit [compute budget](https://solana.com/docs/core/fees/compute-budget) of at most 200,000 units per test transaction. Each signed retry changes the compute limit to ensure a fresh transaction signature. These are harness constraints. The program enforces the instruction's ten roles. QIR cost is an admission bound, not a CU prediction. Re-measure each generated binary.

Voters use ordinary Solana transaction signatures. The operator controls identity binding and program installation. There is no post-quantum transaction admission, policy migration, Token-2022 support, Q-Day adapter, devnet evidence or production assurance in M6.
