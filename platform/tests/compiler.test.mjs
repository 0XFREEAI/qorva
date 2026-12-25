import { readFile } from "node:fs/promises";
import { test } from "node:test";
import assert from "node:assert/strict";
import { engine } from "../src/engine.mjs";
const run = await engine(await readFile("site/compiler.wasm"));
const fixture = async (name) =>
  (await readFile("../examples/" + name, "utf8")).replaceAll("\r\n", "\n");
const source = await fixture("guarded.qorva"),
  policy = await fixture("treasury.json");
const project = { source, policy, voters: ["guardian", "backup"] };
test("real interpreter, validated QIR and native emitter", async () => {
  const r = run(project);
  assert.equal(r.passed, true);
  assert.equal(r.findings.length, 8);
  assert.deepEqual(r.receipt.balances, {
    source: 75,
    destination: 25,
    remaining: 35,
  });
  assert.match(r.target.rust, /transfer_checked/);
  const expected = JSON.parse(
    await readFile("../docs/evidence/m9-rebuild.json"),
  ).artifacts;
  assert.equal(r.qirHash, expected["solana/program.qir.json"]);
  assert.equal(
    run({ ...project, source: source.replace("7, 25", "7, 30") }).receipt.value,
    30,
  );
  assert.equal(
    run({ ...project, source: await fixture("bounded.qorva") }).value,
    "42",
  );
  assert.equal(
    run({ ...project, source: await fixture("solana.qorva") }).receipt.value,
    20,
  );
});
test("all eight approval masks", () => {
  for (let i = 0; i < 8; i++) {
    const voters = ["owner", "guardian", "backup"].filter(
      (_, bit) => i & (1 << bit),
    );
    const r = run({ ...project, voters });
    if (voters.length >= 2) assert.equal(r.receipt.value, 25);
    else {
      assert.equal(r.rejection.code, "R_GUARD");
      assert.equal(r.receipt, undefined);
    }
  }
});
test("malformed inputs, missing guard and spending limit", () => {
  assert.ok(run({ ...project, source: "not a contract" }).error);
  assert.ok(run({ ...project, policy: "{" }).error);
  const missing = run({
    ...project,
    source: source.replace(" guard(treasury, quorum)", ""),
  });
  assert.equal(missing.passed, false);
  assert.equal(missing.findings[0].status, "VIOLATED");
  assert.equal(missing.target, undefined);
  const excess = run({ ...project, source: source.replace("7, 25", "7, 99") });
  assert.equal(excess.receipt, undefined);
  assert.equal(excess.target, undefined);
});
