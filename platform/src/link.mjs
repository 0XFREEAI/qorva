import {
  address,
  createAddressWithSeed,
  getAddressEncoder,
  getProgramDerivedAddress,
  isOffCurveAddress,
} from "@solana/kit";
import layout from "../sbf/layout.json" with { type: "json" };
import fixture from "../../examples/solana-public.json" with { type: "json" };
import { getAddressDecoder } from "@solana/kit";

export const loader = "BPFLoaderUpgradeab1e11111111111111111111111";
export const keyBytes = (k) => getAddressEncoder().encode(address(k));
const publicKey = (a) => getAddressDecoder().decode(Uint8Array.from(a));
export const example = {
  mint: publicKey(fixture.mint),
  source: publicKey(fixture.source),
  destination: publicKey(fixture.destination),
  beneficiary: publicKey(fixture.beneficiary),
  ...Object.fromEntries(
    fixture.voters.map((v) => [v.domain, publicKey(v.key)]),
  ),
  decimals: 0,
};
const hex = (bytes) =>
  Array.from(bytes, (x) => x.toString(16).padStart(2, "0")).join("");
const hash = async (bytes) =>
  new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
export const digest = async (bytes) => hex(await hash(bytes));
export const equal = (a, b) =>
  a.length === b.length && a.every((v, i) => v === b[i]);
export function check(ok, msg) {
  if (!ok) throw Error(msg);
}
const utf8 = (s) => new TextEncoder().encode(s);

export async function link(image, review, payer, mapping = example) {
  const { offset, size, fields } = layout;
  check(
    (await digest(image)) === layout.sha256 &&
      hex(image.slice(offset, offset + size)) === layout.marker,
    "Unexpected SBF template. Refresh before deploying.",
  );
  check(
    review.passed && review.receipt && review.target?.fields,
    "Run the vault with sufficient approvals first.",
  );
  const roles = Object.keys(example);
  check(
    mapping && Object.keys(mapping).sort().join() === roles.sort().join(),
    "Expected the public account mapping shown in the example.",
  );
  const values = { ...review.target.fields, REFUND: payer };
  for (const name of roles) values[name.toUpperCase()] = mapping[name];
  for (const name of ["OWNER", "GUARDIAN", "BACKUP", "REFUND"])
    check(
      !isOffCurveAddress(address(values[name])),
      name + " needs a wallet public key.",
    );
  const slot = new Uint8Array(size),
    view = new DataView(slot.buffer);
  let pos = 64; // 32-byte binding and program identity are filled after seed derivation
  const keys = fields.keys.split(" ");
  for (const key of keys.slice(1)) {
    slot.set(keyBytes(values[key]), pos);
    pos += 32;
  }
  for (const name of fields.signed.split(" ")) {
    view.setBigInt64(pos, BigInt(values[name]), true);
    pos += 8;
  }
  for (const name of fields.unsigned.split(" ")) {
    view.setBigUint64(pos, BigInt(values[name]), true);
    pos += 8;
  }
  for (const name of fields.bytes.split(" ")) {
    const n = values[name];
    check(Number.isInteger(n) && n >= 0 && n <= 255, "Invalid " + name);
    slot[pos++] = n;
  }
  check(pos === size, "Invalid SBF layout");
  const identity = utf8(
    [
      "qorva-browser-v1",
      layout.sha256,
      review.sourceHash,
      review.qirHash,
      review.target.policyHash,
    ].join("/"),
  );
  const seed = (await digest(new Uint8Array([...identity, ...slot]))).slice(
    0,
    31,
  );
  const derived = (prefix) =>
    createAddressWithSeed({
      baseAddress: payer,
      programAddress: loader,
      seed: prefix + seed,
    });
  const program = await derived("p"),
    buffer = await derived("b");
  const [programData] = await getProgramDerivedAddress({
    programAddress: loader,
    seeds: [keyBytes(program)],
  });
  const accounts = [
    program,
    buffer,
    programData,
    loader,
    "11111111111111111111111111111111",
    ...keys.slice(1).map((k) => values[k]),
  ];
  check(
    new Set(accounts).size === accounts.length,
    "Every public account must be distinct.",
  );
  slot.set(keyBytes(program), 32);
  const binding = await hash(new Uint8Array([...identity, ...slot]));
  slot.set(binding);
  const elf = image.slice();
  elf.set(slot, offset);
  return {
    program,
    buffer,
    programData,
    payer,
    seed,
    elf,
    binding: hex(binding),
    sha256: await digest(elf),
    mapping,
    sourceHash: review.sourceHash,
    qirHash: review.qirHash,
    policyHash: review.target.policyHash,
  };
}
