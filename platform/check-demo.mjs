// Read-only release check for the unedited Guarded vault and demo mapping.
// No wallet connection or receipt is needed. Never pass a key file.
import { readFile } from "node:fs/promises";
import { engine } from "./src/engine.mjs";
import { link } from "./src/link.mjs";
import { prepare } from "./src/loader.mjs";

const read = (path) => readFile(new URL(path, import.meta.url));
const example = async (name) =>
  (await read("../examples/" + name)).toString().replaceAll("\r\n", "\n");

async function main(payers) {
  if (
    !payers.length ||
    new Set(payers).size !== payers.length ||
    !payers.every((p) => /^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(p))
  ) {
    throw Error("Supply distinct public devnet payer addresses only.");
  }
  const run = await engine(await read("site/compiler.wasm"));
  const review = run({
    source: await example("guarded.qorva"),
    policy: await example("treasury.json"),
    voters: ["guardian", "backup"],
  });
  const image = new Uint8Array(await read("site/vault.bin"));
  const builds = await Promise.all(
    payers.map((payer) => link(image, review, payer)),
  );
  for (const build of builds) {
    const { program, payer, sha256 } = build;
    try {
      const state = await prepare(build);
      if (!state.slot) {
        process.exitCode = 1;
        console.log(
          JSON.stringify({
            payer,
            program,
            sha256,
            status: "incomplete",
            remainingTransactions: state.count,
          }),
        );
        continue;
      }
      console.log(
        JSON.stringify({
          payer,
          program,
          sha256,
          status: "finalized",
          slot: state.slot,
          explorer:
            "https://explorer.solana.com/address/" +
            program +
            "?cluster=devnet",
        }),
      );
    } catch (error) {
      process.exitCode = 1;
      console.error(
        JSON.stringify({
          payer,
          program,
          status: "unverified",
          reason: error.message,
        }),
      );
    }
  }
}

main(process.argv.slice(2)).catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});
