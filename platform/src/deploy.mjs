const LOCAL = "http://127.0.0.1:8742";
export async function deployment({ project, last, el, dialog, action, $ }) {
  const p = (text) => el("p", text);
  const field = (key, value) => {
    const div = el("div", null, "field");
    div.append(el("b", key), value);
    return div;
  };
  const link = (label, url) => {
    const a = el("a", label, "btn secondary");
    a.href = url;
    a.target = "_blank";
    a.rel = "noopener noreferrer";
    return a;
  };
  if (location.origin !== LOCAL) {
    dialog(
      "Connect the local signer",
      p(
        "Deployment needs the Solana SBF toolchain and a disposable devnet wallet. Run the signer on your machine, then open this project there.",
      ),
      el(
        "pre",
        "python3 platform/serve.py --devnet-payer ~/.config/solana/devnet.json --allow-one-deploy",
      ),
      p(
        "Source and policy transfer in a local URL fragment. You’ll review the program before any signing.",
      ),
      link(
        "Open in local IDE ↗",
        LOCAL + "/#import=" + encodeURIComponent(JSON.stringify(project)),
      ),
      link(
        "Setup instructions ↗",
        "https://github.com/0XFREEAI/qorva/blob/main/platform/README.md",
      ),
    );
    return;
  }
  const post = async (route, data) => {
    const res = await fetch(route, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Qorva": "preview" },
      body: JSON.stringify(data),
    });
    if (res.status === 409) throw Error("Another build is running.");
    const value = await res.json();
    if (!res.ok) throw Error(value.error || "Request rejected");
    return value;
  };
  function busy(label, text) {
    dialog(label, p(text));
    $("close").disabled = true;
    $("modal").oncancel = (e) => e.preventDefault();
  }
  function unlock() {
    $("close").disabled = false;
    $("modal").oncancel = null;
  }
  busy(
    "Preparing devnet build",
    "Checking the source and policy with the native compiler, then building the SBF program. This can take a few minutes. No funds have moved.",
  );
  let d;
  try {
    d = await post("/prepare", {
      source: project.source,
      policy: project.policy,
      voters: project.voters,
      qirHash: last.qirHash,
    });
    if (d.sourceHash !== last.sourceHash || d.qirHash !== last.qirHash)
      throw Error("Source changed. Rebuild your project.");
  } catch (e) {
    dialog("Build stopped", p(e.message));
    return;
  } finally {
    unlock();
  }
  const explorer = link(
    "View program in Explorer ↗",
    "https://explorer.solana.com/address/" +
      encodeURIComponent(d.program) +
      "?cluster=devnet",
  );
  dialog(
    d.resume ? "Resume devnet deployment" : "Deploy to Solana devnet",
    p(
      "Publish a new upgradeable program only. No token accounts are created or funded. All test roles are local.",
    ),
    field("Program ID", d.program),
    field("Payer and upgrade authority", d.payer),
    field("ELF SHA-256", d.sha256),
    field(
      d.resume ? "Additional rent after buffer credit" : "Estimated rent",
      (d.rent / 1e9).toFixed(9) + " devnet SOL plus transaction fees",
    ),
    field("Payer balance", d.balance / 1e9 + " devnet SOL"),
    field("Upload buffer", d.buffer),
    action(d.resume ? "Resume deployment" : "Deploy to devnet", async () => {
      busy(
        "Deploying to devnet",
        "Uploading the signed program and checking finalized ProgramData. Keep this window open.",
      );
      const status = $("content").querySelector("p");
      const poll = setInterval(async () => {
        try {
          const res = await fetch("/progress");
          if (res.ok)
            status.textContent =
              (await res.json()).message + " Keep this window open.";
        } catch {
          /* The POST result is authoritative. */
        }
      }, 2000);
      try {
        const r = await post("/deploy", { token: d.token });
        if (
          !r.verified ||
          r.program !== d.program ||
          r.sha256 !== d.sha256 ||
          r.qirHash !== d.qirHash ||
          r.sourceHash !== d.sourceHash ||
          r.payer !== d.payer
        )
          throw Error("Receipt mismatch");
        dialog(
          "Devnet deployment verified",
          p(
            "The finalized program bytes and upgrade authority match the reviewed build.",
          ),
          field("Program ID", r.program),
          field("ProgramData", r.programData),
          explorer,
        );
      } catch (e) {
        dialog(
          "Check deployment status",
          p(e.message),
          p("Inspect the program and buffer before trying again."),
          explorer,
        );
      } finally {
        clearInterval(poll);
        unlock();
      }
    }),
  );
}
