import { openSync, fstatSync, readSync, closeSync, constants } from "node:fs";
import * as web3 from "@qdayguy/q-day-continuity/web3";
import { base58, verifyDevnetPair } from "@qdayguy/q-day-continuity/devnet";
import {
  admit,
  check,
  exact,
  expected,
  hex,
  intentId,
  nat,
  PIN,
  TOKEN,
  describe,
} from "./protocol.mjs";

const MAX = 256 * 1024;
export function readEvidence(path) {
  const fd = openSync(path, constants.O_RDONLY | constants.O_NONBLOCK | constants.O_NOFOLLOW);
  let bytes;
  try {
    const stat = fstatSync(fd);
    check(stat.isFile() && stat.size > 0 && stat.size <= MAX, "input bounds");
    const buffer = Buffer.alloc(stat.size + 1);
    let offset = 0;
    while (offset < buffer.length) {
      const n = readSync(fd, buffer, offset, buffer.length - offset, null);
      if (!n) break;
      offset += n;
    }
    check(offset === stat.size, "input changed");
    bytes = buffer.subarray(0, offset);
  } finally {
    closeSync(fd);
  }
  const v = JSON.parse(bytes.toString());
  check(
    bytes.equals(Buffer.from(JSON.stringify(v))),
    "require compact unambiguous JSON",
  );
  return v;
}

// Strip unrelated RPC material before recording finalized transactions.
export function project(r) {
  const tokenRow = ({
    accountIndex,
    mint,
    owner,
    programId,
    uiTokenAmount: { amount, decimals },
  }) => ({
    accountIndex,
    mint,
    owner,
    programId,
    uiTokenAmount: { amount, decimals },
  });
  const {
    slot,
    version,
    transaction,
    meta: {
      err,
      fee,
      preBalances,
      postBalances,
      preTokenBalances,
      postTokenBalances,
    },
  } = r;
  return {
    slot,
    version,
    transaction,
    meta: {
      err,
      fee,
      preBalances,
      postBalances,
      preTokenBalances: preTokenBalances.map(tokenRow),
      postTokenBalances: postTokenBalances.map(tokenRow),
    },
  };
}
function decode(r) {
  exact(r, "slot version transaction meta");
  exact(
    r.meta,
    "err fee preBalances postBalances preTokenBalances postTokenBalances",
  );
  check(
    nat(r.slot) &&
      r.slot > 0 &&
      r.version === "legacy" &&
      r.meta.err === null &&
      Array.isArray(r.transaction) &&
      r.transaction.length === 2 &&
      r.transaction[1] === "base64" &&
      typeof r.transaction[0] === "string" &&
      r.transaction[0].length <= 1644,
    "invalid record",
  );
  const raw = Buffer.from(r.transaction[0], "base64");
  check(
    raw.length <= 1232 && raw.toString("base64") === r.transaction[0],
    "wire encoding",
  );
  const tx = web3.Transaction.from(raw);
  check(tx.verifySignatures() && tx.serialize().equals(raw), "wire signature");
  for (const rows of [r.meta.preTokenBalances, r.meta.postTokenBalances]) {
    check(Array.isArray(rows) && rows.length <= 1, "token row count");
    for (const b of rows) {
      exact(b, "accountIndex mint owner programId uiTokenAmount");
      exact(b.uiTokenAmount, "amount decimals");
    }
  }
  return tx;
}
export function signature(record) {
  return base58(decode(record).signature);
}
export function identifiers(bundle) {
  return Object.fromEntries(
    ["enroll", "lock", "recover"].map((k) => [k, bundle[k].map(signature)]),
  );
}

function checkBalances(i, action, a, tx, r, index, last) {
  const m = tx.compileMessage(),
    keys = m.accountKeys.map(String);
  const {
    fee,
    preBalances,
    postBalances,
    preTokenBalances,
    postTokenBalances,
  } = r.meta;
  check(fee === 5000 * tx.signatures.length, "unsupported fee");
  for (const balances of [preBalances, postBalances]) {
    check(
      Array.isArray(balances) &&
        balances.length === keys.length &&
        balances.every(nat),
      "invalid SOL balances",
    );
  }
  const changes = new Map([[i.relay, -fee]]);
  const move = (from, to, n) => {
    check(
      keys.includes(String(from)) && keys.includes(String(to)),
      "missing SOL role",
    );
    changes.set(String(from), (changes.get(String(from)) ?? 0) - n);
    changes.set(String(to), (changes.get(String(to)) ?? 0) + n);
  };
  const balance = (key, before, after) => {
    const x = keys.indexOf(String(key));
    check(
      x >= 0 && preBalances[x] === before && postBalances[x] === after,
      "rent lifecycle",
    );
  };
  const lock = action === "lock",
    deposit = Number(i.deposit);
  const cache = lock ? i.lockCache : i.claimCache;
  if (action === "enroll") {
    move(i.relay, a.frame, i.frameRent);
    balance(a.frame, 0, i.frameRent);
  } else if (index === 0) {
    move(i.relay, a.upload, i.uploadRent);
    balance(a.upload, 0, i.uploadRent);
  } else if (last) {
    move(a.upload, i.relay, i.uploadRent);
    balance(a.upload, i.uploadRent, 0);
    const release = !lock || !i.retain;
    if (release) move(cache, i.relay, i.cacheRent);
    balance(cache, i.cacheRent, release ? 0 : i.cacheRent);
    if (lock) move(i.owner, a.frame, deposit);
    else move(a.frame, i.destination, deposit);
    balance(
      a.frame,
      i.frameRent + (lock ? 0 : deposit),
      i.frameRent + (lock ? deposit : 0),
    );
  } else if (index === 6) {
    move(i.relay, cache, i.cacheRent);
    balance(cache, 0, i.cacheRent);
  }
  keys.forEach((key, n) =>
    check(
      postBalances[n] - preBalances[n] === (changes.get(key) ?? 0),
      "unexpected SOL movement",
    ),
  );
  // Registration only reads the account and omits the token program.
  // Agave emits token balance rows on the actual lock and claim.
  const tokenIndex =
    action === "enroll" && !preTokenBalances.length && !postTokenBalances.length
      ? -1
      : keys.indexOf(i.token);
  for (const [rows, after] of [
    [preTokenBalances, false],
    [postTokenBalances, true],
  ]) {
    if (tokenIndex < 0) {
      check(!rows.length, "unexpected token row");
      continue;
    }
    const b = rows[0];
    const owner =
      action === "enroll"
        ? i.owner
        : lock
          ? after
            ? String(a.frame)
            : i.owner
          : after
            ? i.destination
            : String(a.frame);
    check(
      b?.accountIndex === tokenIndex &&
        b.owner === owner &&
        b.programId === TOKEN &&
        b.mint === i.mint &&
        b.uiTokenAmount.amount === i.rawAmount &&
        b.uiTokenAmount.decimals === 0,
      "token continuity",
    );
  }
}

// Evidence scope is deliberately narrow. No guardian changes, extensions,
// early exit, unsponsored transactions or arbitrary supplemental instructions.
export function verifyEvidence(bundle, { localGenesis } = {}) {
  exact(bundle, "schema intent enroll lock recover");
  const i = bundle.intent,
    a = admit(i);
  check(
    localGenesis === undefined ||
      (typeof localGenesis === "string" && localGenesis !== PIN.genesis),
    "invalid local genesis",
  );
  check(
    bundle.schema === 1 && i.genesis === (localGenesis ?? PIN.genesis),
    "wrong cluster or evidence version",
  );
  const ids = {},
    fees = {},
    seen = new Set(),
    operations = [];
  let previous = 0;
  for (const action of ["enroll", "lock", "recover"]) {
    const rows = bundle[action];
    const count =
      action === "enroll" ? 1 : action === "recover" && i.retain ? 7 : 8;
    check(Array.isArray(rows) && rows.length === count, "incomplete workflow");
    const txs = rows.map(decode);
    const bytes =
      action === "enroll"
        ? undefined
        : Buffer.concat(
            txs.slice(1, 6).map((tx) => tx.instructions[0].data.subarray(14)),
          );
    const batches = expected(i, action, bytes);
    fees[action] = 0;
    ids[action] = txs.map((tx, index) => {
      const r = rows[index],
        id = base58(tx.signature);
      check(
        !seen.has(id) && r.slot >= previous,
        "duplicate or unordered transaction",
      );
      seen.add(id);
      previous = r.slot;
      check(
        action === "recover"
          ? BigInt(r.slot) > a.cutoff
          : BigInt(r.slot) < a.cutoff,
        "cutoff violation",
      );
      const template = batches[index];
      template.feePayer = a.relay;
      template.recentBlockhash = tx.recentBlockhash;
      check(
        tx.serializeMessage().equals(template.serializeMessage()),
        "signed message outside intent",
      );
      if (action === "recover")
        check(
          !tx.compileMessage().accountKeys.some((k) => k.equals(a.owner)),
          "owner in recovery",
        );
      checkBalances(i, action, a, tx, r, index, index === count - 1);
      for (const ix of tx.instructions)
        if (String(ix.programId) === PIN.program)
          operations.push(describe(ix).operation);
      fees[action] += r.meta.fee;
      return id;
    });
  }
  const lock = bundle.lock.at(-1),
    claim = bundle.recover.at(-1);
  const pair = { lock: ids.lock.at(-1), claim: ids.recover.at(-1) };
  // The SDK's verifier is devnet-specific. Never relabel a local ledger.
  if (!localGenesis)
    verifyDevnetPair(web3, pair, { genesis: i.genesis, lock, claim });
  return {
    schema: 1,
    network: localGenesis ? "localnet" : "devnet",
    genesis: i.genesis,
    program: PIN.program,
    sdk: PIN.sdk,
    profile: "classic SPL, delayed v4 recovery",
    evidenceSha256: hex(JSON.stringify(bundle)),
    intentIds: Object.fromEntries(
      Object.keys(ids).map((k) => [k, intentId(i, k)]),
    ),
    ids,
    operations,
    owner: i.owner,
    relay: i.relay,
    destination: i.destination,
    frame: String(a.frame),
    mint: i.mint,
    token: i.token,
    rawAmount: i.rawAmount,
    lamports: i.deposit,
    lockSlot: lock.slot,
    cutoff: i.cutoff,
    claimSlot: claim.slot,
    originalInRecovery: false,
    claimSigners: [i.relay, i.destination],
    keyHash: i.keyHash,
    proof:
      "ML-DSA-44 lock and claim signatures verified against signed upload chunks",
    retained: i.retain,
    cacheRefundLamports: i.cacheRent,
    uploadRefundLamports: i.uploadRent,
    fees,
    recoveryTransactions: ids.recover.length,
    scope:
      "offline signed messages verified, execution metadata, cluster provenance and freshness unconfirmed",
  };
}
