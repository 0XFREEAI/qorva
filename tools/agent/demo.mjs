// Offline process-level demo. Synthetic wire and receipt, real Ed25519
// host attestations, no RPC, wallet or credentials.
import assert from "node:assert/strict";
import { generateKeyPairSync, sign } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../../", import.meta.url));
const fixture = (file) => JSON.parse(readFileSync(join(root, file)));
const suffix = process.platform === "win32" ? ".exe" : "";
const binary =
  process.argv[2] ?? join(root, "target/release/qorva-agent" + suffix);
const folder = mkdtempSync(join(tmpdir(), "qorva-demo-"));

function call(command, data = {}, role = "operator", expected = 0) {
  const r = spawnSync(binary, [role, join(folder, "demo.sqlite")], {
    input: JSON.stringify({ command, ...data }),
    encoding: "utf8",
    timeout: 15000,
  });
  if (r.error) throw r.error;
  assert.equal(r.status, expected, r.stdout + r.stderr);
  return JSON.parse(r.stdout);
}

try {
  const policy = fixture("examples/agent.json");
  const roles = {};
  for (const role of ["approver", "signer", "submitter", "observer"]) {
    const { privateKey, publicKey } = generateKeyPairSync("ed25519");
    roles[role] = privateKey;
    policy[role] = publicKey
      .export({ type: "spki", format: "der" })
      .subarray(-32)
      .toString("hex");
  }
  call("init", { policy });
  const intent = {
    schema: 1,
    scope: policy.scope,
    nonce: 1,
    expires_at: Math.floor(Date.now() / 1000) + 300,
    amount: policy.transfer_amount,
    fee_cap_lamports: policy.max_fee_lamports,
    compute_units: policy.compute_units,
  };
  const wrong = fixture("conformance/agent_wrong_unit.json");
  const bad = {
    ...intent,
    amount: wrong.amount,
    scope: { ...intent.scope, unit: wrong.unit },
  };
  assert.equal(
    call("propose", { intent: bad }, "propose", 3).error,
    "intent_outside_policy",
  );
  const id = call("propose", { intent }, "propose").operation.id;
  assert.equal(call("reserve", { id }, "propose", 3).error, "proposal_only");
  assert.equal(call("tick", { id }).next, "request_approval");
  const authorize = (role, action) => {
    const statement = { id, action };
    const message = Buffer.from(
      "qorva/agent/authorization/v1\0" + JSON.stringify(statement),
    );
    const proof = sign(null, message, roles[role]).toString("hex");
    return call("authorize", { statement, proof });
  };
  authorize("approver", { action: "approve" });
  const wire = {
    tx_signature: "77".repeat(64),
    wire_sha256: "88".repeat(32),
    last_valid_height: 400,
  };
  authorize("signer", { action: "signed", wire });
  const dispatch = {
    action: "dispatch",
    wire_sha256: wire.wire_sha256,
    attempt: 1,
  };
  assert.equal(authorize("submitter", dispatch).broadcast, true);
  // A new process takes over without the previous command's response.
  const pending = call("pending", { after: 0 });
  assert.equal(pending.pending[0].operation.id, id);
  const recovery = call("tick", { id });
  assert.equal(recovery.next, "reconcile");
  assert.equal(recovery.budget.reserved, 25);
  assert.equal(authorize("submitter", dispatch).broadcast, false);
  const receipt = {
    tx_signature: wire.tx_signature,
    outcome: "paid",
    finalized_slot: 401,
    vault_nonce: 1,
    amount: 25,
    fee_lamports: 15000,
  };
  const result = authorize("observer", { action: "settle", receipt });
  assert.equal(
    authorize("observer", { action: "settle", receipt }).changed,
    false,
  );
  assert.equal(result.budget.settled, 25);
  assert.equal(result.budget.paid_fees, 15000);
  assert.equal(result.budget.reserved, 0);
  assert.equal(call("pending", { after: 0 }).pending.length, 0);
  const states = call("history", { id })
    .events.reverse()
    .map((e) => e.phase);
  console.log(
    JSON.stringify(
      { profile: "offline simulation", id, states, budget: result.budget },
      null,
      2,
    ),
  );
} finally {
  rmSync(folder, { recursive: true, force: true });
}
