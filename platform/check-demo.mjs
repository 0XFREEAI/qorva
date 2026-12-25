// Read-only release check for the unedited Guarded vault and demo mapping.
// No wallet connection or receipt is needed. Never pass a key file.
import { readFile } from "node:fs/promises";
import { engine } from "./src/engine.mjs";
import { link, check } from "./src/link.mjs";
import { prepare, rpc } from "./src/loader.mjs";
import { deploymentPayer } from "./beta-proof.mjs";

const read = (path) => readFile(new URL(path, import.meta.url));
const example = async (name) =>
  (await read("../examples/" + name)).toString().replaceAll("\r\n", "\n");

async function main(payers) {
  const records = new Map();
  if (payers.length === 1 && payers[0] === "--beta") {
    const proofs = JSON.parse(await read("devnet-beta.json"));
    check(
      proofs.length === 2 && new Set(proofs.map((p) => p.program)).size === 2,
      "Expected two distinct beta programs",
    );
    for (const record of proofs) {
      const tx = await rpc("getTransaction", record.signature, {
        commitment: "finalized",
        encoding: "base64",
        maxSupportedTransactionVersion: 0,
      });
      const payer = await deploymentPayer(record, tx);
      check(!records.has(payer), "Duplicate beta payer");
      records.set(payer, record);
    }
    payers = [...records.keys()];
  }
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
      const record = records.get(payer);
      if (record)
        check(
          record.program === program &&
            record.sha256 === sha256 &&
            record.bytes === build.elf.length,
          "Beta image or address mismatch",
        );
      const state = await prepare(build);
      if (record)
        check(state.slot === record.slot, "Unexpected current deployment slot");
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
