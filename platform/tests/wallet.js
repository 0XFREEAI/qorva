// Wallet Standard test double. Only loaded by Playwright, never bundled.
window.testWallet = (name, address, signer) => {
  const chains = ["solana:devnet"],
    features = ["solana:signTransaction"];
  const account = { address, chains, features };
  let changed;
  const wallet = {
    name,
    version: "1.0.0",
    chains,
    accounts: [],
    features: {
      "standard:connect": {
        async connect() {
          wallet.accounts = [account];
          return { accounts: wallet.accounts };
        },
      },
      "standard:disconnect": {
        async disconnect() {
          wallet.accounts = [];
        },
      },
      "standard:events": {
        on(_, cb) {
          changed = cb;
          return () => (changed = null);
        },
      },
      "solana:signTransaction": {
        supportedTransactionVersions: ["legacy", 0],
        async signTransaction(...requests) {
          if (window.decline || --window.stopAt === 0) {
            window.decline = false;
            throw Error("Approval declined");
          }
          return Promise.all(
            requests.map(async (r) => {
              if (
                r.chain !== "solana:devnet" ||
                r.account !== account ||
                r.transaction[0] !== 1 ||
                r.transaction[65] !== 128
              )
                throw Error("Unexpected signing request");
              const signedTransaction = r.transaction.slice();
              if (name === "Solflare" && window.adjustBudget) {
                // Fixture for a v0 wallet changing the two compute parameters.
                const ix = 65 + 5 + signedTransaction[69] * 32 + 32 + 1;
                const view = new DataView(signedTransaction.buffer);
                if (view.getUint8(ix + 3) !== 2 || view.getUint8(ix + 11) !== 3)
                  throw Error("Budget layout changed");
                if (view.getUint32(ix + 4, true) !== 50000)
                  throw Error("Unexpected Solflare compute limit");
                if (window.overrideLimit)
                  view.setUint32(ix + 4, window.overrideLimit, true);
                view.setBigUint64(ix + 12, BigInt(window.adjustBudget), true);
              }
              const signature = await signer(signedTransaction.slice(65));
              signedTransaction.set(signature, 1);
              return { signedTransaction };
            }),
          );
        },
      },
    },
  };
  window.testDisconnect = () => changed({ accounts: [] });
  window.dispatchEvent(
    new CustomEvent("wallet-standard:register-wallet", {
      detail: ({ register }) => register(wallet),
    }),
  );
};
