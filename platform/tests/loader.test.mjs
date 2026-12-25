import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import {
  getCompiledTransactionMessageDecoder,
  getCompiledTransactionMessageEncoder,
  getAddressDecoder,
  getBase64Decoder,
  getBase58Decoder,
  AccountRole,
} from "@solana/kit";
import { deploymentPayer } from "../beta-proof.mjs";
import { engine } from "../src/engine.mjs";
import { example, link, keyBytes, loader } from "../src/link.mjs";
import {
  packet,
  missing,
  inspect,
  validate,
  prepare,
  requestSignatures,
  nextBatch,
  walletLifetime,
  walletWindow,
  writeLimit,
} from "../src/loader.mjs";
import layout from "../sbf/layout.json" with { type: "json" };
const run = await engine(await readFile("site/compiler.wasm"));
const image = new Uint8Array(await readFile("site/vault.bin"));
const read = async (path) =>
  (await readFile("../examples/" + path, "utf8")).replaceAll("\r\n", "\n");
const source = await read("guarded.qorva"),
  policy = await read("treasury.json");
const review = (text = source, voters = ["guardian", "backup"]) =>
  run({ source: text, policy, voters });
const pair = await crypto.subtle.generateKey("Ed25519", false, [
  "sign",
  "verify",
]);
const payer = getAddressDecoder().decode(
  new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey)),
);
const d = await link(image, review(), payer);
test("only the configuration region changes, and identities follow the approved build", async () => {
  assert.equal(d.program, (await link(image, review(), payer)).program);
  const other = await link(
    image,
    review(source.replace("7, 25", "7, 30")),
    payer,
  );
  assert.notEqual(d.program, other.program);
  assert.notEqual(d.binding, other.binding);
  assert.notEqual(d.sha256, other.sha256);
  for (const program of [d, other]) {
    assert.deepEqual(
      program.elf.slice(0, layout.offset),
      image.slice(0, layout.offset),
    );
    assert.deepEqual(
      program.elf.slice(layout.offset + layout.size),
      image.slice(layout.offset + layout.size),
    );
  }
  const tamper = image.slice();
  tamper[0] ^= 1;
  await assert.rejects(link(tamper, review(), payer), /template/);
  await assert.rejects(
    link(image, review(source, ["owner"]), payer),
    /approvals/,
  );
  await assert.rejects(
    link(image, review(), payer, { ...example, owner: payer }),
    /distinct/,
  );
  await assert.rejects(
    link(image, review(), payer, { ...example, decimals: 256 }),
    /DECIMALS/,
  );
});
test("resumption compares bytes and writes only changed chunks", () => {
  assert.equal(missing(d, d.elf).length, 0);
  const altered = d.elf.slice();
  altered[4096] ^= 1;
  const writes = missing(d, altered);
  assert.equal(writes.length, 1);
  assert.equal(new DataView(writes[0][0].data.buffer).getUint32(4, true), 3808);
  for (const ix of missing(d))
    assert.ok(
      packet(payer, ix, { blockhash: payer, lastValidBlockHeight: 1 }).length <=
        1232,
    );
});
test("reject changed wallet messages, wrong signature and non-devnet RPC", async (t) => {
  const original = packet(payer, missing(d)[0], {
    blockhash: payer,
    lastValidBlockHeight: 1,
  });
  const signed = original.slice();
  signed.set(
    new Uint8Array(
      await crypto.subtle.sign("Ed25519", pair.privateKey, signed.slice(65)),
    ),
    1,
  );
  assert.ok(await validate(payer, original, signed));
  await assert.rejects(
    validate(example.guardian, original, signed),
    /signature/,
  );
  signed[71] ^= 1;
  await assert.rejects(validate(payer, original, signed), /changed/);
  t.mock.method(globalThis, "fetch", async (_, opts) =>
    Response.json({ id: JSON.parse(opts.body).id, result: "other" }),
  );
  await assert.rejects(prepare(d), /network/);
});
test("finalized receipt requires exact program, bytes, wallet and closed buffer", () => {
  const account = (bytes, executable = false) => ({
    executable,
    owner: loader,
    data: [getBase64Decoder().decode(bytes), "base64"],
  });
  const p = account(
    Uint8Array.of(2, 0, 0, 0, ...keyBytes(d.programData)),
    true,
  );
  const pd = new Uint8Array(d.elf.length + 45);
  pd[0] = 3;
  pd[4] = 77;
  pd[12] = 1;
  pd.set(keyBytes(payer), 13);
  pd.set(d.elf, 45);
  assert.equal(inspect(d, [p, account(pd), null]).slot, 77);
  assert.throws(() => inspect(d, [p, account(pd), {}]), /mismatch/);
  for (const i of [13, 45, pd.length - 1]) {
    const wrong = pd.slice();
    wrong[i] ^= 1;
    assert.throws(() => inspect(d, [p, account(wrong), null]), /mismatch/);
  }
  assert.throws(() => inspect(d, [null, null, account(pd)]), /layout/);
});

test("relink the public browser deployment from source and public keys", async () => {
  const receipt = JSON.parse(await readFile("browser-devnet.json", "utf8"));
  const built = await link(image, review(), receipt.payer, receipt.mapping);
  for (const field of [
    "program",
    "programData",
    "buffer",
    "binding",
    "sha256",
    "policyHash",
    "sourceHash",
    "qirHash",
  ]) {
    assert.equal(built[field], receipt[field], field);
  }
});

test("v0 wallet requests pin limit and zero priority fee and reject any rewrite", async () => {
  const original = packet(payer, missing(d)[0], {
    blockhash: payer,
    lastValidBlockHeight: 1,
  });
  assert.equal(original[65], 128);
  const decoded = getCompiledTransactionMessageDecoder().decode(
    original.slice(65),
  );
  assert.equal(decoded.version, 0);
  assert.equal(decoded.instructions.length, 3);
  const [limit, price] = decoded.instructions;
  assert.deepEqual([...limit.data], [2, 64, 13, 3, 0]);
  assert.deepEqual([...price.data], [3, 0, 0, 0, 0, 0, 0, 0, 0]);
  const changed = original.slice();
  const pos = Buffer.from(changed).indexOf(price.data, 65);
  assert.ok(pos >= 65);
  changed[pos + 1] = 1;
  changed.set(
    new Uint8Array(
      await crypto.subtle.sign("Ed25519", pair.privateKey, changed.slice(65)),
    ),
    1,
  );
  await assert.rejects(validate(payer, original, changed), /priority fee/);
});
test("stalled requests expire and a late response cannot resume the caller", async () => {
  let finish;
  const wallet = { sign: () => new Promise((resolve) => (finish = resolve)) };
  await assert.rejects(
    requestSignatures(wallet, [new Uint8Array(100)], 10),
    /timed out/,
  );
  finish([]);
});

test("manual signing keeps the final deployment separate from remaining writes", () => {
  assert.deepEqual(nextBatch({ resume: false, count: 88 }, 20), {
    label: "Create upload buffer",
    size: 1,
  });
  assert.deepEqual(nextBatch({ resume: true, count: 7 }, 20), {
    label: "Upload program",
    size: 6,
  });
  assert.equal(nextBatch({ resume: true, count: 7 }, 2).size, 2);
  assert.deepEqual(nextBatch({ resume: true, count: 1 }, 20), {
    label: "Deploy program",
    size: 1,
  });
});

test("Solflare verifies the actual signature and admits only bounded budget changes", async () => {
  const original = packet(payer, missing(d).at(-1), {
    blockhash: payer,
    lastValidBlockHeight: 1,
  });
  const solflare = { solflare: true };
  const allowed = { ...solflare, allowPriority: true };
  async function sign(edit) {
    const msg = getCompiledTransactionMessageDecoder().decode(
      original.slice(65),
    );
    const [a, b, c] = msg.instructions;
    const limit = (n) =>
      new DataView(a.data.buffer, a.data.byteOffset).setUint32(1, n, true);
    const price = (n) =>
      new DataView(b.data.buffer, b.data.byteOffset).setBigUint64(1, n, true);
    edit({ msg, a, b, c, limit, price });
    const bytes = getCompiledTransactionMessageEncoder().encode(msg);
    const sig = new Uint8Array(
      await crypto.subtle.sign("Ed25519", pair.privateKey, bytes),
    );
    return Uint8Array.of(1, ...sig, ...bytes);
  }
  const reordered = await sign(({ msg, a, b, c, limit }) => {
    limit(450000);
    msg.instructions = [b, c, a];
  });
  assert.ok(await validate(payer, original, reordered, solflare));
  await assert.rejects(validate(payer, original, reordered), /changed/);
  reordered[1] ^= 1;
  await assert.rejects(
    validate(payer, original, reordered, allowed),
    /signature/,
  );
  const exact = await sign(({ price }) => price(100000n));
  await assert.rejects(
    validate(payer, original, exact, solflare),
    /20000 priority lamports/,
  );
  assert.ok(await validate(payer, original, exact, allowed));
  for (const p of [100001n, 18446744073709551615n])
    await assert.rejects(
      validate(payer, original, await sign(({ price }) => price(p)), allowed),
      /Above/,
    );
  await assert.rejects(
    validate(payer, original, await sign(({ price }) => price(1n)), solflare),
    /1 priority lamports/,
  );
  for (const edit of [
    ({ limit }) => limit(0),
    ({ limit }) => limit(1400001),
    ({ msg }) => (msg.lifetimeToken = example.guardian),
    ({ msg }) => (msg.staticAccounts[0] = example.guardian),
    ({ msg }) => msg.header.numReadonlyNonSignerAccounts--,
    ({ a }) => (a.accountIndices = [0]),
    ({ a, b }) => (a.data = b.data),
    ({ c }) => (c.data[17] ^= 1),
    ({ c }) => c.accountIndices.reverse(),
    ({ c }) => (c.programAddressIndex = 0),
    ({ msg, c }) => msg.instructions.push(c),
  ]) {
    await assert.rejects(
      validate(payer, original, await sign(edit), allowed),
      /changed the deployment message/,
    );
  }
  await assert.rejects(
    validate(payer, original, Uint8Array.of(...exact, 0), allowed),
    /changed/,
  );
});

test("Solflare requests 50k CU at zero price for single and paired operations", () => {
  const write = {
    programAddress: loader,
    accounts: [],
    data: Uint8Array.of(0, 0, 0, 0),
  };
  for (const operations of [[write], [write, write]]) {
    const unsigned = packet(
      payer,
      operations,
      { blockhash: payer, lastValidBlockHeight: 1 },
      { solflare: true },
    );
    const { instructions } = getCompiledTransactionMessageDecoder().decode(
      unsigned.slice(65),
    );
    assert.equal(instructions.length, operations.length + 2);
    assert.deepEqual([...instructions[0].data], [2, 80, 195, 0, 0]);
    assert.deepEqual([...instructions[1].data], [3, 0, 0, 0, 0, 0, 0, 0, 0]);
  }
});

test("Solflare checks finalized devnet blockhash visibility before signing", async (t) => {
  const wallet = { name: "Solflare", batch: 20 };
  const hash = { blockhash: payer, lastValidBlockHeight: 123 };
  const genesis = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";
  let network = genesis,
    recognized = true,
    slot = 22;
  const calls = [];
  t.mock.method(globalThis, "fetch", async (url, opts) => {
    assert.equal(url, "https://api.devnet.solana.com");
    const { method, params, id } = JSON.parse(opts.body);
    calls.push(method);
    let result;
    if (method === "getGenesisHash") result = network;
    else if (method === "getLatestBlockhash") {
      assert.deepEqual(params, [{ commitment: "finalized" }]);
      result = { context: { slot: 22 }, value: hash };
    } else {
      assert.equal(method, "isBlockhashValid");
      assert.deepEqual(params, [
        payer,
        { commitment: "finalized", minContextSlot: 22 },
      ]);
      result = { context: { slot }, value: recognized };
    }
    return Response.json({ id, result });
  });
  assert.deepEqual(await walletLifetime(wallet), hash);
  assert.deepEqual(calls, [
    "getGenesisHash",
    "getLatestBlockhash",
    "isBlockhashValid",
  ]);
  recognized = false;
  await assert.rejects(walletLifetime(wallet), /No wallet request/);
  recognized = true;
  slot = 21;
  await assert.rejects(walletLifetime(wallet), /No wallet request/);
  network = "other";
  await assert.rejects(walletLifetime(wallet), /Wrong network/);
  assert.equal(calls.at(-1), "getGenesisHash");
});

test("Solflare starts with one write and respects wallet and user limits", () => {
  const sf = { name: "Solflare", batch: 20 },
    ph = { name: "Phantom", batch: 20 };
  assert.equal(writeLimit(sf, true), 1);
  assert.equal(writeLimit(sf, false), 5);
  assert.equal(writeLimit(sf, false, true), 1);
  assert.equal(writeLimit({ ...sf, batch: 2 }, false), 2);
  assert.equal(writeLimit(ph, true), 20);
  assert.equal(walletWindow(sf), 40000);
  assert.equal(walletWindow(ph), 65000);
});

test("beta verifier binds a signed loader deployment to its slot, payer, program and length", async () => {
  const data = new Uint8Array(12);
  data[0] = 2;
  new DataView(data.buffer).setBigUint64(4, BigInt(d.elf.length), true);
  const accounts = [
    payer,
    d.programData,
    d.program,
    d.buffer,
    "SysvarRent111111111111111111111111111111111",
    "SysvarC1ock11111111111111111111111111111111",
    "11111111111111111111111111111111",
    payer,
  ].map((address, i) => ({
    address,
    role:
      i === 0
        ? AccountRole.WRITABLE_SIGNER
        : i <= 3
          ? AccountRole.WRITABLE
          : AccountRole.READONLY,
  }));
  const wire = packet(payer, [{ programAddress: loader, accounts, data }], {
    blockhash: payer,
    lastValidBlockHeight: 42,
  });
  const sig = new Uint8Array(
    await crypto.subtle.sign("Ed25519", pair.privateKey, wire.slice(65)),
  );
  wire.set(sig, 1);
  const proof = {
    signature: getBase58Decoder().decode(sig),
    slot: 42,
    program: d.program,
    bytes: d.elf.length,
  };
  const receipt = {
    meta: { err: null },
    slot: 42,
    transaction: [Buffer.from(wire).toString("base64"), "base64"],
  };
  assert.equal(await deploymentPayer(proof, receipt), payer);
  for (const changed of [
    { slot: 41 },
    { bytes: 42 },
    { program: d.buffer },
    { signature: "invalid" },
  ])
    await assert.rejects(deploymentPayer({ ...proof, ...changed }, receipt));
  await assert.rejects(
    deploymentPayer(proof, { ...receipt, meta: { err: "failure" } }),
  );
  wire[wire.length - 2] ^= 1;
  await assert.rejects(
    deploymentPayer(proof, {
      ...receipt,
      transaction: [Buffer.from(wire).toString("base64"), "base64"],
    }),
    /signature/,
  );
});
