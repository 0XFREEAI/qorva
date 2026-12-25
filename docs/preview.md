# QORVA research preview · M9

QORVA is a research implementation of a language for authority-checked transfers. The standard test fixture moves 25 units from an account holding 100 to an empty destination under a 60-unit budget. The policy admits two voter domains acting together. The expected result is 75 at source, 25 at destination and 35 available. Compare the same observable result across the reference interpreter, Wasm, generated program and the first agent-managed local payment.

This is an engineering checkpoint. No package publication, production custody, audit opinion or public deployment is part of this release.

## First run

Use Rustup with the [pinned toolchain](../rust-toolchain.toml), a C/C++ build environment, Python 3.11 or newer and Node 26.1.0 with npm for Q-Day. On Windows use the MSVC C++ build tools. Run commands from the repository root. For Windows native CLI commands append `.exe` where the shell requires it. Use a new destination for each build.

```sh
cargo build --locked --release --bin qorva --bin qorva-agent
target/release/qorva run examples/hello.qorva --json
target/release/qorva simulate examples/guarded.qorva --policy examples/treasury.json --approve guardian,backup --trust-host --json
target/release/qorva differential examples/guarded.qorva --policy examples/treasury.json --approve guardian,backup --trust-host --json
node tools/agent/demo.mjs
```

Expect 42, a committed payment, a matching differential result and a simulated agent settlement. A matched differential result may also contain a denial or trap. Always inspect the nested outcomes. The local `--trust-host` flag explicitly accepts symbolic host votes. It confers no access to a wallet.

## Documentation map

| Task | Entry point | What to verify |
| --- | --- | --- |
| Learn the language | [Grammar](../spec/grammar.md), [semantics](../spec/semantics.md), [examples](../examples) | Integer limits, branch types, bounded calls and loops |
| Handle program errors | [Diagnostic codes](../spec/diagnostics.md), [negative fixtures](../conformance) | Exit status, error code, span, rollback |
| Model a payment | [Vault](../spec/vault.md), [policy](../spec/policy.md) | Asset conservation, issuer, quorum, scenario assumptions |
| Approve a state change | [Migration](../spec/migration.md) | Exact versions, nonce, expiry, authority comparison, preserved balances |
| Inspect compiled output | [QIR and Wasm](../spec/qir-wasm.md) | Validated module, source and host bindings, reference comparison |
| Generate an SBF program | [Solana](../spec/solana.md) | Public mapping, compiled bytes, account constraints and replay checks |
| Replay recovery | [Q-Day](../spec/qday.md) | Signed messages, application authorization, fee and rent reconciliation |
| Run a trusted scheduler | [Agent host](../spec/agent.md) | Durable reservations, role attestations, receipt and pending queue |
| Review limitations | [Threat model](../spec/threat-model.md), [limitations](../KNOWN_LIMITATIONS.md), [decisions](architecture/decisions) | Shared dependencies, trusted operators and scope boundaries |
| Commission review | [Review brief](security-review.md), [private reporting](../SECURITY.md) | Revision, agreed scope, findings and retests |

## Run the regression gates

```sh
cargo fmt --all -- --check
rustfmt --edition 2021 --check crates/qorva/src/solana/vault.rs.in
cargo check --workspace --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --release --workspace --locked
python tools/check_cli.py
python tools/check_cli.py --binary target/release/qorva
python tools/preview/conformance.py
python tools/preview/mutate.py
python tools/preview/test_preview.py
python tools/preview/verify.py
npm ci --prefix adapters/qday --ignore-scripts --no-audit --no-fund
npm test --prefix adapters/qday
node adapters/qday/verify.mjs adapters/qday/fixtures/fresh.json
node adapters/qday/verify.mjs adapters/qday/fixtures/retained.json
```

The [conformance gate](../tools/preview/conformance.py) generates two bundles in distinct directories and compares nine files, then checks the six portable hashes against the recorded Linux build. It requires three distinct tamper rejections. A seeded Python arithmetic oracle independently calculates 32 answers and compares both execution engines. Another 32 sources contain invalid lexer input. The [mutation gate](../tools/preview/mutate.py) exercises truncation, invalid bytes and trailing documents at the policy, QIR and proposal boundaries. Each of the 96 inputs must fail with the specified diagnostic. Both generators accept `--seed` and `--cases`. Preserve the failing seed, index and code revision.

The [preview unit tests](../tools/preview/test_preview.py) reject changed package sources, checksums, partial inventories, archive additions, altered outputs, stale build identities and inconsistent benchmark samples. The [CI workflow](../.github/workflows/ci.yml) runs native tests on Windows and Linux and a separate Node job for offline Q-Day replay. It never needs a funded account.

## Rebuild the release artifacts

Use Linux x86_64. The reference environment is Ubuntu 24.04 under WSL2. The complete tool versions and output SHA-256 values are in [m9-rebuild.json](evidence/m9-rebuild.json). Fetch dependencies first. Cargo compilation then runs with network access disabled. Use the Agave and platform tools documented in the [Solana profile](../spec/solana.md) for the full gate.

```sh
cargo fetch --locked --target x86_64-unknown-linux-gnu
python3 tools/preview/rebuild.py --out target/host-comparison
```

For a first SBF build, warm the separate SBF dependency cache from the pinned public mapping. Keep any disposable builder keypairs outside the review artifacts.

```sh
target/release/qorva build examples/guarded.qorva --target solana --out target/sbf-prime --policy examples/treasury.json --deployment examples/solana-public.json
(cd target/sbf-prime && cargo-build-sbf --tools-version v1.57 --arch v3 -- --locked)
python3 tools/preview/rebuild.py --sbf --out target/full-comparison
```

[The builder](../tools/preview/rebuild.py) snapshots the three crate source directories, manifests, root lockfile, Rust toolchain pin and three fixture inputs. It converts CRLF to LF before hashing text. The input ID hashes sorted compact JSON mapping relative filenames to content digests. Changes to tests outside the crate sources or to prose do not establish a new binary identity. Record the Git commit separately for the full review scope.

Each run builds two sets in distinct scratch paths with independent Cargo targets, incremental compilation disabled, frozen resolution and fixed time and locale settings. Rust path remapping prevents generated Cranelift locations from embedding the scratch directory. Generated policy reports still bind the actual host executable. The builder verifies a successful payment and QIR equality before ZIP assembly. Entries use fixed timestamps, modes and ordering, without compression. Temporary files, databases, signer material and builder keypairs are excluded by an exact allowlist.

| Output | Contents |
| --- | --- |
| Common | Two Linux executables, policy review, three Wasm bundle files, five Solana source bundle files |
| Full only | Official SBF build of `solana/qorva_vault.so` |
| Alongside the ZIP | `rebuild.json` with tool versions, input digest, file digests and ZIP digest |

CI repeats the common profile. The full gate includes the ELF. A different toolchain, linker, dependency build environment or architecture may produce a new native executable and new host-bound reports. A passing local rebuild means the two builds matched in that environment. To compare a supplied full ZIP with the specific recorded build, use the exact digest verification below before extracting or running anything.

```sh
python3 tools/preview/verify.py --archive /path/to/preview.zip
```

Verify the repository revision independently. The command checks the archive digest, member names and contents without executing them. A matching hash alone cannot establish provenance. If a comparison fails, retain the logs and inspect the first differing input. On a file hash mismatch the build leaves two diagnostic ZIPs in the output directory. Never promote either one.

## Run the local validator gates

Follow the [agent procedure](../spec/agent.md#reproduce-the-local-validator-test) with solders 0.29.0 to run the full generated vault suite, including the lost response test. Follow [Q-Day reproduction](../spec/qday.md#reproduce-with-disposable-assets) with its separately verified ELF. Both use disposable ledgers. The static public mapping in the release is a build fixture. Only fresh local mappings have the corresponding test signers. Do not present the packaged ELF as a live deployment. The M7 signed transaction fixtures came from a prior devnet run. Their replay is separate from new validator activity.

The [summary collector](../tools/preview/localnet.py) accepts `--bin-dir`, `--vaults`, `--qday` and a new `--out` JSON path. Use the exact release binaries and fresh run directories. For an evidence refresh, store the summary under `docs/evidence/m9-localnet.json` and the unmodified public compact `fresh-evidence.json` and `retained-evidence.json` with the `m9-` prefix alongside it. Keep all other working data private. Run the agent tests and the adapter suite again to replay the newly recorded authorizations and proofs. The report verifier checks harness digests and individual case outcomes. These checks cannot authenticate a validator operator.

## Measure and review

See [benchmark methodology](benchmarks.md) for sampling and the raw measurements. Check [the inventory](evidence/m9-dependencies.json) offline, then use a networked environment with npm and cargo-audit for current advisories.

```sh
python3 tools/preview/dependencies.py
cargo install cargo-audit --locked --version 0.23.0
python3 tools/preview/dependencies.py --audit
```

The inventory covers resolved external lock entries, including optional and target-specific packages. It is not a list of libraries linked into each binary. The gate rejects unexpected registries, undeclared local crates, missing integrity data, inventory drift, vulnerability advisories and all Rust advisory warnings. No maintenance exceptions remain. Advisory data changes over time.

For a deliberate dependency or compiler update, review lockfile changes, refresh the inventory with `--write`, rerun both clean builds, remeasure the exact resulting binaries, repeat conformance and validator gates and review the evidence differences before committing. Preserve earlier reports with their Git revisions.
