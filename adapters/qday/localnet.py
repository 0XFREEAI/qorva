"""Run on Linux/WSL with Node 26 and a verified Q-Day devnet-profile ELF."""
import argparse
import hashlib
from pathlib import Path
import signal
import subprocess
import tempfile
import time
import urllib.request

PROGRAM = "8TBPZA3Fn7vyUtJHVKmPDBf4fh1vY8cXQwzNyeB4tGmn"
SHA = "07651cb58a19a4d36e6a6a9e78ecc27eca2b86941b8e4911e867bc52058f192b"
parser = argparse.ArgumentParser()
parser.add_argument("elf", type=Path)
parser.add_argument("out")
parser.add_argument("--node", default="node")
args = parser.parse_args()
if hashlib.sha256(args.elf.read_bytes()).hexdigest() != SHA:
    raise SystemExit("Q-Day ELF mismatch")
with tempfile.TemporaryDirectory(prefix="qorva-m7-") as tmp:
    cmd = ["solana-test-validator", "--quiet", "--bind-address", "127.0.0.1",
           "--ledger", tmp+"/ledger", "--rpc-port", "18897", "--faucet-port", "18903",
           "--dynamic-port-range", "18910-18990", "--bpf-program", PROGRAM, str(args.elf.resolve())]
    validator = subprocess.Popen(cmd, cwd=tmp)
    try:
        for _ in range(100):
            if validator.poll() is not None:
                raise SystemExit("validator exited")
            try:
                with urllib.request.urlopen("http://127.0.0.1:18897/health", timeout=1) as r:
                    if r.read() == b"ok":
                        break
            except OSError:
                pass
            time.sleep(.4)
        else:
            raise SystemExit("validator not ready")
        subprocess.run([args.node, "run.mjs", "--local", args.out],
                       cwd=Path(__file__).resolve().parent, check=True)
    finally:
        if validator.poll() is None:
            validator.send_signal(signal.SIGINT)
            try:
                validator.wait(timeout=12)
            except subprocess.TimeoutExpired:
                validator.kill()
                validator.wait()
