# QORVA developer beta candidate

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

## Extension test status

| Browser wallet | Devnet result |
| --- | --- |
| Phantom | The guarded example finalized at slot 537069964. All 88 transactions succeeded, 81,736 uploaded bytes matched the expected image, and the buffer closed. Rent and fees totaled 0.211777975 devnet SOL. |
| Solflare | Buffer creation finalized on devnet. The extension reported a network mismatch at the first batch of writes. Full deployment remains unverified. |

If Solflare reports a network mismatch, cancel and follow the [Devnet troubleshooting steps](../platform/README.md#deploy-from-the-browser). If the fee exceeds the cap, the IDE sends nothing from that batch. Lower the priority fee in the wallet and check the on-chain status before retrying. Leave the program and account mapping unchanged.

## Verify the default example independently of the browser session

After [building the platform](../platform/README.md#build-and-test-locally), run this from the repository root. Replace the address with your public devnet payer to check your own unchanged demo. No signer or key file is needed.

```sh
node platform/check-demo.mjs 5hifa6LSFv5HQQBMDEgCGEnvoiBbxtvkWUyYpeLcdmWp
```

The checker rebuilds the expected image for each payer using the local compiler, template and default mapping. It checks devnet identity, finalized executable bytes, ProgramData linkage, upgrade authority and buffer closure against the public RPC. A partial upload, missing program, RPC error or mismatch returns a nonzero exit code. A matching program cannot identify which wallet extension signed it. Custom source and mappings are outside this check.

## Release checklist for maintainers

- Record the commit, successful CI and Pages runs and live browser checks at 375, 768 and 1440 pixels.
- Observe each extension separately with distinct test accounts. Save the original review, final transaction, slot and image digest. Keep personal wallet details out of public issues.
- Run the checker with both public payers in one command. Confirm both results are finalized and match the reviewed addresses and hashes. Verify loader transactions against the receipts. Keep the candidate on hold if either run is incomplete.
- Review the [known limitations](../KNOWN_LIMITATIONS.md), [private disclosure process](../SECURITY.md) and [mainnet restrictions](mainnet-readiness.md) before announcing a devnet beta.
