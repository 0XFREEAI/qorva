import {
  AccountRole,
  getBase64Decoder,
  getBase64Encoder,
  getBase58Decoder,
  createTransactionMessage,
  setTransactionMessageFeePayer,
  setTransactionMessageLifetimeUsingBlockhash,
  appendTransactionMessageInstructions,
  compileTransaction,
  getTransactionEncoder,
  getCompiledTransactionMessageDecoder,
  getCompiledTransactionMessageEncoder,
  setTransactionMessageComputeUnitLimit,
  setTransactionMessageComputeUnitPrice,
  pipe,
} from "@solana/kit";
import {
  getCreateAccountWithSeedInstructionDataEncoder,
  SYSTEM_PROGRAM_ADDRESS as system,
} from "@solana-program/system";
import { check, equal, loader, keyBytes } from "./link.mjs";
const devnet = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const to64 = (b) => getBase64Decoder().decode(b);
const from64 = (b) => getBase64Encoder().encode(b);
let seq = 0;
export async function rpc(method, ...params) {
  for (let i = 0; i < 4; i++) {
    const id = ++seq;
    const res = await fetch("https://api.devnet.solana.com", {
      method: "POST",
      redirect: "error",
      credentials: "omit",
      signal: AbortSignal.timeout(25000),
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id, method, params }),
    });
    if (res.status === 429) {
      await wait(1500 * 2 ** i);
      continue;
    }
    check(res.ok, "Solana RPC returned " + res.status);
    const body = await res.json();
    check(
      body.id === id && !body.error && body.result !== undefined,
      body.error?.message || "Invalid RPC response.",
    );
    return body.result;
  }
  throw Error("Public devnet RPC rate limit reached. Retry later.");
}
async function network() {
  check(
    (await rpc("getGenesisHash")) === devnet,
    "Wrong network. Only Solana devnet is supported.",
  );
}
const {
  READONLY: R,
  WRITABLE: W,
  WRITABLE_SIGNER: P,
  READONLY_SIGNER: S,
} = AccountRole;
const meta = (address, role = R) => ({ address, role });
const ix = (accounts, data) => ({ accounts, data, programAddress: loader });
function create(d, prefix, account, amount, space) {
  const data = getCreateAccountWithSeedInstructionDataEncoder().encode({
    base: d.payer,
    seed: prefix + d.seed,
    amount,
    space,
    programAddress: loader,
  });
  return {
    programAddress: system,
    accounts: [meta(d.payer, P), meta(account, W), meta(d.payer, S)],
    data,
  };
}
function start(d) {
  return [
    create(d, "b", d.buffer, d.bufferRent, 37 + d.elf.length),
    ix([meta(d.buffer, W), meta(d.payer)], new Uint8Array(4)),
  ];
}
function write(d, offset, bytes) {
  const data = new Uint8Array(16 + bytes.length),
    view = new DataView(data.buffer);
  view.setUint32(0, 1, true);
  view.setUint32(4, offset, true);
  view.setBigUint64(8, BigInt(bytes.length), true);
  data.set(bytes, 16);
  return [ix([meta(d.buffer, W), meta(d.payer, S)], data)];
}
function deploy(d) {
  const data = new Uint8Array(12);
  data[0] = 2;
  new DataView(data.buffer).setBigUint64(4, BigInt(d.elf.length), true);
  return [
    create(d, "p", d.program, d.programRent, 36),
    ix(
      [
        meta(d.payer, P),
        meta(d.programData, W),
        meta(d.program, W),
        meta(d.buffer, W),
        meta("SysvarRent111111111111111111111111111111111"),
        meta("SysvarC1ock11111111111111111111111111111111"),
        meta(system),
        meta(d.payer, S),
      ],
      data,
    ),
  ];
}
// The guarded vault's create, write and deploy transactions each used
// under 3,000 CU in the measured devnet run. A fixed limit leaves room
// for runtime variance and avoids pricing two-instruction packets at 400k.
export function packet(
  payer,
  instructions,
  lifetime,
  { solflare = false } = {},
) {
  const message = pipe(
    // V0 keeps legacy wallet adapters from recompiling and reordering keys.
    createTransactionMessage({ version: 0 }),
    (m) =>
      setTransactionMessageComputeUnitLimit(
        solflare ? 50000 : instructions.length * 200000,
        m,
      ),
    (m) => setTransactionMessageComputeUnitPrice(0n, m),
    (m) => setTransactionMessageFeePayer(payer, m),
    (m) => setTransactionMessageLifetimeUsingBlockhash(lifetime, m),
    (m) => appendTransactionMessageInstructions(instructions, m),
  );
  const bytes = getTransactionEncoder().encode(compileTransaction(message));
  check(
    bytes.length <= 1232 && bytes[0] === 1,
    "Unexpected transaction size or signer count.",
  );
  return bytes;
}
function messageDifference(expected, actual) {
  try {
    const decode = (bytes) =>
      getCompiledTransactionMessageDecoder().decode(bytes.subarray(65));
    const a = decode(expected),
      b = decode(actual);
    if (a.version !== b.version) return "transaction version";
    if (a.lifetimeToken !== b.lifetimeToken) return "blockhash";
    if (a.staticAccounts[0] !== b.staticAccounts[0]) return "fee payer";
    if (a.instructions.length !== b.instructions.length)
      return "instruction count";
    if (!equal(a.staticAccounts, b.staticAccounts))
      return "account list or order";
    for (const [i, ix] of a.instructions.entries()) {
      if (!equal(ix.data || [], b.instructions[i].data || []))
        return i < 2 ? "compute budget or priority fee" : "program instruction";
    }
    return "account permissions or instruction references";
  } catch {
    return "invalid transaction format";
  }
}

// Late responses must never submit after the user has started a new attempt.
export const signingWindowMs = 65000;
export const walletWindow = (wallet) =>
  wallet.name === "Solflare" ? 40000 : signingWindowMs;

// A newly confirmed hash may be ahead of the wallet's RPC view. Ask for
// a rooted hash on devnet and validate it before opening Solflare.
export async function walletLifetime(wallet) {
  const solflare = wallet.name === "Solflare";
  const commitment = solflare ? "finalized" : "confirmed";
  if (solflare) await network();
  const { context, value } = await rpc("getLatestBlockhash", { commitment });
  if (solflare) {
    const valid = await rpc("isBlockhashValid", value.blockhash, {
      commitment,
      minContextSlot: context.slot,
    });
    check(
      valid.value === true && valid.context.slot >= context.slot,
      "Devnet blockhash could not be verified. No wallet request sent.",
    );
  }
  return value;
}

// The first Solflare write is a standalone request. Subsequent requests
// stay small, including when the wallet advertises no batch limit.
export function writeLimit(wallet, firstWrite, singles = false) {
  if (wallet.name !== "Solflare") return wallet.batch;
  return firstWrite || singles ? 1 : Math.min(5, wallet.batch);
}
export async function requestSignatures(
  wallet,
  packets,
  timeout = signingWindowMs,
) {
  let timer;
  try {
    return await Promise.race([
      wallet.sign(packets.map((b) => b.slice())),
      new Promise((_, reject) => {
        timer = setTimeout(
          () =>
            reject(
              Error(
                "Signing timed out. Dismiss any old wallet prompts, then check status to resume.",
              ),
            ),
          timeout,
        );
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

// Solflare may adjust the compute budget before signing. Reconstruct the
// entire allowed message from our original, using only two bounded scalars
// and the position of the two account-free budget instructions as input.
export const priorityCap = 20000;
function checkBudget(original, response, allowPriority) {
  const decoder = getCompiledTransactionMessageDecoder();
  const expected = decoder.decode(original);
  const actual = decoder.decode(response);
  const budget = expected.staticAccounts.indexOf(
    "ComputeBudget111111111111111111111111111111",
  );
  const [limitIx, priceIx, ...operations] = expected.instructions;
  const mismatch =
    "Wallet changed the deployment message beyond the permitted compute budget. Nothing sent.";
  check(
    budget >= 0 &&
      limitIx.programAddressIndex === budget &&
      priceIx.programAddressIndex === budget &&
      limitIx.data[0] === 2 &&
      priceIx.data[0] === 3 &&
      actual.instructions.length === expected.instructions.length,
    mismatch,
  );
  let limit,
    price,
    operation = 0;
  const instructions = actual.instructions.map((ix) => {
    if (ix.programAddressIndex !== budget) {
      check(operation < operations.length, mismatch);
      return operations[operation++];
    }
    const data = ix.data;
    check(data && !ix.accountIndices?.length, mismatch);
    const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
    if (data[0] === 2 && data.length === 5 && limit === undefined) {
      limit = view.getUint32(1, true);
      return { ...limitIx, data };
    }
    check(data[0] === 3 && data.length === 9 && price === undefined, mismatch);
    price = view.getBigUint64(1, true);
    return { ...priceIx, data };
  });
  check(
    limit > 0 &&
      limit <= 1400000 &&
      price !== undefined &&
      operation === operations.length,
    mismatch,
  );
  const rebuilt = getCompiledTransactionMessageEncoder().encode({
    ...expected,
    instructions,
  });
  check(equal(rebuilt, response), mismatch);
  const fee = (BigInt(limit) * price + 999999n) / 1000000n;
  check(
    fee <= BigInt(priorityCap),
    "Solflare requested " +
      fee +
      " priority lamports. Above the " +
      priorityCap +
      " limit per transaction. Lower the wallet fee. Nothing sent.",
  );
  check(
    fee === 0n || allowPriority === true,
    "Solflare requested " +
      fee +
      " priority lamports. Select zero in the wallet or explicitly allow capped priority fees in Check status. Nothing sent.",
  );
}

export async function validate(
  payer,
  unsigned,
  signed,
  { solflare = false, allowPriority = false } = {},
) {
  check(
    signed instanceof Uint8Array && signed[0] === 1 && signed.length <= 1232,
    "Wallet changed the deployment message (signature count or size).",
  );
  const response = signed.slice(65);
  if (!equal(response, unsigned.subarray(65))) {
    if (solflare) checkBudget(unsigned.subarray(65), response, allowPriority);
    else
      throw Error(
        "Wallet changed the deployment message (" +
          messageDifference(unsigned, signed) +
          "). Nothing from this batch was sent.",
      );
  }
  const key = await crypto.subtle.importKey(
    "raw",
    keyBytes(payer),
    "Ed25519",
    false,
    ["verify"],
  );
  check(
    await crypto.subtle.verify("Ed25519", key, signed.slice(1, 65), response),
    "Wrong wallet signature.",
  );
  return getBase58Decoder().decode(signed.slice(1, 65));
}
function account(a, tag, size, executable = false) {
  check(
    a?.owner === loader &&
      a.executable === executable &&
      a.data[1] === "base64",
    "Unexpected loader account.",
  );
  const bytes = from64(a.data[0]);
  check(
    bytes.length === size &&
      new DataView(bytes.buffer, bytes.byteOffset).getUint32(0, true) === tag,
    "Wrong loader account layout.",
  );
  return bytes;
}
export function inspect(d, [program, data, buffer]) {
  if (program) {
    const p = account(program, 2, 36, true),
      pd = account(data, 3, d.elf.length + 45);
    check(
      !buffer &&
        equal(p.slice(4), keyBytes(d.programData)) &&
        pd[12] === 1 &&
        equal(pd.slice(13, 45), keyBytes(d.payer)) &&
        equal(pd.slice(45), d.elf),
      "Program bytes, authority or buffer closure mismatch.",
    );
    return {
      slot: Number(
        new DataView(pd.buffer, pd.byteOffset).getBigUint64(4, true),
      ),
    };
  }
  check(!data, "ProgramData already exists.");
  if (!buffer) return {};
  const b = account(buffer, 1, 37 + d.elf.length);
  check(
    b[4] === 1 && equal(b.slice(5, 37), keyBytes(d.payer)),
    "Wrong upload authority.",
  );
  return { uploaded: b.slice(37) };
}
async function state(d, commitment = "confirmed") {
  return inspect(
    d,
    (
      await rpc("getMultipleAccounts", [d.program, d.programData, d.buffer], {
        encoding: "base64",
        commitment,
      })
    ).value,
  );
}
// Leave room for the version prefix and both Compute Budget instructions.
const chunkSize = 952;
export function missing(d, uploaded) {
  const writes = [];
  for (let offset = 0; offset < d.elf.length; offset += chunkSize) {
    const part = d.elf.slice(offset, offset + chunkSize);
    if (!uploaded || !equal(part, uploaded.slice(offset, offset + part.length)))
      writes.push(write(d, offset, part));
  }
  return writes;
}
export async function prepare(d) {
  await network();
  const { slot, uploaded } = await state(d);
  if (slot) {
    const final = await state(d, "finalized");
    check(
      final.slot === slot,
      "Program exists but finality is pending. Check again in a few seconds.",
    );
    return { ...d, slot };
  }
  const rent = (space) => rpc("getMinimumBalanceForRentExemption", space);
  const [bufferRent, programRent, dataRent, balance] = await Promise.all([
    rent(37 + d.elf.length),
    rent(36),
    rent(45 + d.elf.length),
    rpc("getBalance", d.payer, { commitment: "confirmed" }),
  ]);
  const cost = programRent + dataRent - (uploaded ? bufferRent : 0);
  check(
    [bufferRent, programRent, dataRent, cost, balance.value].every(
      (n) => Number.isSafeInteger(n) && n >= 0,
    ) &&
      bufferRent > 0 &&
      bufferRent <= dataRent &&
      programRent + dataRent <= 600000000 &&
      programRent <= 1200000,
    "Unexpected devnet rent. Deployment paused.",
  );
  const count = missing(d, uploaded).length + (uploaded ? 1 : 2);
  return {
    ...d,
    total: 2 + Math.ceil(d.elf.length / chunkSize),
    bufferRent,
    programRent,
    balance: balance.value,
    cost,
    count,
    resume: !!uploaded,
  };
}
async function confirm(ids, lifetime) {
  for (let i = 0; i < 65; i++) {
    await wait(650);
    const { value } = await rpc("getSignatureStatuses", ids);
    check(
      value.length === ids.length && !value.some((s) => s?.err),
      "Solana rejected a transaction. Reopen deployment to check progress.",
    );
    if (
      value.every((s) =>
        ["confirmed", "finalized"].includes(s?.confirmationStatus),
      )
    )
      return;
    if (i % 5 === 4)
      check(
        (await rpc("getBlockHeight", { commitment: "confirmed" })) <
          lifetime.lastValidBlockHeight,
        "Blockhash expired. Resume the upload.",
      );
  }
  throw Error("Confirmation timed out. Check the buffer before retrying.");
}
// In step mode return to a fresh on-chain review after every confirmed
// wallet batch. No signed packet or blockhash survives between clicks.
export function nextBatch(d, limit) {
  if (!d.resume) return { label: "Create upload buffer", size: 1 };
  if (d.count === 1) return { label: "Deploy program", size: 1 };
  return { label: "Upload program", size: Math.min(d.count - 1, limit) };
}
export async function publish(
  d,
  wallet,
  status,
  { singleBatch = false, allowPriority = false, singles = false } = {},
) {
  const solflare = wallet.name === "Solflare";
  if (allowPriority)
    check(
      solflare && d.balance >= d.cost + d.count * (5000 + priorityCap),
      "Insufficient balance for capped priority fees.",
    );
  await network();
  let done = 0;
  async function send(groups, label) {
    wallet.check();
    const lifetime = await walletLifetime(wallet);
    wallet.check();
    const unsigned = groups.map((g) =>
      packet(d.payer, g, lifetime, { solflare }),
    );
    status(
      "Approve " +
        label +
        " in " +
        wallet.name +
        " · " +
        unsigned.length +
        " transaction" +
        (unsigned.length === 1 ? "" : "s"),
      done,
      d.count,
      true,
    );
    const output = await requestSignatures(
      wallet,
      unsigned,
      walletWindow(wallet),
    );
    status("Validating " + wallet.name + " signatures", done, d.count);
    wallet.check();
    check(output.length === unsigned.length, "Incomplete wallet response.");
    const signed = output.map((s) =>
      new Uint8Array(s.signedTransaction).slice(),
    );
    const ids = await Promise.all(
      signed.map((b, i) =>
        validate(d.payer, unsigned[i], b, { solflare, allowPriority }),
      ),
    );
    check(
      (await rpc("getBlockHeight", { commitment: "confirmed" })) + 10 <
        lifetime.lastValidBlockHeight,
      "Approval expired. Reopen deployment to resume.",
    );
    for (let i = 0; i < signed.length; i += 5) {
      const batch = ids.slice(i, i + 5);
      status(label + " · confirming on devnet", done, d.count);
      for (const [j, id] of batch.entries()) {
        wallet.check();
        const sig = await rpc("sendTransaction", to64(signed[i + j]), {
          encoding: "base64",
          preflightCommitment: "confirmed",
          maxRetries: 4,
        });
        check(sig === id, "Unexpected transaction signature from RPC.");
        if (j + 1 < batch.length) await wait(460);
      }
      await confirm(batch, lifetime);
      done += batch.length;
    }
    return ids[0];
  }
  let { uploaded, slot } = await state(d);
  if (!slot) {
    check(!!uploaded === d.resume, "Buffer status changed. Review again.");
    if (!uploaded) {
      await send([start(d)], "Create upload buffer");
      if (singleBatch) return null;
    }
    const writes = missing(d, uploaded);
    check(
      writes.length + (uploaded ? 1 : 2) === d.count,
      "Upload changed. Review fees again.",
    );
    for (let i = 0; i < writes.length;) {
      const limit = writeLimit(
        wallet,
        i === 0 && d.total - d.count <= 1,
        singles,
      );
      await send(writes.slice(i, i + limit), "Upload program");
      i += limit;
      if (singleBatch) return null;
    }
    const staged = await state(d);
    check(
      staged.uploaded && equal(staged.uploaded, d.elf),
      "Incomplete buffer. Resume to upload remaining bytes.",
    );
    d.signature = await send([deploy(d)], "Deploy program");
  }
  status("Verifying finalized program and upgrade authority", d.count, d.count);
  for (let i = 0; i < 40; i++) {
    const final = await state(d, "finalized");
    if (final.slot) return { ...d, slot: final.slot };
    await wait(1500);
  }
  throw Error("Finality pending. Reopen the same build to verify.");
}
