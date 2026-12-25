// Host-only Q-Day vault v4 adapter. No secret values in the intent schema.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import * as sdk from "@qdayguy/q-day-continuity";
import {
  ComputeBudgetProgram,
  PublicKey,
  SystemProgram,
  Transaction,
} from "@qdayguy/q-day-continuity/web3";

export const PIN = Object.freeze({
  sdk: "0.3.0-rc.6",
  commit: "7f9cbf836b286356b016ff4265e5b28bc7d914ed",
  integrity:
    "sha512-MdjHB3vDmCOrf1aLP1L7Egx/s1oKJigu/zFsQ94SgzakJ54Weu/3rSckdbalhU28AllW2ep5AKDWvGQbL2NJag==",
  program: "8TBPZA3Fn7vyUtJHVKmPDBf4fh1vY8cXQwzNyeB4tGmn",
  genesis: "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG",
  loader: "BPFLoaderUpgradeab1e11111111111111111111111",
  programData: "7W5yZ7YewEyAKdB91oKFET6sLDeDbikVbm3iXZYKraSz",
  authority: "CQYrURTqHir88aEYYueKvd8iiEyz41nyrdAW6pYrSAi7",
  slot: 536343229,
  elf: "07651cb58a19a4d36e6a6a9e78ecc27eca2b86941b8e4911e867bc52058f192b",
});
export function check(value, error) {
  if (!value) throw Error(error);
}
export const sha = (...parts) => {
  const h = createHash("sha256");
  for (const p of parts) h.update(p);
  return h.digest();
};
export const hex = (...parts) => sha(...parts).toString("hex");
export const pk = (s) => new PublicKey(s);
export const le = (n) => {
  const b = Buffer.alloc(8);
  b.writeBigUInt64LE(BigInt(n));
  return b;
};
export const nat = (n) => Number.isSafeInteger(n) && n >= 0;
export function exact(o, fields) {
  check(
    o &&
      Object.getPrototypeOf(o) === Object.prototype &&
      Object.keys(o).sort().join(" ") === fields.split(" ").sort().join(" ") &&
      fields.split(" ").every((k) => Object.hasOwn(o, k)),
    "unexpected schema",
  );
}
const pinned = JSON.parse(
  readFileSync(new URL("./package-lock.json", import.meta.url)),
).packages["node_modules/@qdayguy/q-day-continuity"];
check(
  pinned.version === PIN.sdk &&
    pinned.integrity === PIN.integrity &&
    String(sdk.DEVNET_PROGRAM_ID) === PIN.program &&
    sdk.DEVNET_GENESIS_HASH === PIN.genesis,
  "SDK identity",
);
export const TOKEN = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const address = (s) => {
  check(
    typeof s === "string" && s.length <= 44 && String(pk(s)) === s,
    "invalid address",
  );
  return pk(s);
};
export function admit(i) {
  exact(
    i,
    "schema genesis program policy tokenProgram owner relay destination token mint rawAmount deposit cutoff keyHash retain lockCache claimCache frameRent uploadRent cacheRent",
  );
  check(
    i.schema === 1 &&
      i.policy === "vault-v4/no-guardians" &&
      i.program === PIN.program &&
      i.tokenProgram === TOKEN,
    "unsupported profile",
  );
  address(i.genesis);
  check(
    typeof i.keyHash === "string" &&
      /^[a-f0-9]{64}$/.test(i.keyHash) &&
      !/^0+$/.test(i.keyHash),
    "key hash",
  );
  for (const k of ["rawAmount", "deposit", "cutoff"])
    check(
      typeof i[k] === "string" &&
        /^[1-9][0-9]{0,19}$/.test(i[k]) &&
        BigInt(i[k]) < 2n ** 64n,
      "invalid amount",
    );
  check(BigInt(i.deposit) <= 10000000n, "deposit exceeds test profile");
  for (const k of ["frameRent", "uploadRent", "cacheRent"])
    check(nat(i[k]) && i[k] > 0 && i[k] <= 160000000, "rent bounds");
  const { owner, relay, destination, token, mint, lockCache, claimCache } =
    Object.fromEntries(
      [
        "owner",
        "relay",
        "destination",
        "token",
        "mint",
        "lockCache",
        "claimCache",
      ].map((k) => [k, address(i[k])]),
    );
  check(
    typeof i.retain === "boolean" && i.retain === lockCache.equals(claimCache),
    "cache selection",
  );
  const roles = [
    owner,
    relay,
    destination,
    token,
    mint,
    lockCache,
    ...(i.retain ? [] : [claimCache]),
  ];
  check(
    new Set(roles.map(String)).size === roles.length &&
      roles.every(
        (k) =>
          PublicKey.isOnCurve(k.toBytes()) &&
          !k.equals(SystemProgram.programId),
      ),
    "role alias or invalid identity",
  );
  const { frame, upload, policy } = sdk.deriveVaultAddresses({
    owner,
    token,
    relay,
  });
  const state = sha(
    "qday/vault/assets/v4",
    token.toBuffer(),
    pk(TOKEN).toBuffer(),
    mint.toBuffer(),
    le(i.rawAmount),
    le(i.deposit),
  );
  return {
    owner,
    relay,
    destination,
    token,
    mint,
    lockCache,
    claimCache,
    frame,
    upload,
    policy,
    tokenProgram: pk(TOKEN),
    cutoff: BigInt(i.cutoff),
    keyHash: Buffer.from(i.keyHash, "hex"),
    domain: sha(i.genesis),
    deposit: BigInt(i.deposit),
    state,
  };
}

export function intentId(i, action) {
  admit(i);
  check(["enroll", "lock", "recover"].includes(action), "operation");
  return hex(
    "qorva/qday/1",
    PIN.elf,
    PIN.integrity,
    action,
    JSON.stringify(i, Object.keys(i).sort()),
  );
}
export function fields(i, action) {
  const a = admit(i);
  return {
    program: pk(PIN.program).toBuffer(),
    frame: a.frame.toBuffer(),
    owner: a.owner.toBuffer(),
    domain: a.domain,
    cutoff: a.cutoff,
    keyHash: a.keyHash,
    state: a.state,
    destination:
      action === "lock" ? Buffer.alloc(32) : a.destination.toBuffer(),
  };
}

export function checkCache(i, account) {
  const a = admit(i);
  check(
    account &&
      account.executable === false &&
      String(account.owner) === PIN.program &&
      account.lamports === i.cacheRent &&
      Buffer.isBuffer(account.data) &&
      account.data.length === 20616 &&
      account.data
        .subarray(0, 72)
        .equals(
          Buffer.concat([
            Buffer.from("QDAYKEY3"),
            a.keyHash,
            a.relay.toBuffer(),
          ]),
        ),
    "prepared cache unavailable or invalid",
  );
}
export function checkFrame(i, record, stage) {
  const a = admit(i);
  check(
    record.owner.equals(a.owner) &&
      record.keyHash.equals(a.keyHash) &&
      record.domain.equals(a.domain) &&
      record.state.equals(a.state) &&
      record.cutoff === a.cutoff &&
      record.floors[0] === a.deposit &&
      record.floors[1] === BigInt(i.rawAmount) &&
      record.floors[2] === (stage === "lock" ? 0n : 1n),
    "vault binding or phase",
  );
  const done = stage === "done";
  check(
    ["lock", "recover", "done"].includes(stage) &&
      record.migrated === done &&
      (done ? record.recovered > a.cutoff : record.recovered === 0n) &&
      record.destination.equals(
        done ? sha(a.destination.toBuffer()) : Buffer.alloc(32),
      ),
    "stale vault",
  );
}

const batch = (...ix) => new Transaction().add(...ix);
const budget = (units) => ComputeBudgetProgram.setComputeUnitLimit({ units });
// Reconstruct an allowed instruction sequence from the admitted inputs.
// Plan-supplied addresses, signers and instructions are never the source of policy.
export function expected(i, action, bytes) {
  const a = admit(i);
  if (action === "enroll")
    return [batch(sdk.buildRegister({ ...a, payer: a.relay }).instruction)];
  check(
    ["lock", "recover"].includes(action) &&
      Buffer.isBuffer(bytes) &&
      bytes.length === 3732,
    "proof size",
  );
  const { chunks } = sdk.prepareVaultProof(
    action,
    fields(i, action),
    bytes.subarray(0, 1312),
    bytes.subarray(1312),
  );
  const lock = action === "lock",
    cache = lock ? a.lockCache : a.claimCache;
  const txs = [
    batch(sdk.buildBeginUpload(a).instruction),
    ...chunks.map(({ offset, bytes }) =>
      batch(sdk.buildAppend({ ...a, offset, chunk: bytes })),
    ),
  ];
  if (lock || !i.retain)
    txs.push(
      batch(
        budget(1350000),
        SystemProgram.createAccount({
          fromPubkey: a.relay,
          newAccountPubkey: cache,
          lamports: i.cacheRent,
          space: 20616,
          programId: pk(PIN.program),
        }),
        sdk.buildPrepare({ ...a, cache }),
      ),
    );
  const last = batch(
    budget(500000),
    lock ? sdk.buildLock({ ...a, cache }) : sdk.buildRecover({ ...a, cache }),
  );
  if (!lock || !i.retain) last.add(sdk.buildRelease({ cache, relay: a.relay }));
  return [...txs, last];
}
export function instructionShape(tx) {
  return JSON.stringify(
    tx.instructions.map((ix) => [
      String(ix.programId),
      Buffer.from(ix.data).toString("hex"),
      ix.keys.map((k) => [String(k.pubkey), k.isSigner, k.isWritable]),
    ]),
  );
}
export function validatePlan(i, action, plan, bytes, start = 0) {
  const a = admit(i),
    all = expected(i, action, bytes);
  check(
    start === 0 || (action === "lock" && start === 3),
    "unsupported resume boundary",
  );
  const allowed = all.slice(start);
  check(
    plan.frame.equals(a.frame) &&
      plan.relay.equals(a.relay) &&
      plan.transactions.length === allowed.length,
    "plan binding",
  );
  if (action !== "enroll") {
    const cache = action === "lock" ? a.lockCache : a.claimCache;
    const reuse = action === "recover" && i.retain;
    check(
      plan.upload.equals(a.upload) &&
        plan.cache.equals(cache) &&
        String(plan.retainedCache) ===
          String(action === "lock" && i.retain ? cache : undefined),
      "cache binding",
    );
    check(
      plan.signers.length === (reuse ? 0 : 1) &&
        (reuse || plan.signers[0].publicKey.equals(cache)),
      "cache signer",
    );
    check(
      Buffer.concat(plan.proof.chunks.map((c) => c.bytes)).equals(bytes) &&
        Buffer.from(plan.proof.message).equals(
          sdk.vaultMessage(action, fields(i, action)),
        ),
      "proof changed",
    );
  } else check(plan.signers.length === 0, "enrollment signers");
  for (const [n, t] of plan.transactions.entries()) {
    check(
      !t.feePayer &&
        !t.recentBlockhash &&
        !t.nonceInfo &&
        !t.signatures.length &&
        instructionShape(t) === instructionShape(allowed[n]),
      "transaction outside intent",
    );
  }
  return allowed;
}

export const describe = (ix) => {
  check(String(ix.programId) === PIN.program, "foreign program");
  const names = [
    "register_vault",
    "begin_upload",
    "append",
    "prepare",
    "lock_vault",
    "recover_vault",
    "release_cache",
    "cancel_upload",
    "bind_guardians",
    "key_action",
  ];
  const operation = names.find((name) =>
    sha("global:" + name)
      .subarray(0, 8)
      .equals(ix.data.subarray(0, 8)),
  );
  check(operation, "unknown Q-Day operation");
  const size = {
    register_vault: [6, 88],
    begin_upload: [4, 8],
    append: [3, ix.data.length],
    prepare: [4, 8],
    lock_vault: [8, 8],
    recover_vault: [7, 8],
    release_cache: [2, 8],
    cancel_upload: [3, 8],
    bind_guardians: [6, 112],
    key_action: [5, 41],
  }[operation];
  check(
    ix.data.length === size[1] &&
      (ix.keys.length === size[0] ||
        (operation === "recover_vault" && ix.keys.length === 8)),
    "instruction layout",
  );
  if (operation === "append") {
    const count = ix.data.length - 14;
    check(
      count > 0 &&
        count <= 800 &&
        ix.data.readUInt32LE(10) === count &&
        ix.data.readUInt16LE(8) + count <= 3732,
      "append layout",
    );
  }
  const labels = ["rotate", "guardian", "veto", "accept", "exit-vote"];
  if (operation === "key_action")
    check(ix.data.length === 41 && ix.data[8] < labels.length, "policy action");
  return {
    operation,
    policyAction:
      operation === "key_action"
        ? labels[ix.data[8]]
        : operation === "recover_vault" && ix.keys.length === 8
          ? "exit"
          : null,
  };
};

// Read-only reconciliation. A refund is a separate operator decision.
// Never include cleanup of an abandoned attempt in a new recovery plan.
export function inspectCleanup(i, action, relay, { upload, cache }) {
  const a = admit(i);
  check(
    ["lock", "recover"].includes(action) && a.relay.equals(relay),
    "refund role",
  );
  const refunds = [];
  if (upload) {
    const u = upload.account;
    check(
      a.upload.equals(upload.address) &&
        u &&
        !u.executable &&
        String(u.owner) === PIN.program &&
        u.lamports === i.uploadRent &&
        u.data.length === 3744 &&
        u.data.subarray(0, 8).equals(sha("account:Upload").subarray(0, 8)) &&
        u.data.readUInt32LE(8) <= 3732,
      "upload mismatch",
    );
    refunds.push({
      instruction: sdk.buildCancel(a),
      lamports: i.uploadRent,
      recipient: i.relay,
    });
  }
  if (cache) {
    const address = action === "lock" ? a.lockCache : a.claimCache;
    check(address.equals(cache.address), "cache address");
    checkCache(i, cache.account);
    refunds.push({
      instruction: sdk.buildRelease({ cache: address, relay: a.relay }),
      lamports: i.cacheRent,
      recipient: i.relay,
    });
  }
  return refunds;
}
