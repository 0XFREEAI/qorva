"""Exercise the actual binary and parse its JSON through a separate implementation."""
import hashlib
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
check(["check", "examples/vault.qorva"], 0, "checked")
check(["run", "examples/vault.qorva"], 3, "error", "R_PROFILE")
check(["simulate", "examples/hello.qorva"], 3, "rolled_back", "R_PROFILE")
check(["simulate", "conformance/double_move.qorva"], 1, "error", "E_MOVE")
commit = check(["simulate", "examples/vault.qorva"], 0, "committed")
assert commit["value"] == 25 and commit["obligations"] == []
assert commit["balances"] == {"source": 75, "destination": 25, "remaining": 35}
assert commit["events"] == [{
    "source": 1, "destination": 2, "asset": 7, "amount": 25,
    "principal": 42, "version": 1, "domain": 10, "epoch": 0,
}]
for name, exit_code, code in [
    ("rollback", 5, "G_ERR"),
    ("wrong_destination", 3, "R_DESTINATION"),
]:
    rollback = check(["simulate", f"conformance/{name}.qorva"], exit_code, "rolled_back", code)
    assert rollback["balances"] == {"source": 100, "destination": 0, "remaining": 60}
    assert rollback["events"] == rollback["obligations"] == []
    assert "value" not in rollback

guarded = "examples/guarded.qorva"
policy = "examples/treasury.json"
weak = "conformance/weak_quorum.json"
verified = check(["verify", guarded, policy], 0, "checked")
abi = verified["security_abi"]
assert abi["program_sha256"] and abi["qir"] is None
for field, path in [
    ("source_sha256", Path(guarded)),
    ("policy_sha256", Path(policy)),
    ("host_executable_sha256", BIN),
    ("lockfile_sha256", Path("Cargo.lock")),
]:
    assert abi[field] == hashlib.sha256(path.read_bytes()).hexdigest(), field
assert len(verified["properties"]) == 8
assert all(p["status"] == "CHECKED" for p in verified["properties"])
inspected = subprocess.check_output([str(BIN), "inspect", "--security-abi", guarded, policy])
assert json.loads(inspected) == abi
missing = check(["verify", "conformance/missing_guard.qorva", policy], 6, "rejected")
assert missing["properties"][0]["trace"][0]["code"] == "missing_guard"
check(["simulate", guarded], 3, "rolled_back", "R_AUTH_REQUIRED")
auth = ["simulate", guarded, "--policy", policy, "--approve"]
check([*auth, "owner,guardian"], 6, "error", "E_ADMISSION")
check([*auth, "owner", "--trust-host"], 3, "error", "R_GUARD")
check([*auth, "owner,owner", "--trust-host"], 6, "error", "E_VOTE")
paid = check([*auth, "owner,guardian", "--trust-host"], 0, "committed")
assert paid["receipt"]["event"]["amount"] == 25
counter = check(["verify", guarded, weak], 6, "rejected")
violations = [p for p in counter["properties"] if p["status"] == "VIOLATED"]
assert len(violations) == 1 and violations[0]["scenario"] == "owner_controlled"
assert violations[0]["trace"][-1]["receipt"]["event"]["amount"] == 25
with tempfile.TemporaryDirectory() as tmp:
    evidence = Path(tmp) / "counterexample.json"
    with evidence.open("wb") as f:
        result = subprocess.run([str(BIN), "verify", guarded, weak, "--json"], stdout=f)
    assert result.returncode == 6 and json.loads(evidence.read_bytes()) == counter
    replay = check(["replay", guarded, weak, str(evidence)], 0, "reproduced")
    assert replay["properties_passed"] is False
    check(["replay", guarded, policy, str(evidence)], 6, "error", "E_REPLAY")
    evidence.write_bytes(evidence.read_bytes().replace(b"VIOLATED", b"CHECKED"))
    check(["replay", guarded, weak, str(evidence)], 6, "error", "E_REPLAY")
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
print("CLI conformance passed: policy replay, real execution, vault commit and rollback, rejection, JSON, exit codes and bounded input")
