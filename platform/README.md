# QORVA Developer Platform

[Open the IDE](https://0xfreeai.github.io/qorva/#ide) · [Playground](https://0xfreeai.github.io/qorva/#playground) · [Security dashboard](https://0xfreeai.github.io/qorva/#security)

The static site runs the Rust parser, type checker, interpreter, finite policy verifier, QIR validator and Solana source generator in a dedicated browser worker. The browser links a parameterized Solana program and requests devnet signatures directly from Phantom or Solflare through Wallet Standard. You can deploy without a CLI, local signing service or key file.

## Public developer beta · 0.1.0-beta.1

[Getting started](../docs/developer-beta.md) · [Extension receipts](devnet-beta.json) · [Feedback](https://github.com/0XFREEAI/qorva/issues/new?template=developer-beta.md)

Both browser extensions completed the guarded vault deployment. Run `node platform/check-demo.mjs --beta` from the repository root after building the platform to verify the final transactions and deployed programs. Amounts are in devnet SOL.

| Extension | Finalized slot | Transactions | Network fees | Total with rent |
| --- | ---: | ---: | ---: | ---: |
| Phantom | [537069964](https://explorer.solana.com/tx/4asvJLm5E3hYwHe2RtZpj19pecD6q65gY4B2tiXNJ6n2EyjAGaZE7GT2RHzxjVei7eMG3JhS6ftVaWw4yKfSxry7?cluster=devnet) | 88/88 | 0.00044 | 0.211777975 |
| Solflare | [537076381](https://explorer.solana.com/tx/P3yMu7biKX4XsuNAZUNaJLwe6zMSTRbxtGj9MY2wJTrst5TgYaeWwtzTpm2wGLSXJcpacuvitwaE2GMJCv4JpAj?cluster=devnet) | 88/88 | 0.00088 | 0.212217975 |

## Earlier test wallet deployment

The [guarded example](../examples/guarded.qorva) was published directly from Chrome to [Solana devnet](https://explorer.solana.com/address/3pH9uW3B3kuxiNdJjZgVNwQL3TZkJBSd2bd1RPqZiVw2?cluster=devnet) at [slot 537031554](https://explorer.solana.com/tx/2ztbQAMb3Mhz1DqRjFZv98SZoKMzHAZ3zeHNV4j3ZUNLjqHzP5SN1jZgog75dMcSD8Jjon22gNT33Q6D5gffEcdG?cluster=devnet). The disposable test wallet signed 88 transactions using Web Crypto. Rent was 0.211337975 devnet SOL and fees were 0.00044 SOL. The [browser receipt](browser-devnet.json) includes the public mapping and linked image digest. The [older CLI receipt](devnet.json) is historical.

The test wallet implemented the same Wallet Standard interface used by the site. This run does not certify signing behavior in either vendor's extension.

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

## Deploy from the browser

1. Open the [IDE](https://0xfreeai.github.io/qorva/#ide) in a browser with Phantom or Solflare. Use a dedicated devnet account. Click **Connect wallet** and choose the extension. The wallet stays in control of each signature.
2. Run the guarded vault with a quorum. Choose **Deploy to devnet**. Check the account, program ID, hash, balance and estimated rent and fees. The payer also becomes upgrade and refund authority.
3. The default addresses are a public fixture for demonstrating program publication. To use the program later, replace them under **Public accounts & build details** with your own distinct public keys and mint decimals. Choose **Review new mapping** and save the mapping with your project. The owner, guardian and backup are separate signers. The browser cannot verify that you control those keys.
4. Select **Deploy to devnet** once and approve the wallet prompts. Keep the tab open. A fresh upload uses multiple approvals for buffer creation, batches of up to 20 writes for Phantom or five for Solflare and final deployment. Your wallet may impose smaller batches. Use a v0-capable wallet. QORVA requests zero priority fees and checks every signed message before sending. The tab title changes when a batch is waiting for approval. If the signing countdown expires, dismiss the old wallet prompt and choose **Check status**. The review shows the existing upload progress and the remaining cost. Request fresh signatures for the remaining transactions. A brief pause reason stays in this tab until successful verification or tab closure. Wallet approval alone does not confirm a transaction. Denying a request stops the flow. Previously confirmed rent and fees still apply.
5. Save the verified receipt and inspect the program on Explorer. This publishes an upgradeable program only. Vault initialization, funding, token transfers and retirement are separate operations. The browser beta is for devnet only.

**Approve one batch at a time** — Select **Wait for my click before each wallet request**. This option is preselected after a signing timeout in the same tab. Check the next step and transaction count, then click **Open Phantom** or **Open Solflare** when ready. The IDE fetches a fresh blockhash for the request. The timer starts when the IDE requests a signature. Solflare has 40 seconds because its finalized blockhash is older. Phantom has 65 seconds. After confirmation, the IDE reads the buffer again and waits for your next click. Approve the final deployment separately and wait for **Devnet deployment verified**. Clear the checkbox to continue automatically between batches.

**Solflare network mismatch** — Cancel if the extension warns of a mismatch. Keep Solflare on Devnet. Under **Settings → General → Network**, verify Devnet, then check the IDE's on-chain status. The IDE rechecks the devnet genesis and validates a finalized blockhash before each Solflare request. The first write is sent for signing alone. Select **Request one transaction at a time in Solflare** to keep later writes separate. Each transaction still needs a wallet signature. If a fresh single request reports a mismatch, stop and report the wallet version and warning text. Never switch to mainnet to complete this test.

**Solflare budget changes** — QORVA requests 50,000 compute units per Solflare transaction. An unsigned devnet simulation of buffer creation consumed 2,820 units. At a sample price of 100,000 micro-lamports per unit, the priority fee would be 5,000 lamports instead of 40,000 at the previous 400,000-unit limit. The wallet can propose a different price. QORVA calculates the fee from the signed message before broadcasting.

The extension can change the compute limit (1 to 1,400,000 units) or the positions of the two compute budget instructions. QORVA rebuilds the allowed message, checks every byte including the blockhash, account permissions and ordered deployment instructions, then verifies the signature over the returned message. Phantom still requires an exact match to the original request.

Priority fees are off by default. If Solflare adds one, choose zero in the wallet or explicitly enable the optional 20,000 lamport cap per transaction in QORVA. The review shows the total at the cap. An 88-transaction upload could add up to 0.00176 devnet SOL. The cap uses [Solana’s fee calculation](https://solana.com/docs/core/fees/fee-structure) with upward rounding. An over-cap transaction stops the entire signing batch before submission. A new session, changed mapping or retry after a pause requires fresh opt-in.

**Interrupted upload** — Reopen the exact project with the same account, mapping and runtime version. The browser derives the same program and buffer addresses, compares the on-chain buffer with the linked bytes and offers only missing writes. Reopening an already deployed build verifies it without signing. A changed build or wallet derives a different address. Keep the original mapping and wallet until completion. If an upload is abandoned, the wallet remains buffer authority and rent stays in that buffer until it is closed or consumed.

## What gets deployed

The Rust worker validates QIR and the Solana subset, checks every signer mask and requires every allowed mask to yield the same transfer amount and return value. The browser profile supports one static classic SPL Token payment with the example voter domains. Other programs can still run in the playground when the interpreter accepts them.

[Build script](sbf/build.py) compiles the shared vault runtime with a fixed payment plan and a 410-byte read-only data region. To regenerate the template run `python3 platform/sbf/build.py` using cargo-build-sbf 4.5.0 and platform tools v1.57. Compare both output files with the checked-in versions. The [linker](src/link.mjs) verifies the template digest and placeholder, then fills only that region. It binds the program, payer, public roles, policy parameters, signer truth table, payment, result and a digest covering the compiler outputs. The Rust tab shows the native reference target. Browser publication uses the specialized runtime with refund support.

The [loader](src/loader.mjs) checks devnet genesis, derives addresses with the connected wallet as base, verifies every returned message and signature, confirms the uploaded bytes and checks finalized ProgramData, authority and buffer closure. Receipts rely on the RPC view. These controls assume a trusted application bundle, wallet and browser.

## Validator integration tests

Start a fresh disposable Solana test validator on loopback RPC port 18899 alongside the static server above. Install solders and Playwright in the test environment. Run each command from the repository root.

```sh
python3 platform/tests/wallet_validator.py Phantom
python3 platform/tests/wallet_validator.py Solflare
```

The harness registers a Wallet Standard test double, routes devnet requests to loopback in that test context and substitutes the expected genesis response there. It exercises disconnect, declined signatures, interrupted uploads and resumption, then runs the [native vault cases](../tools/solana/localnet.py) against the deployed program. Test signing code is excluded from the site bundle.
