import { getWallets } from "@wallet-standard/app";
import { example, link, check } from "./link.mjs";
import {
  prepare,
  publish,
  walletWindow,
  writeLimit,
  nextBatch,
  priorityCap,
} from "./loader.mjs";
const registry = getWallets();
const chain = "solana:devnet",
  sign = "solana:signTransaction";
const providers = {
  Phantom: "https://phantom.com/download",
  Solflare: "https://solflare.com/download",
};
const short = (k) => k.slice(0, 4) + "…" + k.slice(-4);
const sol = (n) =>
  (n / 1e9).toFixed(9).replace(/0+$/, "").replace(/\.$/, "") + " devnet SOL";
const explorer = (kind, id) =>
  "https://explorer.solana.com/" + kind + "/" + id + "?cluster=devnet";
// Keep a short explanation if a paused dialog is closed. Never persist wallet
// responses, raw error details, transaction bytes or authority information.
function pauseReason(message) {
  if (/signing timed out/i.test(message))
    return "Signing timed out. Dismiss the expired prompt before retrying.";
  if (/^Solflare requested \d+ priority lamports/.test(message))
    return "Solflare added a priority fee. Check the fee setting before retrying.";
  if (/changed the deployment message/.test(message)) {
    const cause = message.match(
      /\((compute budget or priority fee|blockhash|transaction version|fee payer|instruction count|account list or order|program instruction|signature count or size|invalid transaction format|account permissions or instruction references)\)/,
    );
    return (
      "The wallet changed the requested transaction" +
      (cause ? " (" + cause[1] + ")" : "") +
      ". The IDE blocked this batch."
    );
  }
  if (/expired/i.test(message))
    return "The transaction expired before confirmation.";
  if (/declin|reject.*request|user reject|cancel/i.test(message))
    return "The wallet declined the signing request.";
  if (/disconnect|wallet.*changed/i.test(message))
    return "The wallet account changed or disconnected.";
  if (/RPC|rate limit|fetch|confirmation timed out/i.test(message))
    return "The RPC did not confirm this batch.";
  return "The previous deployment paused before final verification.";
}
function lastAttempt(program, reason) {
  try {
    const key = "qorva:paused:v1:" + program;
    if (reason === null) sessionStorage.removeItem(key);
    else if (reason) sessionStorage.setItem(key, reason);
    else return sessionStorage.getItem(key);
  } catch {
    /* Resume always uses on-chain state, even without storage. */
  }
}
export function wallets({ el, dialog, action, $, download }) {
  let active,
    stop,
    locked = false;
  const p = (text) => el("p", text);
  const field = (key, value) => {
    const div = el("div", null, "field");
    div.append(el("b", key), String(value));
    return div;
  };
  const external = (label, url) => {
    const a = el("a", label, "btn secondary");
    a.href = url;
    a.target = "_blank";
    a.rel = "noopener noreferrer";
    return a;
  };
  function busy(value) {
    locked = value;
    $("close").disabled = value;
    $("modal").oncancel = value ? (e) => e.preventDefault() : null;
  }
  function reset() {
    stop?.();
    stop = undefined;
    active = undefined;
    $("wallet").textContent = "Connect wallet";
    $("wallet").removeAttribute("title");
  }
  function choose(last) {
    if (locked) return;
    if (active && !last) {
      const current = active;
      dialog(
        current.name + " · Devnet",
        field("Connected account", current.payer),
        p("This wallet pays deployment rent and retains upgrade authority."),
        action("Disconnect", async () => {
          reset();
          $("modal").close();
          try {
            await current.wallet.features["standard:disconnect"]?.disconnect();
          } catch {
            /* disconnected locally */
          }
        }),
      );
      return;
    }
    const items = Object.entries(providers).map(([name, url]) => {
      const wallet = registry
        .get()
        .find(
          (w) =>
            w.name === name &&
            w.features["standard:connect"] &&
            w.features[sign],
        );
      if (!wallet) return external("Get " + name + " ↗", url);
      const b = action(name, async () => {
        busy(true);
        try {
          const { accounts } =
            await wallet.features["standard:connect"].connect();
          const selected = accounts.find(
            (a) => a.chains.includes(chain) && a.features.includes(sign),
          );
          check(
            selected,
            "Switch to an account with Solana devnet signing enabled.",
          );
          const versions = wallet.features[sign].supportedTransactionVersions;
          check(
            !versions || versions.includes(0),
            "Update your wallet to support Solana v0 transactions.",
          );
          const payer = selected.address;
          const max = wallet.features[sign].maxTransactionsPerRequest;
          const session = {
            wallet,
            name,
            payer,
            batch:
              Number.isSafeInteger(max) && max > 0 ? Math.min(max, 20) : 20,
            check() {
              check(
                active === session &&
                  wallet.accounts.some(
                    (a) =>
                      a.address === payer &&
                      a.chains.includes(chain) &&
                      a.features.includes(sign),
                  ),
                "Wallet disconnected or changed. Reconnect before continuing.",
              );
            },
            sign(bytes) {
              session.check();
              const account = wallet.accounts.find((a) => a.address === payer);
              return wallet.features[sign].signTransaction(
                ...bytes.map((transaction) => ({
                  account,
                  transaction,
                  chain,
                })),
              );
            },
          };
          active = session;
          stop = wallet.features["standard:events"]?.on("change", (event) => {
            if (event.accounts && event.accounts[0]?.address !== payer) {
              reset();
              if (!locked && $("modal").open) $("modal").close();
            }
          });
          session.check();
          $("wallet").textContent = short(payer);
          $("wallet").title = name + " · " + payer;
          $("modal").close();
        } catch (e) {
          reset();
          dialog("Connection stopped", p(e.message || "Wallet declined."));
          return;
        } finally {
          busy(false);
        }
        if (last) await review(last);
      });
      b.classList.add("provider", name.toLowerCase());
      b.append(el("span", "Connect →"));
      return b;
    });
    dialog(
      "Connect wallet",
      p(
        "Select a Solana wallet for devnet. Connecting shares your public address. Each signing request needs your approval.",
      ),
      ...items,
      p(
        "Already installed? Unlock the extension in this browser profile, enable devnet and refresh.",
      ),
    );
  }
  function receipt(d) {
    lastAttempt(d.program, null);
    const { elf, ...record } = d;
    dialog(
      "Devnet deployment verified",
      p(
        "Finalized at slot " +
          d.slot +
          ". Program bytes, upgrade authority and buffer closure match.",
      ),
      field("Program ID", d.program),
      field("Upgrade authority", d.payer),
      field("ELF SHA-256", d.sha256),
      external("View program ↗", explorer("address", d.program)),
      ...(d.signature
        ? [external("Deployment transaction ↗", explorer("tx", d.signature))]
        : []),
      action("Download receipt", () =>
        download("qorva-devnet.json", JSON.stringify(record, null, 2)),
      ),
    );
  }
  async function review(
    last,
    mapping = example,
    stepMode,
    feeOptIn = false,
    oneByOne = false,
  ) {
    if (locked) return;
    if (!active) return choose(last);
    busy(true);
    const wallet = active;
    dialog(
      "Preparing devnet deployment",
      p("Checking the vault program, account identities and devnet rent…"),
    );
    try {
      wallet.check();
      const response = await fetch(
        "./vault.bin" + new URL(import.meta.url).search,
      );
      check(response.ok, "SBF template unavailable.");
      const d = await prepare(
        await link(
          new Uint8Array(await response.arrayBuffer()),
          last,
          wallet.payer,
          mapping,
        ),
      );
      wallet.check();
      if (d.slot) return receipt(d);
      const previous = lastAttempt(d.program);
      const completed = d.total - d.count;
      const manual = el("input");
      manual.type = "checkbox";
      manual.checked = stepMode ?? !!previous?.startsWith("Signing timed out");
      const option = el("label", null, "step-mode");
      option.append(manual, "Wait for my click before each wallet request");
      const isSolflare = wallet.name === "Solflare";
      const priority = el("input");
      priority.type = "checkbox";
      priority.checked = isSolflare && feeOptIn;
      const feeOption = el("label", null, "step-mode");
      feeOption.append(
        priority,
        "Allow Solflare priority fees up to " +
          priorityCap +
          " lamports per transaction (optional)",
      );
      const single = el("input");
      single.type = "checkbox";
      single.checked = isSolflare && oneByOne;
      const singleOption = el("label", null, "step-mode");
      singleOption.append(
        single,
        "Request one transaction at a time in Solflare",
      );
      const networkHint = p(
        "Devnet only. If Solflare shows a network mismatch, cancel the request. Never switch to mainnet for this deployment.",
      );
      const hint = el("p");
      const normal = d.resume ? "Resume deployment" : "Deploy to devnet";
      const details = el("details");
      const area = el("textarea");
      area.value = JSON.stringify(mapping, null, 2);
      area.spellcheck = false;
      area.setAttribute("aria-label", "Public account mapping");
      details.append(
        el("summary", "Public accounts & build details"),
        field("Upload buffer", d.buffer),
        field("QIR SHA-256", d.qirHash),
        field("Policy SHA-256", d.policyHash),
        p(
          "Supply distinct public addresses for your vault. Voters must be signing wallets. Never paste secret keys.",
        ),
        area,
        action("Review new mapping", () => {
          try {
            const next = JSON.parse(area.value);
            review(last, next, manual.checked);
          } catch {
            area.setCustomValidity("Enter valid JSON.");
            area.reportValidity();
          }
        }),
      );
      const button = action(normal, async () => {
        if (locked) return;
        busy(true);
        const status = p("Checking wallet…"),
          bar = el("progress");
        bar.max = d.total;
        bar.value = completed;
        bar.setAttribute("aria-label", "Deployment progress");
        const clock = el("div", null, "field");
        const pageTitle = document.title;
        let advance = false;
        let interval;
        function clearPrompt() {
          clearInterval(interval);
          clock.textContent = "";
          document.title = pageTitle;
        }
        status.setAttribute("role", "status");
        dialog(
          "Deploying to devnet",
          status,
          bar,
          clock,
          field("Program ID", d.program),
          p(
            "Keep this tab open. You can resume with the same wallet, project and public accounts.",
          ),
        );
        try {
          const result = await publish(
            d,
            wallet,
            (label, n, count, signing) => {
              clearPrompt();
              const current = completed + n;
              status.textContent = label + " · " + current + "/" + d.total;
              bar.value = current;
              if (signing) {
                const until = Date.now() + walletWindow(wallet);
                document.title = "Approve in " + wallet.name + " · QORVA";
                const refresh = () => {
                  const seconds = Math.max(
                    0,
                    Math.ceil((until - Date.now()) / 1000),
                  );
                  clock.textContent =
                    "Check the " +
                    wallet.name +
                    " extension · " +
                    seconds +
                    "s left to sign. Approval is followed by network confirmation.";
                };
                refresh();
                interval = setInterval(refresh, 1000);
              }
            },
            {
              singleBatch: manual.checked,
              allowPriority: priority.checked,
              singles: single.checked,
            },
          );
          lastAttempt(d.program, null);
          if (result) receipt(result);
          else advance = true;
        } catch (e) {
          lastAttempt(d.program, pauseReason(e?.message || ""));
          dialog(
            "Deployment paused",
            p(e?.message || "The wallet declined."),
            p("Reopen this build to check on-chain progress before retrying."),
            ...(isSolflare ? [networkHint] : []),
            external("Inspect buffer ↗", explorer("address", d.buffer)),
            action("Check status", () =>
              review(
                last,
                mapping,
                manual.checked || /timed out/i.test(e?.message || ""),
                false,
                single.checked,
              ),
            ),
          );
        } finally {
          clearPrompt();
          busy(false);
        }
        if (advance)
          await review(last, mapping, true, priority.checked, single.checked);
      });
      single.onchange = manual.onchange = () => {
        const next = nextBatch(
          d,
          writeLimit(wallet, completed <= 1, single.checked),
        );
        button.textContent = manual.checked
          ? "Open " +
            wallet.name +
            " · " +
            next.size +
            (next.size === 1 ? " transaction" : " transactions")
          : normal;
        hint.textContent = manual.checked
          ? "Next step · " +
            next.label +
            ". No timer is running. Click when ready, then review the request in " +
            wallet.name +
            "."
          : "Wallet requests will open automatically after each batch confirms.";
      };
      manual.onchange();
      const estimate = d.cost + d.count * 5000;
      const extra = el("p");
      const updateCost = () => {
        const max = estimate + (priority.checked ? d.count * priorityCap : 0);
        button.disabled =
          d.balance < max || area.value !== JSON.stringify(mapping, null, 2);
        extra.textContent = priority.checked
          ? "Estimated total at the fee cap · " +
            sol(max) +
            (d.balance < max ? " · Insufficient balance" : "")
          : "Priority fee must be zero. Solflare may adjust the compute limit.";
      };
      area.oninput = () => {
        updateCost();
        area.setCustomValidity("");
      };
      priority.onchange = updateCost;
      updateCost();
      dialog(
        d.resume ? "Resume devnet deployment" : "Deploy to Solana devnet",
        p(
          "Publish an upgradeable program only. No token accounts are created or funded. Expect multiple wallet approvals. The IDE requests zero priority fees.",
        ),
        field(
          "On-chain progress",
          completed +
            "/" +
            d.total +
            (d.resume ? " · Existing upload found." : " · No upload found."),
        ),
        ...(previous ? [field("Last attempt in this tab", previous)] : []),
        field(wallet.name + " · payer, refund and upgrade authority", d.payer),
        field("Program ID", d.program),
        field("ELF SHA-256", d.sha256),
        field(
          "Estimated rent and base fees",
          sol(estimate) +
            " · " +
            d.count +
            (d.count === 1 ? " transaction" : " transactions in batches"),
        ),
        field("Wallet balance", sol(d.balance)),
        ...(button.disabled
          ? [el("p", "Insufficient devnet SOL for this deployment.", "bad")]
          : []),
        p(
          Object.keys(example).some(
            (k) => k !== "decimals" && mapping[k] === example[k],
          )
            ? "Demo addresses included. Replace the examples below to use your own vault after deployment."
            : "Using your public account mapping. Save a copy to resume later.",
        ),
        details,
        ...(isSolflare ? [feeOption, extra, singleOption, networkHint] : []),
        option,
        hint,
        button,
        action("Save public mapping", () =>
          download("qorva-accounts.json", JSON.stringify(mapping, null, 2)),
        ),
      );
    } catch (e) {
      dialog(
        "Review stopped",
        p(e.message),
        action("Review default accounts", () => review(last)),
      );
    } finally {
      busy(false);
    }
  }
  $("wallet").onclick = () => choose();
  return review;
}
