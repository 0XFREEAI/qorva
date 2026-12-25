// Standalone disposable test driver. Never accepts a caller-supplied plan.
import { generateKeyPairSync, sign } from "node:crypto";
import {
  mkdirSync,
  readFileSync,
  writeFileSync,
  appendFileSync,
} from "node:fs";
import { setTimeout as wait } from "node:timers/promises";
import assert from "node:assert/strict";
import * as sdk from "@qdayguy/q-day-continuity";
import {
  Keypair,
  SystemProgram,
  Transaction,
  TransactionInstruction,
} from "@qdayguy/q-day-continuity/web3";
import {
  admit,
  check,
  checkCache,
  checkFrame,
  expected,
  hex,
  intentId,
  PIN,
  TOKEN,
} from "./protocol.mjs";
import { connect, deployment, finalized } from "./network.mjs";
import { makeProof, submit, wallet, status } from "./adapter.mjs";
import { readEvidence, verifyEvidence } from "./evidence.mjs";

const [mode, out, ...extra] = process.argv.slice(2);
check(
  (mode === "--local" || mode === "--devnet") && out && !extra.length,
  "usage: node run.mjs --local|--devnet NEW_DIRECTORY",
);
const local = mode === "--local";
mkdirSync(out);
const save = (name, v) =>
  writeFileSync(out + "/" + name + ".json", JSON.stringify(v), { flag: "wx" });
const net = connect(local),
  c = net.connection;
const chain = await deployment(net);
const payer = local
  ? Keypair.generate()
  : Keypair.fromSecretKey(
      Uint8Array.from(
        JSON.parse(readFileSync(process.env.QDAY_DEVNET_PAYER, "utf8")),
      ),
    );
const relay = payer.publicKey;
if (local) {
  const id = await c.requestAirdrop(relay, 2000000000);
  for (let n = 0; n < 40 && !(await c.getSignatureStatuses([id])).value[0]; n++)
    await wait(250);
} else
  check(
    String(relay) === process.env.QDAY_DEVNET_PAYER_ADDRESS,
    "dedicated devnet payer mismatch",
  );
const starting = await c.getBalance(relay);
check(starting >= 250000000, "requires 0.25 test SOL");
const [frameRent, uploadRent, cacheRent, mintRent, tokenRent] =
  await Promise.all(
    [209, 3744, 20616, 82, 165].map((n) =>
      c.getMinimumBalanceForRentExemption(n),
    ),
  );
check(
  frameRent < 3000000 &&
    uploadRent < 35000000 &&
    cacheRent < 160000000 &&
    mintRent + tokenRent < 5000000,
  "rent exceeds test envelope",
);
console.log(
  "pinned",
  chain.elf,
  chain.genesis,
  "rents",
  frameRent,
  uploadRent,
  cacheRent,
);
const pq = generateKeyPairSync("ml-dsa-44");
const publicKey = pq.publicKey
  .export({ format: "der", type: "spki" })
  .subarray(-1312);
const proof = (i, action) =>
  makeProof(i, action, publicKey, (m) => sign(null, m, pq.privateKey));

async function setup(owner, mint, token) {
  const tx = new Transaction({
    feePayer: relay,
    ...(await c.getLatestBlockhash()),
  });
  const w = (pubkey) => ({ pubkey, isWritable: true, isSigner: false });
  const auth = { pubkey: relay, isWritable: false, isSigner: true };
  const programId = sdk.TOKEN_PROGRAM_ID;
  const tokenIx = (keys, ...data) =>
    new TransactionInstruction({ keys, programId, data: Buffer.concat(data) });
  const allocate = (pair, space, lamports) =>
    SystemProgram.createAccount({
      fromPubkey: relay,
      newAccountPubkey: pair.publicKey,
      programId,
      space,
      lamports,
    });
  tx.add(
    SystemProgram.transfer({
      fromPubkey: relay,
      toPubkey: owner,
      lamports: 1000000,
    }),
    allocate(mint, 82, mintRent),
    tokenIx(
      [w(mint.publicKey)],
      Buffer.of(20, 0),
      relay.toBuffer(),
      Buffer.of(0),
    ),
    allocate(token, 165, tokenRent),
    tokenIx(
      [w(token.publicKey), { ...w(mint.publicKey), isWritable: false }],
      Buffer.of(18),
      owner.toBuffer(),
    ),
    tokenIx(
      [w(mint.publicKey), w(token.publicKey), auth],
      Buffer.of(7, 100, 0, 0, 0, 0, 0, 0, 0),
    ),
    tokenIx([w(mint.publicKey), auth], Buffer.of(6, 0, 0)),
  );
  tx.sign(payer, mint, token);
  const sig = await c.sendRawTransaction(tx.serialize(), {
    preflightCommitment: "confirmed",
  });
  const result = await c.confirmTransaction({
    signature: sig,
    lastValidBlockHeight: tx.lastValidBlockHeight,
  });
  check(!result.value.err, "setup failed");
  return sig;
}

// Simulations use disposable accounts and no signatures. Only the original
// authorized plan may cross the submission boundary.
async function rejectSimulation(ixs, blockhash, reason) {
  const tx = new Transaction({
    feePayer: relay,
    recentBlockhash: blockhash,
  }).add(...ixs);
  const bytes = tx.serialize({
    verifySignatures: false,
    requireAllSignatures: false,
  });
  const { value } = await net.rpc("simulateTransaction", [
    bytes.toString("base64"),
    {
      encoding: "base64",
      sigVerify: false,
      commitment: "confirmed",
      replaceRecentBlockhash: true,
    },
  ]);
  check(
    value.err && value.logs?.some((l) => l.includes("Error Code: " + reason)),
    "simulation missing expected rejection " +
      reason +
      ": " +
      JSON.stringify(value.logs?.slice(-6)),
  );
  return { reason, error: value.err, units: value.unitsConsumed };
}
async function begin(retain) {
  const name = retain ? "retained" : "fresh";
  const [original, recipient, mint, token, cache] = Array.from(
    { length: 5 },
    () => Keypair.generate(),
  );
  const next = retain ? undefined : Keypair.generate();
  const setupId = await setup(original.publicKey, mint, token);
  const cutoff = BigInt(await c.getSlot()) + (local ? 54n : 260n);
  const i = Object.freeze({
    schema: 1,
    genesis: chain.genesis,
    program: PIN.program,
    policy: "vault-v4/no-guardians",
    tokenProgram: TOKEN,
    owner: String(original.publicKey),
    relay: String(relay),
    destination: String(recipient.publicKey),
    token: String(token.publicKey),
    mint: String(mint.publicKey),
    rawAmount: "100",
    deposit: "1000000",
    cutoff: String(cutoff),
    keyHash: hex(publicKey),
    retain,
    lockCache: String(cache.publicKey),
    claimCache: String((next ?? cache).publicKey),
    frameRent,
    uploadRent,
    cacheRent,
  });
  const a = admit(i);
  save(name + "-intent", { i, setupId });
  console.log(name, "frame", String(a.frame), "cutoff", String(cutoff));
  const onProgress = (event) => {
    appendFileSync(out + "/" + name + ".jsonl", JSON.stringify(event) + "\n");
    if (event.status === "confirmed")
      console.log(name, "confirmed", event.signature);
  };
  const submitStage = (action, opts) =>
    submit(net, i, action, intentId(i, action), {
      relay: wallet(payer),
      participant: wallet(original),
      onProgress,
      ...opts,
    });
  const enroll = await submitStage("enroll", {});
  const lockProof = proof(i, "lock");
  const lockOptions = { proof: lockProof, cacheSigner: cache };
  const first = await submitStage("lock", { ...lockOptions, stop: 3 });
  await assert.rejects(
    submitStage("lock", { ...lockOptions, start: 3, proof: proof(i, "lock") }),
    /prefix/,
  );
  const rest = await submitStage("lock", { ...lockOptions, start: 3 });
  const lock = [...first, ...rest];
  check(lock.length === 8, "lock sequence");
  const cached = await c.getAccountInfo(a.lockCache);
  if (retain) checkCache(i, cached);
  else check(!cached, "lock rent not released");
  await assert.rejects(status(net, i, "recover"), /cutoff/);
  console.log(name, "locked", lock.at(-1));
  // The original owner and lock signing objects are not returned.
  return { i, name, recipient, next, enroll, lock, onProgress, setupId };
}
async function recover({
  i,
  name,
  recipient,
  next,
  enroll,
  lock,
  onProgress,
  setupId,
}) {
  const a = admit(i);
  while (BigInt(await c.getSlot()) <= a.cutoff) await wait(local ? 400 : 1600);
  const bytes = proof(i, "recover");
  const txs = expected(i, "recover", bytes);
  let count = 0;
  const negatives = [];
  const recover = await submit(net, i, "recover", intentId(i, "recover"), {
    relay: wallet(payer),
    participant: wallet(recipient),
    proof: bytes,
    cacheSigner: next,
    onProgress: async (e) => {
      onProgress(e);
      if (e.status !== "confirmed" || e.signature == null) return;
      if (++count !== txs.length - 1) return;
      const cache = await c.getAccountInfo(a.claimCache);
      checkCache(i, cache);
      const wrong = Keypair.generate().publicKey;
      const hash = (await c.getLatestBlockhash()).blockhash;
      negatives.push(
        await rejectSimulation(
          [sdk.buildRelease({ cache: a.claimCache, relay: wrong })],
          hash,
          "InvalidChunk",
        ),
      );
      const bad = expected(i, "recover", bytes).at(-1).instructions;
      bad[1].keys[1].pubkey = wrong;
      negatives.push(await rejectSimulation(bad, hash, "InvalidRecoveryProof"));
    },
  });
  check(negatives.length === 2, "negative controls");
  const migrated = sdk.decodeVaultFrame(await c.getAccountInfo(a.frame));
  checkFrame(i, migrated, "done");
  assert.throws(() => checkFrame(i, migrated, "recover"), /stale vault/);
  if (!local)
    await assert.rejects(
      sdk.createRecoveryPlan({
        ...a,
        connection: c,
        recoveryPublicKey: publicKey,
        recoverySignature: bytes.subarray(1312),
      }),
      /phase/,
    );
  save(name + "-ids", { enroll, lock, recover });
  return { i, name, ids: { enroll, lock, recover }, negatives, setupId };
}
const pending = [];
for (const retain of [false, true]) pending.push(await begin(retain));
const completed = [];
for (const job of pending) completed.push(await recover(job));
for (const { i, name, ids, negatives, setupId } of completed) {
  const { bundle, report } = await finalized(net, i, ids, (b) =>
    save(name + "-records", b),
  );
  save(name + "-evidence", bundle);
  const replay = verifyEvidence(
    readEvidence(out + "/" + name + "-evidence.json"),
    { localGenesis: local ? i.genesis : undefined },
  );
  check(
    replay.evidenceSha256 === report.evidenceSha256,
    "offline evidence mismatch",
  );
  save(name + "-report", {
    ...report,
    setupId,
    negativeSimulations: negatives,
  });
  console.log(
    name,
    "finalized",
    report.claimSlot,
    report.fees,
    report.evidenceSha256,
  );
}
const spent = starting - (await c.getBalance(relay, "finalized"));
save("summary", { chain, starting, spent });
console.log("net test payer lamports spent", spent);
