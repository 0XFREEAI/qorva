"""Offline inventory of the three production lockfiles and online advisory gate."""
import argparse
import base64
import json
import re
import subprocess
import tomllib
from urllib.parse import urlparse

from rebuild import ROOT, digest, require, write

REPORT = ROOT / "docs/evidence/m9-dependencies.json"
HOST = "Cargo.lock"
VAULT = "crates/qorva/src/solana/program.lock"
NODE = "adapters/qday/package-lock.json"


def rust(data, allowed):
    local = set()
    rows = []
    for package in data["package"]:
        name, version = package["name"], package["version"]
        if "source" not in package:
            require(name in allowed and name not in local, f"unapproved local crate {name}")
            local.add(name)
            continue
        require(package["source"] == "registry+https://github.com/rust-lang/crates.io-index",
                f"unapproved source for {name}")
        require(re.fullmatch("[0-9a-f]{64}", package["checksum"]), f"missing checksum for {name}")
        rows.append(dict(name=name, version=version, sha256=package["checksum"]))
    require(local == allowed and rows, "crate set")
    return rows


def npm(data):
    rows = []
    require(data["lockfileVersion"] == 3, "npm lock version")
    for name, package in data["packages"].items():
        if not name:
            continue
        url = urlparse(package["resolved"])
        require(url.scheme == "https" and url.netloc == "registry.npmjs.org" and not url.query
                and not url.fragment and url.path.endswith(".tgz"), f"unapproved npm source {name}")
        alg, checksum = package["integrity"].split("-", 1)
        require(alg == "sha512" and len(base64.b64decode(checksum, validate=True)) == 64,
                f"missing integrity for {name}")
        rows.append(dict(path=name, version=package["version"], integrity=package["integrity"]))
    require(rows, "empty npm lock")
    return rows


def inventory():
    locks = {}
    for path, local in [(HOST, {"qorva", "qorva-cli", "qorva-agent"}), (VAULT, {"qorva-vault"}),
                        (NODE, None)]:
        data = (ROOT / path).read_bytes().replace(b"\r\n", b"\n")
        packages = rust(tomllib.loads(data.decode()), local) if local else npm(json.loads(data))
        locks[path] = dict(sha256=digest(data), entries=len(packages), packages=packages)
    return dict(schema=1, scope="external lock entries including target-specific packages", locks=locks)


def audit():
    version = subprocess.check_output(["cargo", "audit", "--version"], cwd=ROOT, text=True)
    require(version.strip().endswith(" 0.23.0"), "install cargo-audit 0.23.0")
    for path in (HOST, VAULT):
        args = ["cargo", "audit", "--file", path]
        if path == VAULT:
            args.append("--no-fetch")
        subprocess.run(args, cwd=ROOT, check=True, timeout=300)
        row = json.loads(subprocess.check_output([*args, "--json"] + ([] if path == VAULT
                              else ["--no-fetch"]), cwd=ROOT, timeout=300))
        warnings = {(kind, item["advisory"]["id"], item["package"]["name"], item["package"]["version"])
                    for kind, entries in row["warnings"].items() for item in entries}
        known = {("unmaintained", "RUSTSEC-2025-0141", "bincode", "1.3.3")} if path == VAULT else set()
        require(not warnings - known and row["vulnerabilities"]["count"] == 0,
                f"review new advisories in {path}: {warnings - known}")
    subprocess.run(["npm", "audit", "--audit-level=low"], cwd=ROOT / "adapters/qday",
                   check=True, timeout=180)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--audit", action="store_true")
    args = parser.parse_args()
    current = inventory()
    if args.write:
        write(REPORT, current)
    require(json.loads(REPORT.read_bytes()) == current, "dependency inventory drift")
    for key, record in current["locks"].items():
        print(key, record["entries"], "external entries", flush=True)
    if args.audit:
        audit()
