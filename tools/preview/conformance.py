"""Exercise the release CLI, differential oracle, malformed inputs and backend artifacts."""
import argparse
import json
import os
from pathlib import Path
import random
import subprocess
import tempfile

from rebuild import BUNDLE, ROOT, SOURCE, POLICY, compare, generate, inventory, require

PORTABLE = ("wasm/program.wasm", "wasm/program.qir.json", "solana/program.qir.json",
            "solana/src/lib.rs", "solana/Cargo.toml", "solana/Cargo.lock")


def invoke(cli, args, code):
    p = subprocess.run([cli, *args, "--json"], cwd=ROOT, capture_output=True, timeout=20)
    require(p.returncode == code and not p.stderr, (args, p.returncode, p.stderr[:300]))
    record = json.loads(p.stdout)
    require(record["schema_version"] == 1, "CLI schema")
    return record


def corpus(cli, root, seed, count):
    rng = random.Random(seed)
    source = root / "case.qorva"
    for n in range(count):
        x, y, z = (rng.randint(1, 10000) for _ in range(3))
        a, b = rng.randint(1, 20), rng.randint(1, 20)
        expression = f"({x} - {y}) * ({z} + {a}) + {b}"
        answer = (x - y) * (z + a) + b
        source.write_bytes(("module trial fn main()->Int{return " + expression + "}").encode())
        record = invoke(cli, ["differential", source], 0)
        require(record["status"] == "matched" and record["reference"] == record["wasm"] ==
                {"status": "returned", "value": answer}, f"oracle mismatch seed={seed} case={n}")
        source.write_bytes(source.read_bytes() + bytes([rng.choice([0, 1, 2, 3, 4, 5, 6, 7])]))
        denied = invoke(cli, ["check", source], 1)
        require(denied["diagnostic"]["code"] == "E_LEX", f"lexer seed={seed} case={n}")


def run(cli, seed, count):
    require(1 <= count <= 10000, "count bounds")
    with tempfile.TemporaryDirectory(prefix="qorva-conformance-") as tmp:
        root = Path(tmp)
        a, b = root / "first", root / "distinct-path"
        for path in (a, b):
            path.mkdir()
            generate(ROOT, cli, path)
        expected = [*BUNDLE, "review.json"]
        hashes = inventory(a, expected)
        compare(hashes, inventory(b, expected))
        golden = json.loads((ROOT / "docs/evidence/m9-rebuild.json").read_bytes())["artifacts"]
        compare({k: golden[k] for k in PORTABLE}, {k: hashes[k] for k in PORTABLE})
        # Retain an unmodified control while rejecting drift in each sensitive component.
        for name, data, error in [
            ("program.wasm", b"\x00asm", "W_INVALID"),
            ("manifest.json", b"{}", "W_BINDING"),
            ("program.qir.json", b'{"schema":', "Q_FORMAT"),
        ]:
            file = b / "wasm" / name
            file.write_bytes(data)
            row = invoke(cli, ["validate", SOURCE, b / "wasm", "--policy", POLICY], 6)
            require(row["diagnostic"]["code"] == error, row)
            file.write_bytes((a / "wasm" / name).read_bytes())
        compare(hashes, inventory(b, expected))
        corpus(cli, root, seed, count)
    print(f"Matched 9 regenerated files, {len(PORTABLE)} portable hashes, 3 tamper rejections, "
          f"{count} arithmetic and {count} malformed cases (seed {seed})")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release" /
                        ("qorva.exe" if os.name == "nt" else "qorva"))
    parser.add_argument("--seed", type=int, default=90817)
    parser.add_argument("--cases", type=int, default=32)
    args = parser.parse_args()
    run(args.binary.resolve(strict=True), args.seed, args.cases)
