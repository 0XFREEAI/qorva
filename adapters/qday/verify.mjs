import { readEvidence, verifyEvidence, identifiers } from "./evidence.mjs";
import { connect, finalized } from "./network.mjs";
import { check } from "./protocol.mjs";

const [file, mode, ...args] = process.argv.slice(2);
check(
  file && !args.length && (!mode || mode === "--refresh"),
  "usage: node verify.mjs FILE [--refresh]",
);
const bundle = readEvidence(file);
const report = verifyEvidence(bundle);
if (mode) {
  const result = await finalized(connect(), bundle.intent, identifiers(bundle));
  check(
    result.report.evidenceSha256 === report.evidenceSha256,
    "record differs from finalized RPC",
  );
  console.log(JSON.stringify(result.report, null, 2));
} else console.log(JSON.stringify(report, null, 2));
