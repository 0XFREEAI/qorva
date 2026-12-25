"""Exercise the actual binary and parse its JSON through a separate implementation."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
os.chdir(ROOT)
subprocess.run(["cargo", "build", "--locked", "--bin", "qorva"], check=True)
BIN = ROOT / "target" / "debug" / ("qorva.exe" if os.name == "nt" else "qorva")


def check(args, exit_code, status, code=None):
    p = subprocess.run(
        [str(BIN), *args, "--json"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="strict",
    )
    assert p.returncode == exit_code, (args, p.returncode, p.stderr)
    assert not p.stderr, p.stderr
    out = json.loads(p.stdout)
    assert out["schema_version"] == 1 and out["status"] == status, out
    if code:
        assert out["diagnostic"]["code"] == code, out
    return out


assert check(["run", "examples/hello.qorva"], 0, "returned")["value"] == 42
assert check(["run", "examples/bounded.qorva"], 0, "returned")["value"] == 42
assert check(["run", "examples/boolean.qorva"], 0, "returned")["value"] is True
check(["check", "conformance/overflow.qorva"], 0, "checked")
check(["run", "conformance/overflow.qorva"], 3, "error", "R_OVERFLOW")
check(["check", "conformance/immutable.qorva"], 1, "error", "E_IMMUTABLE")
check(["check", "conformance/recursive.qorva"], 1, "error", "E_RECURSION")
check(["build", "--target", "solana"], 2, "error", "E_USAGE")
check(["run", "missing.qorva"], 4, "error", "E_INPUT")
with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp) / 'quote " and unicode Ω.qorva'
    # Quotes are illegal in Windows filenames, so use a different escape there.
    if os.name == "nt":
        p = Path(tmp) / "unicode Ω.qorva"
    p.write_text("module t fn main()->Int{return false}", encoding="utf-8")
    out = check(["check", str(p)], 1, "error", "E_TYPE")
    assert out["diagnostic"]["file"] == str(p)
    p.write_bytes(b"\xff\xfe")
    check(["check", str(p)], 4, "error", "E_INPUT")
    p.write_bytes(b" " * 262145)
    check(["check", str(p)], 4, "error", "E_INPUT")
print("CLI conformance passed: real execution, rejection, JSON, exit codes and bounded input")
