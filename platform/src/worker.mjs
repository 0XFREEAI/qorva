import { engine } from "./engine.mjs";
const ready = fetch("./compiler.wasm" + new URL(import.meta.url).search)
  .then((response) => {
    if (!response.ok) throw Error("Compiler unavailable. Refresh to retry.");
    return response.arrayBuffer();
  })
  .then(engine);
self.onmessage = async ({ data }) => {
  try {
    postMessage((await ready)(data));
  } catch (error) {
    postMessage({ error: { code: "ENGINE", message: error.message } });
  }
};
