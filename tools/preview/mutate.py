"""Bounded, seeded mutation tests for the three JSON admission boundaries."""
import argparse
import json
import os
from pathlib import Path
import random
import subprocess
import tempfile

from conformance import invoke
from rebuild import POLICY, ROOT, SOURCE, require


def damage(data, rng, case):
    # Each mutation makes a JSON document invalid. Retain the seed and index for replay.
    if case % 3 == 0:
        return data[:rng.randrange(len(data))]
    if case % 3 == 1:
        n = rng.randrange(len(data))
        return data[:n] + b"\x00" + data[n:]
    return data + rng.choice((b"[]", b"{}", b"false", b"0"))


def run(directory, seed, count):
    require(1 <= count <= 10000, "bounded case count")
    rng = random.Random(seed)
    suffix = ".exe" if os.name == "nt" else ""
    cli = directory / ("qorva" + suffix)
    host = directory / ("qorva-agent" + suffix)
    policy = (ROOT / POLICY).read_bytes().strip()
    proposal = json.dumps({"command": "propose", "intent": json.loads(
        (ROOT / "docs/evidence/m8-localnet.json").read_bytes())["operation"]["intent"]}).encode()
    with tempfile.TemporaryDirectory(prefix="qorva-mutation-") as temp:
        root = Path(temp)
        bundle = root / "bundle"
        invoke(cli, ["build", SOURCE, "--target", "wasm", "--out", bundle, "--policy", POLICY], 0)
        ir = bundle / "program.qir.json"
        original = ir.read_bytes().strip()
        rules = root / "policy.json"
        for n in range(count):
            case = f"seed={seed} iteration={n}"
            rules.write_bytes(damage(policy, rng, n))
            result = invoke(cli, ["verify", SOURCE, rules], 6)
            require(result["diagnostic"]["code"] == "E_POLICY", ("policy", case, result))
            ir.write_bytes(damage(original, rng, n))
            result = invoke(cli, ["validate", SOURCE, bundle, "--policy", POLICY], 6)
            require(result["diagnostic"]["code"] == "Q_FORMAT", ("QIR", case, result))
            attempt = subprocess.run([host, "propose", root / "never.sqlite"],
                                     input=damage(proposal, rng, n), capture_output=True, timeout=10)
            require(attempt.returncode == 2 and not attempt.stderr and
                    json.loads(attempt.stdout) == {"schema": 1, "error": "invalid_json"},
                    ("proposal", case))
        require(not (root / "never.sqlite").exists(), "unexpected ledger")
        ir.write_bytes(original)
        invoke(cli, ["validate", SOURCE, bundle, "--policy", POLICY], 0)
    print(f"Rejected {3 * count} malformed policy, QIR and agent inputs (seed {seed})")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/release")
    parser.add_argument("--seed", type=int, default=90817)
    parser.add_argument("--cases", type=int, default=32)
    args = parser.parse_args()
    run(args.bin_dir.resolve(), args.seed, args.cases)
