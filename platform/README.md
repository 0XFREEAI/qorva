# QORVA Developer Platform

[Open the IDE](https://0xfreeai.github.io/qorva/#ide) · [Playground](https://0xfreeai.github.io/qorva/#playground) · [Security dashboard](https://0xfreeai.github.io/qorva/#security)

The static site runs the Rust parser, type checker, interpreter, finite policy verifier, QIR validator and Solana source generator in a dedicated browser worker. A separate local service compiles a fresh program with the Solana SBF toolchain. GitHub Pages never holds a payer or receives deployment requests.

## Deployment evidence

The [guarded example](../examples/guarded.qorva) was published to [Solana devnet](https://explorer.solana.com/address/2VS7D1chPrYigo1qumHL62PcteyBwJbAzzWqq6AmsvS8?cluster=devnet) at [slot 537023519](https://explorer.solana.com/tx/5kQWSybKEUWz3q9mJ2EQ6rMUwcGELMXWjawmZ2ydCdcCkUHe5dD99kuUGAtaJ7ZYPib5qK6BrAw9UFeZmLL1izgj?cluster=devnet). The first CLI upload was interrupted by RPC limits. The IDE resumed the original buffer and verified all 79,816 program bytes and the upgrade authority after finalization. Buffer closure was checked separately. The [public receipt](devnet.json) records the initial and remaining test balance. The difference includes locked rent and fees across the attempts.

Run `python3 platform/verify_devnet.py` for a read-only check against the recorded addresses and digest. This requires a trusted devnet RPC view. There is no on-chain claim that the example was independently audited. No live token accounts were initialized.

## Try the guarded vault

1. Select **Guarded vault** and run it with Guardian and Backup. Expect a transfer of 25 units, balances of 75 and 25, and 35 units of budget left.
2. Clear one signer. The simulation rejects the payment and disables deployment. The policy can still pass its independent finite checks.
3. Choose **Missing guard**. Expand the coverage finding for a counterexample. Choose **Bounded loop** for a scalar example with no vault policy.
4. Edit the source or policy and press Ctrl+Enter or Command+Enter. The QIR and Rust tabs display generated artifacts. The Rust preview uses the repository's static mapping for inspection only.
5. Download the project to move your edits between browsers. Export the separate policy report for review. Local storage keeps one project per example. Never paste keys, recovery material or private code into the playground.

The dashboard counts checked properties in the chosen fixture. Its state count sums per-property explorations. A checked report does not establish general correctness or production readiness. Browser identity is the worker-supplied SHA-256 of the Wasm module. The native CLI separately authenticates its own executable when rebuilding.

## Build and test locally

Use Linux or WSL, Rust 1.98.1, Node 26, npm and Python 3.12. Run from the repository root. The browser build stages the shared compiler files under an ignored directory, replaces the native executable lookup with the browser module digest and omits the Wasmtime host. Editing the native compiler requires rebuilding the browser module.

```sh
rustup target add wasm32-unknown-unknown
python3 platform/compiler/build.py
npm ci --ignore-scripts --prefix platform
npm run build --prefix platform
npm test --prefix platform
python3 platform/tests/test_signer.py
python3 -m http.server 8738 --bind 127.0.0.1 --directory platform/site
```

In a second terminal run the browser tests against that server. They exercise three viewport sizes, keyboard commands, downloads, persisted projects, diagnostics, signer toggles and automated accessibility checks. They never submit a transaction.

```sh
python3 -m venv /tmp/qorva-playwright
source /tmp/qorva-playwright/bin/activate
pip install playwright==1.58.0
playwright install chromium
python3 platform/tests/browser.py
```

## One-click deployment after local setup

**Devnet research only.** This publishes a new upgradeable program. Simulation balances are fictional. The deployment does not initialize a vault, create a mint, move SPL tokens, or establish independent custody. Program IDs, role keys, the mint and token account addresses are fresh disposable test identities. The local test payer is the upgrade authority. Preserve it if you want to reclaim rent.

1. Use a private Linux or WSL account with a disposable **devnet-only** Solana CLI keypair funded with sufficient test SOL. The CLI keypair must already exist. Never enter a private key in the web page.
2. Install the [pinned Solana toolchain](../spec/solana.md) and follow the [offline SBF cache preparation](../docs/preview.md#rebuild-the-release-artifacts). Build the web assets above and the native CLI below. The signer uses a loopback port and never enables CORS. Run it on a trusted machine with no untrusted local users or processes.
3. Launch the signer from the repository root. Replace the keypair path with your disposable file.

```sh
cargo build --release --locked --bin qorva
python3 -m venv /tmp/qorva-signer
source /tmp/qorva-signer/bin/activate
pip install solders==0.29.0
python3 platform/serve.py --devnet-payer ~/.config/solana/devnet.json --allow-one-deploy
```

4. Visit [the local IDE](http://127.0.0.1:8742/#ide). Alternatively, choose **Deploy to devnet** on the hosted site to open a local project transfer. This places source and policy in the local URL fragment. Avoid sensitive data. Review the imported project. A downloaded project can also be imported from the toolbar.
5. Run a guarded program with quorum and a passing policy. Choose **Deploy to devnet** to prepare a fresh build. Review the program, payer, ELF hash, rent and balance. **Deploy to devnet** in the confirmation window authorizes one submission. No additional signing prompts appear. The service independently checks the cluster genesis, source, policy, QIR digest, role mapping, signer, program ID and final loader account. It requires finalized bytes and upgrade authority to match before reporting success.
6. Stop the service with Ctrl+C. Build directories under `~/.local/share/qorva/devnet/projects/` contain private test keys. Keep these outside Git and web roots. Only share reviewed public receipts. Do not reuse those keys for real assets.

## If a deployment is interrupted

An upload may consume fees and leave rent in a buffer. A timeout or an RPC quota error does not establish failure. Look up the same program ID on devnet. Check the exact local build folder printed by the signer and compare the program, buffer address and payer before taking further action. The signer refuses another submission after an ambiguous result. Avoid starting a new deployment until the existing one has been reconciled.

If only part of the buffer was written, stop the server and confirm the original CLI exited. Verify the program is still absent and the payer controls the buffer. Restart the signer with the additional option `--resume PROJECT_ID APPROVED_ELF_SHA256`. Use the 24-character directory name printed by the signer and the ELF hash shown during the original review. Import the exact original source and policy. Verify the addresses and select **Resume deployment**. Keep the original directory because the resumed keys refer back to it.

The signer uses solders to create a loader-v3 buffer and submit 900-byte writes in groups of up to five. It checks transaction signatures and confirmations and skips matching bytes on resume. Once every finalized buffer byte matches, the Solana CLI deploys from that buffer. RPC quotas can still interrupt uploads. Allow several minutes for large programs.

To exercise a complete fresh upload offline, use the same environment and run `python3 platform/tests/validator.py target/release/qorva`. This test runs a temporary local validator with disposable keys and checks account bytes, authority, buffer closure and duplicate submission rejection. It has no public RPC option.

## Publishing

[The Pages workflow](../.github/workflows/platform.yml) builds on a clean runner, tests the static app, then publishes only `platform/site` from main. The signer and key files are never packaged. The separate native [research preview](../docs/preview.md) remains bound to its recorded fixtures.
