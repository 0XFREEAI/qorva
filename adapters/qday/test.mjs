import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  Keypair,
  Transaction,
  SystemProgram,
} from "@qdayguy/q-day-continuity/web3";
import * as sdk from "@qdayguy/q-day-continuity";
import { readEvidence, verifyEvidence } from "./evidence.mjs";
import {
  admit,
  checkCache,
  checkFrame,
  describe,
  expected,
  fields,
  sha,
  inspectCleanup,
  intentId,
  PIN,
  pk,
  validatePlan,
} from "./protocol.mjs";
import { signerGuard, wallet, submit, assertFresh, beforeBroadcast } from "./adapter.mjs";

const fixture = (name) =>
  readEvidence(new URL("./fixtures/" + name + ".json", import.meta.url));
const fresh = fixture("fresh"),
  retained = fixture("retained");
function uploaded(records) {
  return Buffer.concat(
    records
      .slice(1, 6)
      .map((r) =>
        Transaction.from(
          Buffer.from(r.transaction[0], "base64"),
        ).instructions[0].data.subarray(14),
      ),
  );
}

test("both signed devnet workflows verify offline including ML-DSA and rent", () => {
  for (const b of [fresh, retained]) {
    const r = verifyEvidence(b);
    assert.equal(r.rawAmount, "100");
    assert.equal(r.lamports, "1000000");
    assert.deepEqual(r.claimSigners, [b.intent.relay, b.intent.destination]);
    assert.equal(r.originalInRecovery, false);
    assert.equal(r.recoveryTransactions, b.intent.retain ? 7 : 8);
    assert.equal(r.fees.recover, b.intent.retain ? 40000 : 50000);
    assert.match(r.scope, /offline/);
    assert.equal(
      r.operations.filter((op) => op === "prepare").length,
      b.intent.retain ? 1 : 2,
    );
  }
});
test("a valid signed wire pair cannot substitute for missing upload evidence", () => {
  const b = structuredClone(fresh);
  b.recover = [b.recover.at(-1)];
  assert.throws(() => verifyEvidence(b), /incomplete/);
});
test("tampering, cross-vault replay and metadata drift fail closed", () => {
  for (const change of [
    (b) => (b.schema = 2),
    (b) => (b.intent.policy = "vault-v5"),
    (b) => (b.intent.genesis = b.intent.owner),
    (b) => (b.intent.cutoff = "01"),
    (b) => (b.intent.deposit = "1000001"),
    (b) => (b.intent.tokenProgram = b.intent.mint),
    (b) => (b.intent.owner = b.intent.destination),
    (b) => (b.intent.extra = 1),
    (b) => (b.recover[3] = retained.recover[3]),
    (b) => (b.lock[3] = b.lock[2]),
    (b) => b.recover.at(-1).meta.fee++,
    (b) =>
      (b.lock.at(-1).meta.postTokenBalances[0].uiTokenAmount.amount = "101"),
    (b) => (b.recover.at(-1).meta.postTokenBalances[0].owner = b.intent.owner),
    (b) => b.recover.at(-1).meta.postBalances[0]++,
    (b) => b.lock[0].meta.preBalances[1]++,
    (b) => (b.lock[0].meta.err = {}),
    (b) => (b.enroll[0].meta.newField = 1),
    (b) => (b.recover[0].slot = b.lock.at(-1).slot),
    (b) => {
      const w = Buffer.from(b.recover[1].transaction[0], "base64");
      w[4] ^= 1;
      b.recover[1].transaction[0] = w.toString("base64");
    },
  ]) {
    const b = structuredClone(fresh);
    change(b);
    assert.throws(() => verifyEvidence(b));
  }
});
test("proof signature, key and destination are cryptographically bound", () => {
  const i = retained.intent,
    bytes = uploaded(retained.recover);
  expected(i, "recover", bytes);
  const bad = Buffer.from(bytes);
  bad[2000] ^= 1;
  assert.throws(() => expected(i, "recover", bad), /proof/);
  assert.throws(
    () =>
      expected(
        { ...i, destination: fresh.intent.destination },
        "recover",
        bytes,
      ),
    /proof/,
  );
  assert.throws(
    () => expected({ ...i, keyHash: "12".repeat(32) }, "recover", bytes),
    /key/,
  );
  assert.throws(() => expected(i, "lock", bytes), /proof/);
});

function planFor(b, action) {
  const i = b.intent,
    a = admit(i),
    bytes = uploaded(b[action]);
  const proof = sdk.prepareVaultProof(
    action,
    fields(i, action),
    bytes.subarray(0, 1312),
    bytes.subarray(1312),
  );
  const cache = action === "lock" ? a.lockCache : a.claimCache;
  return {
    frame: a.frame,
    relay: a.relay,
    upload: a.upload,
    cache,
    proof,
    retainedCache: action === "lock" && i.retain ? cache : undefined,
    signers: action === "recover" && i.retain ? [] : [{ publicKey: cache }],
    transactions: expected(i, action, bytes),
  };
}
test("validate account order, privilege, destinations, budgets and CPI targets before signing", () => {
  const i = fresh.intent,
    bytes = uploaded(fresh.recover);
  const good = planFor(fresh, "recover");
  assert.equal(validatePlan(i, "recover", good, bytes).length, 8);
  for (const mutate of [
    (p) => p.transactions.pop(),
    (p) => (p.signers.length = 0),
    (p) => (p.relay = pk(i.owner)),
    (p) =>
      (p.transactions[0].instructions[0].programId = SystemProgram.programId),
    (p) => (p.transactions[3].instructions[0].data[10] ^= 1),
    (p) => (p.transactions[6].instructions[0].data[1] ^= 1),
    (p) => (p.transactions[6].instructions[1].data[4] ^= 1),
    (p) => p.transactions[7].instructions[1].keys.reverse(),
    (p) => (p.transactions[7].instructions[1].keys[1].pubkey = pk(i.owner)),
    (p) => (p.transactions[7].instructions[1].keys[2].isSigner = true),
    (p) => (p.transactions[7].instructions[1].keys[3].pubkey = pk(i.mint)),
    (p) => p.transactions[7].instructions.pop(),
    (p) => (p.transactions[7].recentBlockhash = i.owner),
    (p) =>
      p.transactions[0].add(
        SystemProgram.transfer({
          fromPubkey: p.relay,
          toPubkey: pk(i.owner),
          lamports: 1,
        }),
      ),
  ]) {
    const p = planFor(fresh, "recover");
    mutate(p);
    assert.throws(() => validatePlan(i, "recover", p, bytes));
  }
});
test("registration deposit, enrollment keys, resume and retained-cache selection", () => {
  const i = retained.intent,
    a = admit(i);
  const p = { ...a, transactions: expected(i, "enroll"), signers: [] };
  validatePlan(i, "enroll", p);
  p.transactions[0].instructions[0].data[80] ^= 1;
  assert.throws(() => validatePlan(i, "enroll", p));
  const lock = planFor(retained, "lock");
  lock.transactions.splice(0, 3);
  validatePlan(i, "lock", lock, uploaded(retained.lock), 3);
  assert.throws(() =>
    validatePlan(i, "lock", lock, uploaded(retained.lock), 2),
  );
  const claim = planFor(retained, "recover");
  validatePlan(i, "recover", claim, uploaded(retained.recover));
  claim.cache = pk(fresh.intent.lockCache);
  assert.throws(() =>
    validatePlan(i, "recover", claim, uploaded(retained.recover)),
  );
});
test("missing, malformed, obsolete, wrong-recovery-key, wrong-relay and foreign-owned caches", () => {
  const i = retained.intent,
    a = admit(i);
  const cache = {
    owner: pk(PIN.program),
    executable: false,
    lamports: i.cacheRent,
    data: Buffer.concat([
      Buffer.from("QDAYKEY3"),
      a.keyHash,
      a.relay.toBuffer(),
      Buffer.alloc(20544),
    ]),
  };
  checkCache(i, cache);
  for (const value of [
    null,
    { ...cache, executable: true },
    { ...cache, owner: a.frame },
    { ...cache, lamports: 0 },
    { ...cache, data: cache.data.subarray(0, 72) },
  ])
    assert.throws(() => checkCache(i, value));
  for (const pos of [7, 8, 40]) {
    const data = Buffer.from(cache.data);
    data[pos] ^= 1;
    assert.throws(() => checkCache(i, { ...cache, data }));
  }
  assert.throws(() => checkCache({ ...i, keyHash: "ff".repeat(32) }, cache));
  assert.throws(() => checkCache({ ...i, policy: "vault-v5" }, cache));
});
test("stale vault and old approval IDs cannot authorize new actions", async () => {
  const i = retained.intent,
    a = admit(i);
  const current = {
    ...a,
    floors: [a.deposit, 100n, 1n],
    migrated: false,
    recovered: 0n,
    destination: Buffer.alloc(32),
  };
  checkFrame(i, current, "recover");
  for (const delta of [
    { migrated: true },
    { recovered: 100n },
    { floors: [a.deposit, 100n, 0n] },
    { cutoff: 1n },
    { domain: Buffer.alloc(32) },
    { keyHash: Buffer.alloc(32) },
    { state: Buffer.alloc(32) },
  ])
    assert.throws(() => checkFrame(i, { ...current, ...delta }, "recover"));
  const id = intentId(i, "lock");
  await assert.rejects(submit({}, i, "recover", id, {}), /intent mismatch/);
  assert.notEqual(
    id,
    intentId({ ...i, destination: fresh.intent.destination }, "lock"),
  );
  assert.notEqual(id, intentId({ ...i, cutoff: "1" }, "lock"));
});
test("signer returned bytes must match the authorized message", async () => {
  const k = Keypair.generate();
  const tx = () =>
    new Transaction({
      feePayer: k.publicKey,
      recentBlockhash: fresh.intent.mint,
    }).add(
      SystemProgram.transfer({
        fromPubkey: k.publicKey,
        toPubkey: pk(fresh.intent.owner),
        lamports: 1,
      }),
    );
  const ok = await wallet(k).signTransaction(tx());
  assert.ok(ok.verifySignatures());
  const attack = signerGuard({
    publicKey: k.publicKey,
    async signTransaction(t) {
      t.recentBlockhash = retained.intent.mint;
      t.sign(k);
      return t;
    },
  });
  await assert.rejects(attack.signTransaction(tx()), /rewrote/);
  const missing = signerGuard({
    publicKey: k.publicKey,
    async signTransaction(t) {
      return t;
    },
  });
  await assert.rejects(missing.signTransaction(tx()), /invalid signature/);
});
test("classify policy, upload cancellation and explicit refund instructions without dispatch", () => {
  const a = admit(fresh.intent);
  assert.equal(describe(sdk.buildCancel(a)).operation, "cancel_upload");
  assert.equal(
    describe(sdk.buildRelease({ ...a, cache: a.lockCache })).operation,
    "release_cache",
  );
  const bind = sdk.buildBindGuardians({
    ...a,
    payer: a.relay,
    delay: 32n,
    guardians: [1, 2, 3].map((v) => Buffer.alloc(32, v)),
  });
  assert.equal(describe(bind.instruction).operation, "bind_guardians");
  assert.throws(() => describe({ programId: a.tokenProgram }));
});
test("oversized and ambiguous JSON rejected", () => {
  const dir = mkdtempSync(join(tmpdir(), "qorva-qday-"));
  try {
    const file = join(dir, "test.json");
    assert.throws(() => readEvidence(dir));
    const exact = JSON.stringify("x".repeat(262142));
    writeFileSync(file, exact);
    assert.equal(readEvidence(file).length, 262142);
    for (const text of [
      '{"schema":1,"schema":1}',
      "{}\n",
      " ".repeat(262145),
    ]) {
      writeFileSync(file, text);
      assert.throws(() => readEvidence(file));
    }
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test("devnet evidence cannot bypass the SDK verifier with a localnet label", () => {
  for (const localGenesis of [PIN.genesis, null, "", fresh.intent.owner])
    assert.throws(() => verifyEvidence(fresh, { localGenesis }));
  assert.match(verifyEvidence(fresh, { finalizedRead: true }).scope, /offline/);
});
test("recheck expiry after signing and reject unknown validity", async () => {
  const c = { getBlockHeight: async () => 100 };
  await assertFresh(c, { lastValidBlockHeight: 100 });
  for (const lastValidBlockHeight of [99, undefined, NaN, "100", Infinity]) {
    await assert.rejects(assertFresh(c, { lastValidBlockHeight }), /blockhash/);
  }
});

test("published report matches the signed evidence and measured fees", () => {
  const report = JSON.parse(
    readFileSync(
      new URL("../../docs/evidence/m7-devnet.json", import.meta.url),
    ),
  );
  for (const name of ["fresh", "retained"]) {
    const actual = verifyEvidence(fixture(name));
    const published = report.runs[name];
    for (const [key, value] of Object.entries(actual)) {
      if (key !== "scope" && key !== "operations")
        assert.deepEqual(published[key], value, key);
    }
  }
});
test("abandoned upload and prepared rent can only be routed to the bound relay", () => {
  const i = retained.intent,
    a = admit(i);
  const account = (data, lamports) => ({
    owner: pk(PIN.program),
    executable: false,
    lamports,
    data,
  });
  const upload = {
    address: a.upload,
    account: account(
      Buffer.concat([sha("account:Upload").subarray(0, 8), Buffer.alloc(3736)]),
      i.uploadRent,
    ),
  };
  const cache = {
    address: a.lockCache,
    account: account(
      Buffer.concat([
        Buffer.from("QDAYKEY3"),
        a.keyHash,
        a.relay.toBuffer(),
        Buffer.alloc(20544),
      ]),
      i.cacheRent,
    ),
  };
  const refunds = inspectCleanup(i, "lock", a.relay, { upload, cache });
  assert.deepEqual(
    refunds.map((r) => describe(r.instruction).operation),
    ["cancel_upload", "release_cache"],
  );
  assert.equal(
    refunds.reduce((s, r) => s + r.lamports, 0),
    i.cacheRent + i.uploadRent,
  );
  for (const r of refunds) {
    const meta = r.instruction.keys.at(-1);
    assert(meta.isSigner && meta.isWritable && meta.pubkey.equals(a.relay));
  }
  assert.throws(() => inspectCleanup(i, "lock", a.owner, { upload, cache }));
  assert.throws(() =>
    inspectCleanup(i, "lock", a.relay, {
      upload: { ...upload, address: a.token },
    }),
  );
  assert.throws(() =>
    inspectCleanup(i, "lock", a.relay, {
      cache: { ...cache, address: a.token },
    }),
  );
});
test("policy actions have a fixed wire layout and are inspection only", () => {
  const keys = Array(5).fill({});
  const data = Buffer.concat([
    sha("global:key_action").subarray(0, 8),
    Buffer.alloc(33),
  ]);
  const ix = { programId: pk(PIN.program), data, keys };
  for (const [index, label] of [
    "rotate",
    "guardian",
    "veto",
    "accept",
    "exit-vote",
  ].entries()) {
    data[8] = index;
    assert.equal(describe(ix).policyAction, label);
  }
  data[8] = 5;
  assert.throws(() => describe(ix));
  assert.throws(() => describe({ ...ix, keys: [] }));
});


test("submission boundaries recheck deployment after signing", async () => {
  const connection = { rpcEndpoint: "https://api.devnet.solana.com",
    getGenesisHash: async () => "different",
    getBlockHeight: async () => 50 };
  const checkBatch = (index) =>
    beforeBroadcast({ connection }, "expected", { index, lastValidBlockHeight: 200 }, 3);
  await assert.rejects(checkBatch(0), /cluster mismatch/);
  await assert.rejects(checkBatch(2), /cluster mismatch/);
  await assert.rejects(checkBatch(-1), /batch index/);
  await checkBatch(1);
  connection.getBlockHeight = async () => 201;
  await assert.rejects(checkBatch(1), /blockhash/);
});


test("replay both published localnet recovery bundles against recorded results", () => {
  const root = new URL("../../docs/evidence/", import.meta.url);
  const summary = JSON.parse(readFileSync(new URL("m9-localnet.json", root)));
  for (const name of ["fresh", "retained"]) {
    const bundle = readEvidence(new URL(`m9-${name}-evidence.json`, root));
    const recorded = summary.qday[name];
    const actual = verifyEvidence(bundle, { localGenesis: recorded.genesis });
    for (const [field, value] of Object.entries(actual)) {
      // RPC finalization and current-account checks are separate from offline replay.
      if (field !== "scope") assert.deepEqual(value, recorded[field], field);
    }
    assert.throws(() => verifyEvidence(bundle));
  }
});
