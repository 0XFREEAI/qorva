# QORVA public developer beta · 0.1.0-beta.1

[Open the IDE](https://0xfreeai.github.io/qorva/#ide) · [Read the deployment guide](../platform/README.md) · [Report a problem](https://github.com/0XFREEAI/qorva/issues/new?template=developer-beta.md)

Try a guarded payment, remove one approval and inspect why the result changes. You can do the whole exercise without a wallet. Use disposable examples and Solana devnet only. Independent security review is pending.

## First five minutes

1. Run **Guarded vault** with Guardian and Backup selected. Check that 25 units move, the balances become 75 and 25, and 35 units of spending budget remain.
2. Remove one signer. The payment should fail and deployment should become unavailable. Restore the signer and run again.
3. Compare the QIR and generated Rust. Open **Missing guard** and inspect the counterexample. The dashboard checks a finite set of cases. It cannot establish safety for arbitrary inputs.
4. Save your project and policy report. Leave keys, recovery phrases and confidential source out of the browser.

## Publish the example on devnet

Return to the unchanged Guarded vault with both signers selected. Connect a dedicated Phantom or Solflare test account at the IDE link above. Review the payer, program ID, image hash and cost. This publishes an upgradeable program with the connected wallet as upgrade authority. The demo mapping uses public fixtures. Publishing does not initialize or fund token accounts.

The [reference run](../platform/browser-devnet.json) used a disposable browser test wallet. Its 88 transactions cost 0.211777975 devnet SOL including rent. Review the current estimate before signing. The reference wallet cannot establish extension compatibility.

- For manual signing, select **Wait for my click before each wallet request**. Start each batch from the IDE. Sign only the expected devnet request and wait for confirmation. The last request deploys the program.
- If signing expires, dismiss old prompts. Choose **Check status** with the same wallet, source, policy and account mapping. Changing the build can create a different program and leave rent in the original buffer.
- Keep priority fees at zero. If Solflare proposes a fee, review the [optional cap](../platform/README.md#deploy-from-the-browser) before choosing whether to proceed.
- Wait for **Devnet deployment verified**. Save the receipt privately and compare the program ID in Explorer with the original review.

## Extension test results

Each row covers one complete Chrome deployment including resumed uploads. All amounts are in devnet SOL. Rent was 0.211337975 per program. Fees reflect the selected settings for each run.

| Extension | Finalized slot | Transactions | Network fees | Total with rent |
| --- | ---: | ---: | ---: | ---: |
| Phantom | [537069964](https://explorer.solana.com/tx/4asvJLm5E3hYwHe2RtZpj19pecD6q65gY4B2tiXNJ6n2EyjAGaZE7GT2RHzxjVei7eMG3JhS6ftVaWw4yKfSxry7?cluster=devnet) | 88/88 | 0.00044 | 0.211777975 |
| Solflare | [537076381](https://explorer.solana.com/tx/P3yMu7biKX4XsuNAZUNaJLwe6zMSTRbxtGj9MY2wJTrst5TgYaeWwtzTpm2wGLSXJcpacuvitwaE2GMJCv4JpAj?cluster=devnet) | 88/88 | 0.00088 | 0.212217975 |

We checked all 176 signed transactions, including 86 writes per buffer. Each upload covered 81,736 bytes. The finalized programs matched their wallet-specific builds and upgrade authorities, and both buffers closed. The program addresses differ because each payer is part of the build. See the [recorded slots, transactions and SHA-256 digests](../platform/devnet-beta.json).

Solflare initially reported a network mismatch. The successful retry used a finalized devnet blockhash, a single first write and batches of five. If Solflare reports a network mismatch, cancel and follow the [Devnet troubleshooting steps](../platform/README.md#deploy-from-the-browser). If the fee exceeds the cap, the IDE sends nothing from that batch. Lower the priority fee in the wallet and check the on-chain status before retrying. Leave the program and account mapping unchanged.

## Verify the default example independently of the browser session

After [building the platform](../platform/README.md#build-and-test-locally), run this from the repository root. Use Node 26. No signer or key file is needed.

```sh
node platform/check-demo.mjs --beta
```

The beta command fetches both finalized deployment transactions, verifies the signatures and loader instructions, derives the payers and compares the current slots with the recorded slots. It checks the two final deployments. Fee totals and the full write history were checked separately during testing. To check the unchanged example for your own public payer, replace `--beta` with its address.

The checker rebuilds the expected image for each payer using the local compiler, template and default mapping. It checks devnet identity, finalized executable bytes, ProgramData linkage, upgrade authority and buffer closure against the public RPC. A partial upload, missing program, RPC error or mismatch returns a nonzero exit code. A matching program cannot identify which wallet extension signed it. Custom source and mappings are outside this check.

## Release checklist for maintainers

- Record the commit, successful CI and Pages runs and live browser checks at 375, 768 and 1440 pixels.
- Observe each extension separately with distinct test accounts. Save the original review, final transaction, slot and image digest. Keep personal wallet details out of public issues.
- Run the checker with both public payers in one command. Confirm both results are finalized and match the reviewed addresses and hashes. Verify loader transactions against the receipts. Hold future releases if either run is incomplete.
- Review the [known limitations](../KNOWN_LIMITATIONS.md), [private disclosure process](../SECURITY.md) and [mainnet restrictions](mainnet-readiness.md) before announcing a devnet beta.
