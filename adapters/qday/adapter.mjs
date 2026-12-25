import * as sdk from "@qdayguy/q-day-continuity";
import { Transaction } from "@qdayguy/q-day-continuity/web3";
import {
  admit,
  check,
  checkCache,
  checkFrame,
  expected,
  fields,
  hex,
  intentId,
  sha,
  nat,
  PIN,
  validatePlan,
} from "./protocol.mjs";
import { deployment } from "./network.mjs";

export function signerGuard(signer) {
  return {
    publicKey: signer.publicKey,
    async signTransaction(tx) {
      const before = Buffer.from(tx.serializeMessage());
      const result = await signer.signTransaction(tx);
      check(
        before.equals(result.serializeMessage()),
        "signer rewrote transaction",
      );
      check(
        result.signatures.some(
          (s) => s.publicKey.equals(signer.publicKey) && s.signature,
        ) && result.verifySignatures(false),
        "missing or invalid signature",
      );
      return result;
    },
  };
}
export function wallet(key) {
  return signerGuard({
    publicKey: key.publicKey,
    async signTransaction(tx) {
      tx.partialSign(key);
      return tx;
    },
  });
}
export async function status(net, i, action) {
  const a = admit(i),
    c = net.connection;
  const {
    context,
    value: [f, t, m, p, u, cache],
  } = await c.getMultipleAccountsInfoAndContext(
    [
      a.frame,
      a.token,
      a.mint,
      a.policy,
      a.upload,
      action === "lock" ? a.lockCache : a.claimCache,
    ],
    "confirmed",
  );
  check(!p, "unsupported guardian policy");
  check(
    action === "recover"
      ? BigInt(context.slot) > a.cutoff
      : BigInt(context.slot) < a.cutoff,
    "wrong cutoff phase",
  );
  check(
    t &&
      !t.executable &&
      t.owner.equals(a.tokenProgram) &&
      t.data.length === 165 &&
      t.data[108] === 1 &&
      [72, 109, 129].every((n) => t.data.readUInt32LE(n) === 0) &&
      t.data.readBigUInt64LE(64) === BigInt(i.rawAmount) &&
      t.data.subarray(0, 32).equals(a.mint.toBuffer()) &&
      t.data
        .subarray(32, 64)
        .equals((action === "recover" ? a.frame : a.owner).toBuffer()),
    "token drift",
  );
  check(
    m &&
      !m.executable &&
      m.owner.equals(a.tokenProgram) &&
      m.data.length === 82 &&
      m.data[44] === 0 &&
      m.data[45] === 1 &&
      m.data.readUInt32LE(0) === 0 &&
      m.data.readUInt32LE(46) === 0,
    "mint policy",
  );
  if (action === "enroll") check(!f && !u && !cache, "vault exists");
  else {
    check(
      f &&
        !f.executable &&
        f.lamports ===
          i.frameRent + (action === "recover" ? Number(i.deposit) : 0),
      "vault rent",
    );
    checkFrame(i, sdk.decodeVaultFrame(f), action);
  }
  if (action === "recover" && i.retain) checkCache(i, cache);
  else check(cache === null, "unexpected cache");
  return u;
}

export async function prepare(
  net,
  i,
  action,
  { proof, cacheSigner, start = 0 } = {},
) {
  const a = admit(i);
  const chain = await deployment(net);
  check(chain.genesis === i.genesis, "wrong genesis");
  const u = await status(net, i, action);
  const base = { ...a, connection: net.connection };
  if (start === 3) {
    check(
      action === "lock" &&
        u &&
        !u.executable &&
        String(u.owner) === PIN.program &&
        u.data.length === 3744 &&
        u.lamports === i.uploadRent &&
        u.data.subarray(0, 8).equals(sha("account:Upload").subarray(0, 8)) &&
        u.data.readUInt32LE(8) === 1600 &&
        u.data.subarray(12, 1612).equals(proof.subarray(0, 1600)),
      "unexpected upload prefix",
    );
  } else check(start === 0 && !u, "existing proof requires reconciliation");
  const allowed = expected(i, action, proof).slice(start);
  const extra =
    action === "enroll" || (action === "recover" && i.retain)
      ? []
      : [cacheSigner];
  if (net.local) {
    // The SDK high-level planner only admits devnet. Use the low-level
    // builders with a distinct domain on the actual local ledger.
    return {
      transactions: allowed,
      signers: extra,
      frame: a.frame,
      relay: a.relay,
    };
  }
  let plan;
  if (action === "enroll") plan = await sdk.createEnrollmentPlan(base);
  else {
    const args = {
      ...base,
      recoveryPublicKey: proof.subarray(0, 1312),
      recoverySignature: proof.subarray(1312),
      cacheSigner,
    };
    plan =
      action === "lock"
        ? await sdk.createLockPlan({ ...args, retainCache: i.retain })
        : await sdk.createRecoveryPlan({
            ...args,
            preparedCache: i.retain ? a.claimCache : undefined,
          });
  }
  const transactions = validatePlan(i, action, plan, proof, start);
  return { transactions, signers: extra, frame: a.frame, relay: a.relay };
}

export function makeProof(i, action, publicKey, sign) {
  const f = fields(i, action);
  check(hex(publicKey) === i.keyHash, "wrong key");
  const bytes = Buffer.concat([publicKey, sign(sdk.vaultMessage(action, f))]);
  expected(i, action, bytes);
  return bytes;
}

// Caller supplies an approved semantic ID. All transaction instructions
// are reconstructed after admission, never forwarded from a signer callback.
export async function submit(net, i, action, approved, options) {
  i = Object.freeze({ ...i });
  check(approved === intentId(i, action), "intent mismatch");
  const {
    start = 0,
    stop,
    relay,
    participant,
    onProgress,
    proof,
    cacheSigner,
  } = options;
  const a = admit(i);
  check(
    relay.publicKey.equals(a.relay) &&
      participant.publicKey.equals(
        action === "recover" ? a.destination : a.owner,
      ),
    "wrong signing roles",
  );
  const material = proof && Buffer.from(proof);
  const plan = await prepare(net, i, action, {
    proof: material,
    cacheSigner,
    start,
  });
  if (stop !== undefined) {
    check(start === 0 && stop === 3 && action === "lock", "invalid stop");
    plan.transactions = plan.transactions.slice(0, stop);
  }
  if (plan.signers.length)
    check(
      plan.signers[0].publicKey.equals(
        action === "lock" ? a.lockCache : a.claimCache,
      ),
      "wrong cache signer",
    );
  return send(net, plan, relay, participant, onProgress, i.genesis);
}

export async function assertFresh(c, { lastValidBlockHeight }) {
  const height = await c.getBlockHeight("confirmed");
  check(
    nat(height) && nat(lastValidBlockHeight) && height <= lastValidBlockHeight,
    "blockhash expired or missing",
  );
}

// A signer may wait across an upgrade or cluster reset. Recheck before
// the first packet and the final commit, including a resumed partial plan.
export async function beforeBroadcast(net, genesis, event, count) {
  check(Number.isSafeInteger(event.index) && event.index >= 0 && event.index < count, "batch index");
  if (event.index === 0 || event.index === count - 1) {
    const current = await deployment(net);
    check(current.genesis === genesis, "wrong genesis");
  }
  await assertFresh(net.connection, event);
}

async function send(net, plan, relay, participant, onProgress, genesis) {
  const c = net.connection;
  if (!net.local) {
    return sdk.sendPlan({
      connection: c,
      plan,
      wallet: signerGuard(relay),
      signers: [signerGuard(participant)],
      onProgress: async (event) => {
        await onProgress?.({ ...event });
        if (event.status === "signed")
          await beforeBroadcast(net, genesis, event, plan.transactions.length);
      },
    });
  }
  const ids = [];
  for (const batch of plan.transactions) {
    const latest = await c.getLatestBlockhash();
    let t = new Transaction({ feePayer: plan.relay, ...latest }).add(
      ...batch.instructions,
    );
    for (const key of [...plan.signers, participant, relay]) {
      if (
        !key.publicKey.equals(plan.relay) &&
        !batch.instructions.some((ix) =>
          ix.keys.some((m) => m.isSigner && m.pubkey.equals(key.publicKey)),
        )
      )
        continue;
      if (key.signTransaction) t = await signerGuard(key).signTransaction(t);
      else t.partialSign(key);
    }
    await beforeBroadcast(net, genesis, { ...latest, index: ids.length }, plan.transactions.length);
    const signature = await c.sendRawTransaction(t.serialize(), {
      preflightCommitment: "confirmed",
    });
    const r = await c.confirmTransaction({ signature, ...latest });
    check(!r.value.err, "local submit failed");
    ids.push(signature);
    await onProgress?.({ signature, status: "confirmed" });
  }
  return ids;
}
