"""Exercise the actual binary and parse its JSON through a separate implementation."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
os.chdir(ROOT)
if not __debug__:
    raise SystemExit("conformance requires Python assertions")
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--binary", type=Path, help="test this CLI instead of building debug")
options = parser.parse_args()
if options.binary:
    BIN = options.binary.resolve(strict=True)
else:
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
v2 = "examples/treasury-v2.json"
expansion = "conformance/expanded-v2.json"
pair = [guarded, policy, guarded, v2]
diff = check(["diff", *pair], 0, "eligible")["difference"]
assert diff["masks_checked"] == 8 and not diff["expanded"]
assert diff["evidence_invalidated"] and len(diff["narrowed"]) == 4
check(["verify", guarded, expansion], 0, "checked")
blocked = check(["diff", *pair[:-1], expansion], 6, "rejected")["difference"]
assert blocked["blockers"] == ["E_EXPANSION"]
assert [entry["votes"] for entry in blocked["expanded"]] == [["guardian"], ["backup"]]

flags = ["--governors", "guardian,backup", "--approve", "backup,guardian",
         "--expires-at", "80", "--trust-host"]
output = check(["migrate", *pair, *flags, "--prepay", "owner,guardian"], 0, "migrated")
assert output["simulation"] and len(output["events"]) == 1
receipt = output["receipt"]
intent = receipt["intent"]
before, after = intent["before"], receipt["after"]
assert before["artifact"] == diff["source"]
assert after["artifact"] == diff["target"] == intent["target"]
assert before["balances"] == after["balances"] == {"source": 75, "destination": 25, "remaining": 35}
assert before["events_sha256"] == after["events_sha256"]
assert before["epoch"] == before["last_nonce"] == 0
assert after["epoch"] == after["last_nonce"] == intent["nonce"] == 1
assert before["policy"]["version"] == 1 and after["policy"]["version"] == 2
canonical = json.dumps(["qorva.migration.v1", intent], sort_keys=True, separators=(",", ":"))
assert hashlib.sha256(canonical.encode()).hexdigest() == receipt["commitment"]
check(["migrate", *pair[:-1], expansion, *flags], 6, "error", "E_EXPANSION")
check(["migrate", *pair, *flags[:-1]], 2, "error", "E_USAGE")
check(["migrate", *pair, *flags[:3], "guardian", *flags[4:]], 6, "error", "E_GOVERNANCE")
check(["migrate", *pair, *flags[:5], "50", "--trust-host"], 6, "error", "E_EXPIRED")
check(["migrate", *pair, *flags, "--prepay", "owner"], 3, "error", "R_GUARD")

# Re-open artifacts in fresh processes and recompute the recorded digests.
with tempfile.TemporaryDirectory() as tmp:
    hello = "examples/hello.qorva"
    directory = Path(tmp) / "hello"
    build = ["build", hello, "--target", "wasm", "--out", str(directory)]
    manifest = check(build, 0, "built")["manifest"]
    check(build, 4, "error", "E_INPUT")
    assert check(["validate", hello, str(directory)], 0, "validated")["manifest"] == manifest
    run = ["run-wasm", hello, str(directory)]
    assert check(run, 0, "executed")["wasm"] == {"status": "returned", "value": 42}
    wasm = directory / "program.wasm"
    qir = directory / "program.qir.json"
    assert wasm.read_bytes().startswith(b"\0asm")
    for field, file in [("wasm_sha256", wasm), ("qir_sha256", qir)]:
        assert manifest[field] == hashlib.sha256(file.read_bytes()).hexdigest()
    for file, data, code in [
        (wasm, b"\0asm", "W_INVALID"),
        (qir, qir.read_bytes().replace(b'"schema":1', b'"schema":2'), "Q_HEADER"),
        (directory / "manifest.json", b"{}", "W_BINDING"),
    ]:
        saved = file.read_bytes()
        file.write_bytes(data)
        check(run, 6, "error", code)
        file.write_bytes(saved)

    guarded_dir = str(Path(tmp) / "guarded")
    build = ["build", guarded, "--target", "wasm", "--out", guarded_dir]
    check(build, 6, "error", "W_PROFILE")
    check([*build, "--policy", weak], 6, "error", "E_ADMISSION")
    result = check([*build, "--policy", policy], 0, "built")
    assert result["manifest"]["policy_sha256"] == abi["policy_sha256"]
    assert sorted(op["kind"] for op in result["operations"]) == [
        "deposit", "entry", "guarded_call", "withdraw"]
    operations = json.dumps(result["operations"], sort_keys=True, separators=(",", ":"))
    assert hashlib.sha256(operations.encode()).hexdigest() == result["manifest"]["operations_sha256"]
    validate = ["validate", guarded, guarded_dir, "--policy"]
    check([*validate, v2], 6, "error", "W_BINDING")
    assert check([*validate, policy], 0, "validated")["manifest"] == result["manifest"]
    run = ["run-wasm", guarded, guarded_dir, "--policy", policy, "--approve"]
    check([*run, "owner"], 2, "error", "E_USAGE")
    assert check([*run, "owner", "--trust-host"], 3, "executed")["wasm"]["code"] == "R_GUARD"
    paid = check([*run, "guardian,backup", "--trust-host"], 0, "executed")["wasm"]
    assert paid["balances"] == commit["balances"] and paid["events"][0]["amount"] == 25

for args, code in [
    (["conformance/overflow.qorva"], "R_OVERFLOW"),
    (["conformance/rollback.qorva", "--fixture"], "G_ERR"),
    ([guarded, "--policy", policy, "--approve", "owner", "--trust-host"], "R_GUARD"),
    ([guarded, "--policy", policy, "--approve", "guardian,backup", "--trust-host"], None),
]:
    match = check(["differential", *args], 0, "matched")
    assert match["wasm"] == match["reference"]
    assert match["wasm"].get("code") == code
    if code and "balances" in match["wasm"]:
        assert match["wasm"]["events"] == [] and match["wasm"]["balances"]["source"] == 100
    if not code:
        assert paid == match["wasm"]
# The Solana emitter consumes the exact QIR from a separately built Wasm bundle.
with tempfile.TemporaryDirectory() as tmp:
    d = Path(tmp)
    roles = {k: [i] * 32 for i, k in enumerate(
        ["program", "mint", "source", "destination", "beneficiary"], 1)}
    roles.update(schema_version=1, decimals=0, voters=[
        dict(domain=name, key=[i]*32) for i, name in enumerate(["owner", "guardian", "backup"], 6)])
    public = d / "public.json"
    public.write_text(json.dumps(roles))
    check(["build", guarded, "--target", "wasm", "--out", str(d / "wasm"),
           "--policy", policy], 0, "built")
    ir = d / "wasm/program.qir.json"
    out = d / "solana"
    args = ["build", guarded, "--target", "solana", "--out", str(out),
            "--policy", policy, "--deployment", str(public), "--qir", str(ir)]
    valid = ir.read_bytes()
    ir.write_bytes(valid.replace(b'"Int":25', b'"Int":26'))
    check(args, 6, "error", "Q_BINDING")
    assert not out.exists()
    ir.write_bytes(valid)
    result = check(args, 0, "built")["manifest"]
    assert result == json.loads((out / "manifest.json").read_bytes())
    assert (out / "program.qir.json").read_bytes() == valid
    assert hashlib.sha256((out / "src/lib.rs").read_bytes()).hexdigest() == result["rust_sha256"]
    assert result["identity"]["guard_truth_tables"] == [232, 254]
    check(args, 4, "error", "E_INPUT")
print("CLI conformance passed for Solana source, Wasm bundles, differential execution, migration, policy, vault and diagnostics")
