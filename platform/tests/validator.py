"""Integration test for a new, empty loader buffer on an isolated validator."""
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "platform"))
import serve

URL = "http://127.0.0.1:18671"


def run(directory, payer):
    for _ in range(90):
        try:
            genesis = serve.rpc("getGenesisHash")
            break
        except OSError:
            time.sleep(.5)
    else:
        raise RuntimeError("Validator not ready")
    assert genesis != serve.GENESIS
    source = (ROOT / "examples/guarded.qorva").read_text()
    policy = (ROOT / "examples/treasury.json").read_text()
    golden = serve.json.loads((ROOT / "docs/evidence/m9-rebuild.json").read_bytes())
    qir = golden["artifacts"]["solana/program.qir.json"]
    with patch.object(serve, "GENESIS", genesis):
        deployer = serve.Deployer(Path(sys.argv[1]).resolve(strict=True), payer, directory)
        info = deployer.prepare(dict(source=source, policy=policy, voters=["guardian","backup"], qirHash=qir))
        receipt = deployer.deploy({"token": info["token"]})
        assert receipt["program"] == info["program"] and receipt["verified"]
        assert receipt["sha256"] == info["sha256"] and receipt["genesis"] == genesis
        assert serve.rpc("getAccountInfo", info["buffer"])["value"] is None
        try:
            deployer.deploy({"token": info["token"]})
        except serve.Refused:
            print("Fresh deployment, finalized bytes, buffer closure and replay rejection passed")
        else:
            raise AssertionError("Duplicate deployment accepted")


if __name__ == "__main__":
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as tmp, patch.object(serve, "RPC", URL):
        folder = Path(tmp)
        payer = folder/"payer.json"
        serve.command("solana-keygen", "new", "--silent", "--no-bip39-passphrase", "-o", payer)
        pubkey = serve.command("solana-keygen", "pubkey", payer)
        validator = subprocess.Popen(["solana-test-validator","--quiet","--ledger",folder/"ledger",
            "--bind-address","127.0.0.1","--rpc-port","18671","--faucet-port","18673",
            "--dynamic-port-range","18680-18780","--mint",pubkey], stdout=subprocess.DEVNULL)
        try:
            run(folder,payer)
        finally:
            if validator.poll() is None:
                validator.send_signal(signal.SIGINT)
                validator.wait(timeout=30)
