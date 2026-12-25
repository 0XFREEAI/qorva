import { setTimeout as wait } from "node:timers/promises";
import { Connection } from "@qdayguy/q-day-continuity/web3";
import { decodeVaultFrame } from "@qdayguy/q-day-continuity/client";
import { admit, check, checkFrame, hex, PIN, pk, TOKEN } from "./protocol.mjs";
import { project, verifyEvidence, signature } from "./evidence.mjs";

export const DEVNET = "https://api.devnet.solana.com";
export const LOCAL = "http://127.0.0.1:18897";
export function connect(local = false) {
  const endpoint = local ? LOCAL : DEVNET;
  let next = 0;
  const request = async (url, options) => {
    check(
      String(url) === endpoint || String(url) === endpoint + "/",
      "endpoint mismatch",
    );
    for (let retry = 0; ; retry++) {
      const start = Math.max(Date.now(), next);
      next = start + (local ? 15 : 425);
      await wait(Math.max(0, start - Date.now()));
      const res = await fetch(endpoint, {
        ...options,
        redirect: "error",
        signal: AbortSignal.timeout(20000),
      });
      if (res.status !== 429 || retry >= 5) return res;
      await res.body?.cancel();
      await wait(4000 * (retry + 1));
    }
  };
  const connection = new Connection(endpoint, {
    commitment: "confirmed",
    disableRetryOnRateLimit: true,
    fetch: request,
  });
  const rpc = async (method, params) => {
    const r = await request(endpoint, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
    });
    check(r.ok, "RPC HTTP " + r.status);
    const b = await r.json();
    check(
      b.id === 1 && b.jsonrpc === "2.0" && !b.error,
      "RPC " + method + ": " + JSON.stringify(b.error),
    );
    return b.result;
  };
  // Poll signed transaction IDs. Reconcile an expired or uncertain write rather than rebuilding it.
  connection.confirmTransaction = async (
    { signature, lastValidBlockHeight },
    commitment = "confirmed",
  ) => {
    for (let n = 0; n < 100; n++) {
      const response = await connection.getSignatureStatuses([signature]);
      const status = response.value[0];
      if (
        status?.err ||
        status?.confirmationStatus === "finalized" ||
        (commitment === "confirmed" &&
          status?.confirmationStatus === "confirmed")
      )
        return { context: response.context, value: { err: status.err } };
      if (n % 8 === 7)
        check(
          (await connection.getBlockHeight()) <= lastValidBlockHeight,
          "expired: reconcile " + signature,
        );
      await wait(local ? 120 : 550);
    }
    throw Error("confirmation unknown: reconcile " + signature);
  };
  return { connection, rpc, local };
}

export async function deployment({ connection, local }) {
  check(connection.rpcEndpoint === (local ? LOCAL : DEVNET), "RPC pin");
  const genesis = await connection.getGenesisHash();
  check(
    local ? genesis !== PIN.genesis : genesis === PIN.genesis,
    "cluster mismatch",
  );
  const [program, data] = await connection.getMultipleAccountsInfo(
    [pk(PIN.program), pk(PIN.programData)],
    "finalized",
  );
  check(
    program?.executable &&
      String(program.owner) === PIN.loader &&
      program.data.length === 36 &&
      program.data.readUInt32LE() === 2 &&
      program.data.subarray(4).equals(pk(PIN.programData).toBuffer()),
    "program link",
  );
  check(
    data &&
      !data.executable &&
      String(data.owner) === PIN.loader &&
      data.data.readUInt32LE() === 3 &&
      data.data[12] === 1 &&
      hex(data.data.subarray(45)) === PIN.elf,
    "deployed ELF mismatch",
  );
  const authority = String(pk(data.data.subarray(13, 45)));
  const slot = Number(data.data.readBigUInt64LE(4));
  check(
    local
      ? slot === 0 && authority === "11111111111111111111111111111111"
      : slot === PIN.slot && authority === PIN.authority,
    "deployment changed",
  );
  return { genesis, authority, slot, elf: PIN.elf };
}

export async function finalized(net, i, ids, onRecords) {
  const a = admit(i),
    { connection: c, rpc, local } = net;
  const pinned = await deployment(net);
  check(pinned.genesis === i.genesis, "wrong cluster");
  const bundle = { schema: 1, intent: i };
  for (const stage of ["enroll", "lock", "recover"]) {
    bundle[stage] = [];
    for (const id of ids[stage]) {
      let r;
      for (let n = 0; n < 30 && !r; n++) {
        if (n) await wait(900);
        r = await rpc("getTransaction", [
          id,
          {
            encoding: "base64",
            commitment: "finalized",
            maxSupportedTransactionVersion: 0,
          },
        ]);
      }
      check(r, "finalized transaction unavailable " + id);
      const record = project(r);
      check(signature(record) === id, "RPC signature mismatch");
      bundle[stage].push(record);
    }
  }
  onRecords?.(structuredClone(bundle));
  const report = verifyEvidence(bundle, {
    localGenesis: local ? i.genesis : undefined,
  });
  const keys = [
    a.frame,
    a.token,
    a.upload,
    a.policy,
    a.lockCache,
    ...(i.retain ? [] : [a.claimCache]),
  ];
  const {
    context,
    value: [frame, token, ...closed],
  } = await c.getMultipleAccountsInfoAndContext(keys, {
    commitment: "finalized",
    minContextSlot: report.claimSlot,
  });
  check(
    closed.every((x) => x === null),
    "uncleared upload, cache or unexpected policy",
  );
  check(
    frame && !frame.executable && frame.lamports === i.frameRent,
    "frame rent",
  );
  const record = decodeVaultFrame(frame);
  checkFrame(i, record, "done");
  check(record.recovered === BigInt(report.claimSlot), "claim slot mismatch");
  check(
    token &&
      !token.executable &&
      String(token.owner) === TOKEN &&
      token.data.length === 165 &&
      token.data[108] === 1 &&
      token.data.subarray(0, 32).equals(a.mint.toBuffer()) &&
      token.data.subarray(32, 64).equals(a.destination.toBuffer()) &&
      token.data.readBigUInt64LE(64) === BigInt(i.rawAmount) &&
      [72, 109, 129].every((n) => token.data.readUInt32LE(n) === 0),
    "final token state",
  );
  return {
    bundle,
    report: {
      ...report,
      scope: "finalized RPC read, execution metadata trusted",
      deployment: pinned,
      checkedSlot: context.slot,
      cacheAndUploadClosed: true,
      policy: "absent",
    },
  };
}
