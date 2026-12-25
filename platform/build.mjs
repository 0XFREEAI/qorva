import { createHash } from "node:crypto";
import { build } from "esbuild";
import { mkdir, copyFile, readFile, writeFile } from "node:fs/promises";
const out = "site";
await mkdir(out, { recursive: true });
const copy = (path, name) => copyFile(path, out + "/" + name);
await Promise.all([
  copy("sbf/vault.bin", "vault.bin"),
  copy("preview.png", "preview.png"),
  copy("src/mark.svg", "mark.svg"),
  copy("src/style.css", "style.css"),
  copy(
    "compiler/target/wasm32-unknown-unknown/release/qorva_browser.wasm",
    "compiler.wasm",
  ),
  copy(
    "node_modules/@fontsource-variable/geist/files/geist-latin-wght-normal.woff2",
    "geist.woff2",
  ),
  copy(
    "node_modules/@fontsource/ibm-plex-mono/files/ibm-plex-mono-latin-400-normal.woff2",
    "mono.woff2",
  ),
]);
const examples = {};
for (const name of [
  "guarded.qorva",
  "solana.qorva",
  "bounded.qorva",
  "treasury.json",
]) {
  examples[name] = (await readFile("../examples/" + name, "utf8")).replaceAll(
    "\r\n",
    "\n",
  );
}
await build({
  entryPoints: ["src/app.mjs", "src/worker.mjs"],
  outdir: out,
  format: "esm",
  minify: true,
  bundle: true,
  legalComments: "linked",
  target: "es2022",
  define: { EXAMPLES: JSON.stringify(examples) },
});
// The entry point, worker and binaries must refresh together on GitHub Pages.
const digest = createHash("sha256");
for (const name of [
  "app.js",
  "worker.js",
  "style.css",
  "compiler.wasm",
  "vault.bin",
]) {
  digest.update(
    createHash("sha256")
      .update(await readFile(out + "/" + name))
      .digest(),
  );
}
const version = digest.digest("hex").slice(0, 20);
const html = await readFile("src/index.html", "utf8");
const proofs = JSON.parse(await readFile("devnet-beta.json", "utf8"));
if (proofs.length !== 2) throw Error("Expected both devnet receipts");
const cards = proofs.map((r, i) => {
  if (
    r.wallet !== ["Phantom", "Solflare"][i] ||
    !/^[1-9A-HJ-NP-Za-km-z]{87,88}$/.test(r.signature) ||
    !/^[a-f0-9]{64}$/.test(r.sha256) ||
    ![r.slot, r.feeLamports, r.transactions, r.bytes].every(
      (n) => Number.isSafeInteger(n) && n > 0,
    )
  )
    throw Error("Invalid devnet receipt");
  return `<article class="deployment">
    <h3>${r.wallet}<span><i data-icon="CircleCheck"></i> Finalized</span></h3>
    <dl>
      <div><dt>Transactions</dt><dd>${r.transactions} finalized</dd></div>
      <div><dt>Program size</dt><dd>${r.bytes.toLocaleString("en-US")} bytes</dd></div>
      <div><dt>Network fees</dt><dd>${r.feeLamports / 1e9} devnet SOL</dd></div>
    </dl>
    <details><summary>Program SHA-256</summary><code>${r.sha256}</code></details>
    <a class="proof" href="https://explorer.solana.com/tx/${r.signature}?cluster=devnet" target="_blank" rel="noopener">View ${r.wallet} transaction · ${r.slot} ↗</a>
  </article>`;
});
await writeFile(
  out + "/index.html",
  html
    .replace("<!-- beta-receipts -->", cards.join("\n"))
    .replace('src="app.js"', `src="app.js?v=${version}"`)
    .replace('href="style.css"', `href="style.css?v=${version}"`),
);
const licenses = [];
for (const path of Object.keys(
  JSON.parse(await readFile("package-lock.json", "utf8")).packages,
)) {
  if (!path || path.includes("esbuild") || path.endsWith("axe-core")) continue;
  for (const file of ["LICENSE", "LICENSE.md", "LICENSE.txt"]) {
    try {
      licenses.push(path + "\n" + (await readFile(path + "/" + file, "utf8")));
      break;
    } catch {}
  }
}
await writeFile(out + "/licenses.txt", licenses.join("\n\n"));
