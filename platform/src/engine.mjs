export async function engine(bytes) {
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  const host = [...new Uint8Array(hash)]
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
  const module = await WebAssembly.compile(bytes);
  return ({ source, policy, voters }) => {
    // Avoid displaying rounded balances or signer IDs in browser JSON.
    try {
      JSON.parse(policy, (_, value) => {
        if (typeof value === "number" && !Number.isSafeInteger(value))
          throw new RangeError(
            "Policy values must be safe integers in the browser",
          );
        return value;
      });
    } catch (error) {
      if (error instanceof RangeError)
        return { error: { code: "POLICY_RANGE", message: error.message } };
      // Let the Rust parser return the policy diagnostic.
    }
    const e = new WebAssembly.Instance(module).exports;
    const bytes = new TextEncoder().encode(
      JSON.stringify({ source, policy, voters, host }),
    );
    const ptr = e.input(bytes.length);
    if (!ptr) throw Error("Input exceeds the browser compiler limit");
    new Uint8Array(e.memory.buffer, ptr, bytes.length).set(bytes);
    const start = e.evaluate_input();
    return JSON.parse(
      new TextDecoder().decode(
        new Uint8Array(e.memory.buffer, start, e.output_size()),
      ),
    );
  };
}
