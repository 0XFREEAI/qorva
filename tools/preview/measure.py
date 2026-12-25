"""Measure validated, fresh-process workloads. All samples include startup."""
import argparse
import json
import math
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile
import time

from rebuild import ROOT, SOURCE, POLICY, digest, inputs, require, source_hash, write


def summary(times):
    require(times and all(type(t) is int and t > 0 for t in times), "invalid samples")
    ordered = sorted(times)
    return {"min": min(times), "median": statistics.median(times),
            "p95": ordered[math.ceil(0.95 * len(times)) - 1], "max": max(times)}


def machine():
    cpu = platform.processor()
    memory = None
    if platform.system() == "Linux":
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                cpu = line.split(":", 1)[1].strip()
                break
        memory = int(Path("/proc/meminfo").read_text().splitlines()[0].split()[1]) * 1024
    elif os.name == "nt":
        cpu = os.environ.get("PROCESSOR_IDENTIFIER", cpu)
    return dict(cpu=cpu, logical_cpus=os.cpu_count(), visible_memory_bytes=memory,
                platform=platform.platform(), arch=platform.machine(), python=platform.python_version(),
                rustc=subprocess.check_output(["rustc", "-V"], cwd=ROOT, text=True).strip(),
                node=subprocess.check_output(["node", "-v"], text=True).strip())


def invoke(argv, expected=0, payload=None):
    start = time.perf_counter_ns()
    result = subprocess.run(argv, input=payload, capture_output=True, cwd=ROOT, timeout=60)
    duration = time.perf_counter_ns() - start
    require(result.returncode == expected and not result.stderr,
            (argv, result.returncode, result.stderr[:400]))
    return json.loads(result.stdout), duration


def workloads(path, temp):
    ext = ".exe" if os.name == "nt" else ""
    cli = path / ("qorva" + ext)
    host = path / ("qorva-agent" + ext)
    template = json.loads((ROOT / "docs/evidence/m8-localnet.json").read_bytes())
    agent = [host, "operator", temp / "ledger.sqlite"]
    invoke(agent, payload=json.dumps(dict(command="init", policy=template["policy"])).encode())
    approve = ["--policy", POLICY, "--approve", "guardian,backup", "--trust-host"]
    wasm = temp / "guarded"
    invoke([cli, "build", SOURCE, "--target", "wasm", "--out", wasm, "--policy", POLICY, "--json"])
    paid = {"source": 75, "destination": 25, "remaining": 35}
    cases = {
        "scalar": (["run", "examples/hello.qorva"], 0,
                   lambda r: r["status"] == "returned" and r["value"] == 42),
        "guarded": (["simulate", SOURCE, *approve], 0,
                    lambda r: r["status"] == "committed" and r["receipt"]["event"]["amount"] == 25),
        "policy": (["verify", SOURCE, POLICY], 0, lambda r: r["status"] == "checked" and
                   len(r["properties"]) == 8 and all(p["status"] == "CHECKED" for p in r["properties"])),
        "denied": (["simulate", SOURCE, "--policy", POLICY, "--approve", "owner", "--trust-host"], 3,
                   lambda r: r["diagnostic"]["code"] == "R_GUARD"),
        "migration": (["diff", SOURCE, POLICY, SOURCE, "examples/treasury-v2.json"], 0,
                      lambda r: r["status"] == "eligible" and r["difference"]["masks_checked"] == 8),
        "wasm": (["run-wasm", SOURCE, wasm, *approve], 0,
                 lambda r: r["status"] == "executed" and r["wasm"]["balances"] == paid),
        "differential": (["differential", SOURCE, *approve], 0, lambda r: r["status"] == "matched"
                         and r["reference"] == r["wasm"] and r["wasm"]["balances"] == paid),
    }
    names = [*cases, "proposal", "qday_fresh", "qday_retained"]

    def sample(name, index):
        if name in cases:
            args, code, test = cases[name]
            row, elapsed = invoke([cli, *args, "--json"], code)
            require(row["schema_version"] == 1 and test(row), name)
        elif name == "proposal":
            intent = dict(template["operation"]["intent"], expires_at=int(time.time()) + 300,
                          nonce=index + 1)
            data = json.dumps(dict(command="propose", intent=intent)).encode()
            row, elapsed = invoke([host, "propose", agent[-1]], payload=data)
            require(row["changed"] and row["operation"]["phase"] == "proposed"
                    and row["operation"]["intent"] == intent, name)
        else:
            case = name.removeprefix("qday_")
            fixture = ROOT / "adapters/qday/fixtures" / (case + ".json")
            row, elapsed = invoke(["node", "adapters/qday/verify.mjs", fixture])
            require(row["evidenceSha256"] == digest(fixture.read_bytes())
                    and row["originalInRecovery"] is False and row["scope"].startswith("offline"), name)
        return elapsed
    return names, sample, {f.name: digest(f.read_bytes()) for f in (cli, host)}


def validate(report):
    require(report["schema"] == 1 and report["unit"] == "ns" and
            3 <= report["samples"] <= 1000 and 1 <= report["warmups"] <= 50, "method")
    require(set(report["workloads"]) == {"scalar", "guarded", "policy", "denied", "migration",
            "wasm", "differential", "proposal", "qday_fresh", "qday_retained"}, "workload set")
    for case, record in report["workloads"].items():
        require(len(record["samples_ns"]) == report["samples"] and
                summary(record["samples_ns"]) == record["summary_ns"], case)


def measure(binary_dir, samples, warmups, out):
    require(not out.exists() and 3 <= samples <= 1000 and 1 <= warmups <= 50, "new output or bounds")
    fingerprint = source_hash(inputs())
    env = machine()
    with tempfile.TemporaryDirectory(prefix="qorva-measure-") as tmp:
        names, sample, binaries = workloads(binary_dir, Path(tmp))
        data = {name: [] for name in names}
        for index in range(samples + warmups):
            offset = index % len(names)
            for name in names[offset:] + names[:offset]:
                elapsed = sample(name, index)
                if index >= warmups:
                    data[name].append(elapsed)
    evidence = dict(schema=1, unit="ns", machine=env, samples=samples, warmups=warmups,
                    profile="release, one process per invocation, rotated order, offline",
                    source_sha256=fingerprint, binaries=binaries, inputs=workload_hashes(),
                    workloads={key: dict(samples_ns=v, summary_ns=summary(v)) for key, v in data.items()})
    validate(evidence)
    require(source_hash(inputs()) == fingerprint, "build inputs changed")
    write(out, evidence)
    for name, values in data.items():
        s = summary(values)
        print(f"{name:16} median {s['median']/1e6:9.3f} ms  p95 {s['p95']/1e6:9.3f} ms")


def workload_hashes():
    paths = ["examples/hello.qorva", SOURCE, POLICY, "examples/treasury-v2.json",
             "docs/evidence/m8-localnet.json", "adapters/qday/package-lock.json",
             "adapters/qday/fixtures/fresh.json", "adapters/qday/fixtures/retained.json",
             "tools/preview/measure.py"]
    paths.extend(p.relative_to(ROOT).as_posix() for p in sorted((ROOT / "adapters/qday").glob("*.mjs")))
    return {p: digest((ROOT / p).read_bytes().replace(b"\r\n", b"\n")) for p in paths}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/release")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--samples", type=int, default=31)
    parser.add_argument("--warmups", type=int, default=3)
    args = parser.parse_args()
    require(shutil.which("node"), "Node required")
    measure(args.bin_dir.resolve(), args.samples, args.warmups, args.out)
