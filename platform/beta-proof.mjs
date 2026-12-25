// The signed transaction identifies a public payer, not a wallet vendor.
// The vendor labels come from the supervised extension sessions.
import {
  getBase58Decoder,
  getCompiledTransactionMessageDecoder,
} from "@solana/kit";
import { check, keyBytes, loader } from "./src/link.mjs";

export async function deploymentPayer(record, receipt) {
  check(
    receipt?.slot === record.slot &&
      receipt.meta?.err === null &&
      receipt.transaction?.[1] === "base64",
    "Missing or failed finalized deployment",
  );
  const wire = Uint8Array.from(Buffer.from(receipt.transaction[0], "base64"));
  const signature = wire.slice(1, 65);
  check(
    wire[0] === 1 && getBase58Decoder().decode(signature) === record.signature,
    "Deployment signature mismatch",
  );
  const bytes = wire.slice(65);
  const message = getCompiledTransactionMessageDecoder().decode(bytes);
  const payer = message.staticAccounts[0];
  const key = await crypto.subtle.importKey(
    "raw",
    keyBytes(payer),
    "Ed25519",
    false,
    ["verify"],
  );
  check(
    await crypto.subtle.verify("Ed25519", key, signature, bytes),
    "Invalid deployment signature",
  );
  const operations = message.instructions.filter(
    (ix) => message.staticAccounts[ix.programAddressIndex] === loader,
  );
  const ix = operations[0];
  check(
    message.version === 0 &&
      message.header.numSignerAccounts === 1 &&
      operations.length === 1 &&
      ix.data?.length === 12 &&
      Buffer.from(ix.data).readUInt32LE(0) === 2 &&
      Buffer.from(ix.data).readBigUInt64LE(4) === BigInt(record.bytes) &&
      message.staticAccounts[ix.accountIndices[0]] === payer &&
      message.staticAccounts[ix.accountIndices[2]] === record.program &&
      message.staticAccounts[ix.accountIndices[7]] === payer,
    "Expected a deployment of the recorded program by its payer",
  );
  return payer;
}
