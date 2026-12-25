import { basicSetup } from "codemirror";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { indentWithTab } from "@codemirror/commands";
import {
  StreamLanguage,
  syntaxHighlighting,
  HighlightStyle,
} from "@codemirror/language";
import { tags } from "@lezer/highlight";
import {
  ArrowUpRight,
  SquareTerminal,
  BookOpen,
  Menu,
  CodeXml,
  RotateCcw,
  Download,
  Boxes,
  ChevronDown,
  Play,
  Pause,
  Rocket,
  Maximize2,
  Minimize2,
  Braces,
  Terminal,
  ShieldCheck,
  Copy,
  LockKeyhole,
  ArrowRight,
  X,
  FolderOpen,
  CircleCheck,
  CircleX,
} from "lucide";
import { scene } from "./stack.mjs";
import { wallets } from "./deploy.mjs";
const icons = {
  ArrowUpRight,
  SquareTerminal,
  BookOpen,
  Menu,
  CodeXml,
  RotateCcw,
  Download,
  Boxes,
  ChevronDown,
  Play,
  Pause,
  Rocket,
  Maximize2,
  Minimize2,
  Braces,
  Terminal,
  ShieldCheck,
  Copy,
  LockKeyhole,
  ArrowRight,
  X,
  FolderOpen,
  CircleCheck,
  CircleX,
};
const $ = (id) => document.getElementById(id);
function icon(name, size = 17) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  Object.entries({
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": 1.8,
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": "true",
  }).forEach(([k, v]) => svg.setAttribute(k, v));
  for (const [type, attrs] of icons[name]) {
    const node = document.createElementNS(svg.namespaceURI, type);
    for (const [key, value] of Object.entries(attrs))
      node.setAttribute(key, value);
    svg.append(node);
  }
  return svg;
}
document
  .querySelectorAll("[data-icon]")
  .forEach((el) =>
    el.replaceWith(
      icon(
        el.dataset.icon,
        el.closest("article,h2")
          ? 23
          : el.closest(".note,.tabs,.statusline")
            ? 15
            : 17,
      ),
    ),
  );
scene($("stack"), $("motion"), icon);
const nav = document.querySelector("nav");
$("menu").onclick = () =>
  $("menu").setAttribute("aria-expanded", nav.classList.toggle("show"));
function route() {
  const full = location.hash === "#ide";
  document.body.classList.toggle("focus", full);
  $("open").replaceChildren(
    full ? "Exit IDE" : "Open IDE",
    icon(full ? "Minimize2" : "ArrowUpRight"),
  );
  $("open").href = full ? "#playground" : "#ide";
  $("expand").href = $("open").href;
  $("expand").replaceChildren(icon(full ? "Minimize2" : "Maximize2"));
  $("expand").title = full ? "Collapse IDE" : "Expand IDE";
  $("expand").setAttribute("aria-label", $("expand").title);
  nav.classList.remove("show");
  $("menu").setAttribute("aria-expanded", "false");
  requestAnimationFrame(() => {
    if (full || location.hash === "#home") window.scrollTo(0, 0);
    else if (location.hash) $(location.hash.slice(1))?.scrollIntoView();
  });
}
window.addEventListener("hashchange", route);
const grammar = StreamLanguage.define({
  token(s) {
    if (s.eatSpace()) return null;
    if (s.match(/^\/\/.*/)) return "comment";
    if (s.match(/^"(?:[^"\\]|\\.)*"/)) return "string";
    if (s.match(/^\d+/)) return "number";
    if (
      s.match(
        /^(module|fn|let|return|if|else|repeat|effects|guard|match|mut|pub|const|use|impl|struct|enum|true|false)\b/,
      )
    )
      return "keyword";
    if (s.match(/^[A-Z]\w*/)) return "typeName";
    if (s.match(/^[a-z_]\w*(?=\()/)) return "function(variableName)";
    if (s.match(/^[a-z_]\w*/)) return "variableName";
    s.next();
    return null;
  },
});
const style = HighlightStyle.define([
  { tag: tags.comment, color: "#94a9a5" },
  { tag: tags.string, color: "#a9ddff" },
  { tag: tags.keyword, color: "#c49cff" },
  { tag: tags.number, color: "#ffc788" },
  { tag: tags.typeName, color: "#8edbff" },
  { tag: tags.function(tags.variableName), color: "#72efbd" },
  { tag: tags.variableName, color: "#d6e1ed" },
]);
let mode = "source",
  side = "output",
  project,
  last,
  worker,
  timer,
  states = {},
  editor;
function activeVoters() {
  return [...document.querySelectorAll("#votes input:checked")].map(
    (el) => el.value,
  );
}
function emptyExample(name) {
  const file = name === "denied" ? "guarded" : name;
  const source = EXAMPLES[file + ".qorva"];
  return {
    name,
    source:
      name === "denied"
        ? source.replace(" guard(treasury, quorum)", "")
        : source,
    policy: EXAMPLES["treasury.json"],
    voters: ["guardian", "backup"],
  };
}
function save() {
  try {
    localStorage.setItem("qorva:v1:" + project.name, JSON.stringify(project));
    localStorage.setItem("qorva:last", project.name);
    $("save").textContent = "Saved locally";
  } catch {
    $("save").textContent = "Session only";
  }
}
function valid(p) {
  return (
    p &&
    ["guarded", "solana", "bounded", "denied"].includes(p.name) &&
    typeof p.source === "string" &&
    typeof p.policy === "string" &&
    p.source.length < 100000 &&
    p.policy.length < 100000 &&
    Array.isArray(p.voters) &&
    new Set(p.voters).size === p.voters.length &&
    p.voters.every((v) => ["owner", "guardian", "backup"].includes(v))
  );
}
function read(name) {
  try {
    const p = JSON.parse(localStorage.getItem("qorva:v1:" + name));
    if (valid(p)) return p;
  } catch {}
  return emptyExample(name);
}
function show(p) {
  project = p;
  states = {};
  mode = "source";
  last = null;
  $("example").value = p.name;
  $("source").querySelector("span").textContent = p.name + ".qorva";
  document
    .querySelectorAll("#votes input")
    .forEach((el) => (el.checked = p.voters.includes(el.value)));
  save();
  setTab("source");
  selectSide("output");
  run();
}
const modes = ["source", "policy", "ir", "rust"];
function displayIR(raw) {
  // Preserve exact i64 literal text when JSON would round it.
  let safe = true;
  const ir = JSON.parse(raw, (_, value) => {
    if (typeof value === "number" && !Number.isSafeInteger(value)) safe = false;
    return value;
  });
  return safe ? JSON.stringify(ir, null, 2) : raw;
}
function doc(name) {
  if (name === "ir")
    return last?.qir
      ? displayIR(last.qir)
      : "Run a valid contract to inspect its QIR.";
  if (name === "rust")
    return (
      last?.target?.rust ||
      "Run an eligible guarded vault to inspect generated Rust."
    );
  return project[name];
}
function create(name) {
  const readOnly = name === "ir" || name === "rust";
  return EditorState.create({
    doc: doc(name),
    extensions: [
      basicSetup,
      keymap.of([indentWithTab]),
      grammar,
      syntaxHighlighting(style),
      EditorView.lineWrapping,
      EditorState.readOnly.of(readOnly),
      EditorView.editable.of(!readOnly),
      EditorView.contentAttributes.of({
        "aria-label": name + " editor",
        spellcheck: "false",
      }),
      EditorView.updateListener.of((update) => {
        if (update.selectionSet || update.docChanged) {
          const pos = update.state.selection.main.head,
            line = update.state.doc.lineAt(pos);
          $("cursor").textContent =
            "Ln " + line.number + ", Col " + (pos - line.from + 1);
        }
        if (update.docChanged && !readOnly) {
          project[name] = update.state.doc.toString();
          save();
          invalidate();
        }
      }),
    ],
  });
}
function setTab(name) {
  if (editor && states[mode]) states[mode] = editor.state;
  mode = name;
  if (!states[name] || ["rust", "ir"].includes(name))
    states[name] = create(name);
  if (!editor)
    editor = new EditorView({ state: states[name], parent: $("editor") });
  else editor.setState(states[name]);
  editor.scrollDOM.tabIndex = 0;
  editor.scrollDOM.setAttribute("aria-label", name + " code scroll area");
  editor.scrollDOM.setAttribute("role", "region");
  const pos = editor.state.selection.main.head,
    line = editor.state.doc.lineAt(pos);
  $("cursor").textContent =
    "Ln " + line.number + ", Col " + (pos - line.from + 1);
  for (const k of modes) $(k).setAttribute("aria-pressed", k === name);
}
for (const name of modes) $(name).onclick = () => setTab(name);
function selectSide(next) {
  side = next;
  for (const k of ["output", "checks"])
    $(k).setAttribute("aria-pressed", k === next);
  render();
}
for (const k of ["output", "checks"]) $(k).onclick = () => selectSide(k);
function el(tag, text, style) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  if (style) node.className = style;
  return node;
}
function badge(ok, text) {
  const b = el("span", null, "badge" + (ok ? "" : " bad"));
  b.append(icon(ok ? "CircleCheck" : "CircleX", 15), text);
  return b;
}
function line(a, b, cl = "outhead") {
  const row = el("div", null, cl);
  row.append(a, b);
  return row;
}
function details(f) {
  const item = el("details"),
    head = el("summary");
  head.append(
    f.property,
    el("span", (f.scenario || "global").replaceAll("_", " ")),
    badge(f.status === "CHECKED", f.status),
  );
  item.append(
    head,
    el(
      "p",
      f.reason + " · " + f.explored + " of " + f.bound + " states explored",
    ),
  );
  if (f.trace?.length || (f.trace && !Array.isArray(f.trace)))
    item.append(el("pre", JSON.stringify(f.trace, null, 2)));
  return item;
}
function bar(title, amount, max, accent = false) {
  const track = el("div", null, accent ? "bar blue" : "bar"),
    fill = el("div");
  fill.style.width =
    Math.max(0, Math.min(100, (amount / Math.max(1, max)) * 100)) + "%";
  track.append(fill);
  return [line(title, el("b", String(amount)), "metric"), track];
}
function render() {
  const out = $("result"),
    dash = $("dashboard"),
    r = last;
  out.replaceChildren();
  dash.replaceChildren();
  $("panel").scrollTop = 0;
  $("votes").hidden = side === "checks" || r?.kind === "scalar";
  $("report").disabled = !r?.report;
  $("deploy").disabled = !(r?.target && r.receipt && r.passed);
  $("deploy").title = $("deploy").disabled
    ? "Run a passing vault with quorum first"
    : "Review devnet deployment";
  const checks = r?.findings ?? [],
    passed = checks.filter((f) => f.status === "CHECKED").length;
  $("count").textContent = checks.length ? passed + "/" + checks.length : "";
  $("summary").textContent =
    r?.kind === "scalar"
      ? "This scalar program uses no vault policy."
      : !checks.length
        ? "Run a valid vault to inspect approval scenarios."
        : "Results for " +
          project.name +
          ".qorva · " +
          r.sourceHash.slice(0, 12) +
          " · " +
          checks.reduce((a, b) => a + b.explored, 0) +
          " states explored";
  if (checks.length) {
    const box = el("div", null, "dash"),
      score = el("div", null, "score"),
      dial = el("div", null, "dial");
    dial.style.setProperty("--angle", (360 * passed) / checks.length + "deg");
    const total = el("div", passed + " / " + checks.length);
    total.append(el("small", "checks passed"));
    dial.append(total);
    score.append(
      dial,
      badge(r.passed, r.passed ? "Policy checked" : "Review required"),
    );
    const list = el("div", null, "list");
    list.append(...checks.map(details));
    box.append(score, list);
    dash.append(box);
  }
  if (!r) {
    out.append(
      el("p", worker ? "Checking project…" : "Run to refresh results."),
    );
    return;
  }
  if (r.error) {
    out.append(
      badge(false, r.error.code),
      el("p", r.error.message),
      el(
        "p",
        r.error.line
          ? "Line " + r.error.line + ", column " + r.error.column
          : "",
      ),
    );
    return;
  }
  if (side === "checks") {
    if (checks.length) out.append(...checks.map(details));
    else out.append(el("p", "Select a guarded vault to run security checks."));
    return;
  }
  if (r.kind === "scalar") {
    out.append(
      badge(true, "Execution complete"),
      el("pre", "Returned " + r.value),
    );
    return;
  }
  if (!r.passed) {
    const f = checks.find((c) => c.status !== "CHECKED");
    out.append(badge(false, "Policy blocked"), el("p", f.reason), details(f));
    out.lastChild.open = true;
    return;
  }
  if (r.rejection) {
    out.append(
      badge(false, r.rejection.code + " · Rolled back"),
      el("p", r.rejection.message),
      el("p", "The simulated balances are unchanged."),
    );
    return;
  }
  const b = r.receipt.balances,
    initial = JSON.parse(project.policy);
  out.append(
    line("Simulation", badge(true, "Committed")),
    el(
      "p",
      r.receipt.event
        ? "Transferred " +
            r.receipt.event.amount +
            " units to account " +
            r.receipt.event.destination +
            "."
        : "Completed without a transfer.",
    ),
    ...bar("Source", b.source, b.source + b.destination),
    ...bar("Destination", b.destination, b.source + b.destination),
    ...bar("Budget remaining", b.remaining, initial.vault.budget, true),
  );
  if (r.targetError) out.append(el("p", r.targetError.message, "bad"));
  const receipt = el("details");
  receipt.append(
    el("summary", "Execution receipt"),
    el("pre", JSON.stringify(r.receipt, null, 2)),
  );
  out.append(receipt);
}
function invalidate() {
  clearTimeout(timer);
  worker?.terminate();
  worker = null;
  last = null;
  $("engine").textContent = "Changes pending";
  render();
}
function run() {
  invalidate();
  $("engine").textContent = "Compiling";
  const job = (worker = new Worker(
    "./worker.js" + new URL(import.meta.url).search,
    { type: "module" },
  ));
  const finish = (result) => {
    if (job !== worker) return;
    job.terminate();
    worker = null;
    clearTimeout(timer);
    last = result;
    $("engine").textContent = result.error ? "Check failed" : "Compiler ready";
    if (mode === "ir" || mode === "rust") setTab(mode);
    render();
  };
  timer = setTimeout(
    () =>
      finish({
        error: { code: "TIMEOUT", message: "Compiler time limit reached." },
      }),
    12000,
  );
  job.onerror = () =>
    finish({
      error: {
        code: "ENGINE",
        message: "Could not start the compiler. Reload the page.",
      },
    });
  job.onmessage = (e) => finish(e.data);
  job.postMessage({
    source: project.source,
    policy: project.policy,
    voters: project.voters,
  });
  render();
}
$("example").onchange = (e) => show(read(e.target.value));
$("votes").onchange = () => {
  project.voters = activeVoters();
  save();
  run();
};
$("run").onclick = () => {
  selectSide("output");
  run();
};
window.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && !$("modal").open) {
    e.preventDefault();
    $("run").click();
  }
});
$("close").onclick = () => $("modal").close();
function dialog(title, ...children) {
  $("dialogTitle").textContent = title;
  $("content").replaceChildren(...children);
  if (!$("modal").open) $("modal").showModal();
}
function action(label, handler) {
  const b = el("button", label, "btn");
  b.onclick = handler;
  return b;
}
$("reset").onclick = () =>
  dialog(
    "Restore example?",
    el("p", "Replace the current source and policy with the original example."),
    action("Restore", () => {
      $("modal").close();
      show(emptyExample(project.name));
    }),
  );
function download(name, data) {
  const url = URL.createObjectURL(
    new Blob([data], { type: "application/json" }),
  );
  const a = el("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 5000);
}
$("download").onclick = () =>
  download(project.name + "-project.json", JSON.stringify(project, null, 2));
$("report").onclick = () =>
  download(project.name + "-review.json", last.report);
$("copy").onclick = async () => {
  try {
    await navigator.clipboard.writeText(editor.state.doc.toString());
    $("save").textContent = "Copied";
  } catch {
    $("save").textContent = "Select text to copy";
  }
};
function openImport(data) {
  if (!valid(data)) throw Error("Invalid project");
  const p = {
    name: data.name,
    source: data.source,
    policy: data.policy,
    voters: data.voters,
  };
  dialog(
    "Open project?",
    el(
      "p",
      "Replace the " +
        p.name +
        " workspace with this project. Review its source before deployment.",
    ),
    action("Open project", () => {
      $("modal").close();
      show(p);
      location.hash = "ide";
    }),
  );
}
$("import").onclick = () => $("file").click();
$("file").onchange = async (e) => {
  try {
    const file = e.target.files[0];
    if (file.size > 400000) throw Error();
    openImport(JSON.parse(await file.text()));
  } catch {
    dialog("Import failed", el("p", "Choose a QORVA project JSON file."));
  }
  e.target.value = "";
};
const deploy = wallets({ el, dialog, action, $, download });
$("deploy").onclick = () => deploy(last);
let first = "guarded";
try {
  const stored = localStorage.getItem("qorva:last");
  if (["guarded", "solana", "bounded", "denied"].includes(stored))
    first = stored;
} catch {}
show(read(first));
if (location.hash.startsWith("#import=")) {
  const hash = location.hash.slice(8);
  history.replaceState(null, "", "#ide");
  try {
    openImport(JSON.parse(decodeURIComponent(hash)));
  } catch {
    dialog("Invalid project", el("p", "Import a downloaded project instead."));
  }
}
route();
