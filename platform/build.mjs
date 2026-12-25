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
await writeFile(
  out + "/index.html",
  html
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
