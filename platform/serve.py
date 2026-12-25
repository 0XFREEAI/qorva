"""Single-use local devnet signer for the QORVA playground. No remote API."""
import argparse
import base64
import hashlib
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import threading
import time
import urllib.request
import urllib.error
from pacing import RPC, stage_buffer

HERE = Path(__file__).resolve().parent
ADDRESS = "127.0.0.1:8742"
GENESIS = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG"
LOADER = "BPFLoaderUpgradeab1e11111111111111111111111"
BASE58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"


class Refused(Exception):
    pass


def require(condition, message):
    if not condition:
        raise Refused(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def pubkey(address):
    number = 0
    for ch in address:
        number = number * 58 + BASE58.index(ch)
    return number.to_bytes(32, "big")


def rpc(method, *params):
    data = json.dumps(dict(jsonrpc="2.0", method=method, params=params, id=1)).encode()
    req = urllib.request.Request(RPC, data, {"Content-Type": "application/json"})
    for retry in range(5):
        try:
            with urllib.request.urlopen(req, timeout=15) as response:
                require(response.geturl() == RPC, "Unexpected RPC redirect")
                answer = json.loads(response.read(512000))
            break
        except urllib.error.HTTPError as error:
            if error.code != 429 or retry == 4:
                raise
            # The same signed packet is immutable across rate-limit retries.
            time.sleep(min(20, 2**(retry + 1)))
    require("result" in answer, "Devnet RPC unavailable. Check your connection.")
    return answer["result"]


def devnet():
    require(rpc("getGenesisHash") == GENESIS, "Refusing a non-devnet cluster")


def command(*args, cwd=None, timeout=40):
    # Never forward command logs, private paths or CLI recovery messages to the browser.
    result = subprocess.run(args, capture_output=True, cwd=cwd, timeout=timeout,
                            stdin=subprocess.DEVNULL)
    if result.returncode:
        if args[:3] == ("solana", "program", "deploy"):
            categories = ("insufficient funds", "blockhash", "429", "timed out",
                          "write transactions failed", "not allowed", "invalid value",
                          "buffer", "not enough", "unrecognized", "failed to send")
            print("Deployment CLI exit", result.returncode,
                  [k for k in categories if k in result.stderr.decode(errors="replace").lower()], flush=True)
        raise Refused(f"{Path(args[0]).name} failed. Inspect the local setup before retrying.")
    return result.stdout.decode().strip()


def validate(req):
    require(isinstance(req, dict) and set(req) == {"source", "policy", "voters", "qirHash"},
            "Unexpected build parameters")
    require(all(isinstance(req[k], str) and 0 < len(req[k].encode()) <= 32768
                for k in ("source", "policy")), "Invalid source or policy length")
    require(isinstance(req["qirHash"], str) and re.fullmatch("[0-9a-f]{64}", req["qirHash"]),
            "Invalid QIR identity")
    votes = req["voters"]
    require(isinstance(votes, list) and 2 <= len(votes) <= 3 and
            all(x in ("owner", "guardian", "backup") for x in votes) and len(set(votes)) == len(votes),
            "Select two or three different voter domains")


def verify_program(program, payer, elf):
    def read(address):
        info = rpc("getAccountInfo", address, {"encoding": "base64", "commitment": "finalized"})["value"]
        require(info and info["owner"] == LOADER, "Unexpected program loader")
        return info["executable"], base64.b64decode(info["data"][0], validate=True)
    executable, header = read(program)
    require(executable and len(header) == 36 and header[:4] == bytes([2, 0, 0, 0]), "Program link failed")
    number = int.from_bytes(header[4:], "big")
    address = ""
    while number:
        number, digit = divmod(number, 58)
        address = BASE58[digit] + address
    address = "1" * (32 - len(header[4:].lstrip(b"\0"))) + address
    flag, data = read(address)
    require(not flag and data[:4] == bytes([3, 0, 0, 0]) and data[12:45] == b"\1" + pubkey(payer)
            and data[45:] == elf, "ProgramData or authority does not match")
    return address


def check_buffer(address, payer, size):
    account = rpc("getAccountInfo", address, {"encoding": "base64", "commitment": "finalized"})["value"]
    require(account and account["owner"] == LOADER and not account["executable"], "Missing upload buffer")
    data = base64.b64decode(account["data"][0], validate=True)
    require(len(data) == size + 37 and data[:37] == bytes([1, 0, 0, 0, 1]) + pubkey(payer),
            "Buffer size or authority mismatch")
    return account["lamports"], data[37:]


class Deployer:
    def __init__(self, binary, key, root, resume=None):
        self.resume = resume
        self.binary, self.key, self.root = binary, key, root
        self.progress = "Waiting for review."
        self.plan = None
        self.used = False
        self.lock = threading.Lock()
        self.payer = command("solana", "address", "-k", key)

    def update(self, text):
        self.progress = text
        print(text, flush=True)

    def prepare(self, req):
        validate(req)
        require(not self.used, "Signer already used. Restart locally to authorize a new deployment.")
        self.plan = None
        devnet()
        work = self.root / secrets.token_hex(12)
        work.mkdir(mode=0o700, parents=True)
        src, policy = work / "program.qorva", work / "policy.json"
        src.write_bytes(req["source"].encode())
        policy.write_bytes(req["policy"].encode())
        simulation = json.loads(command(self.binary, "simulate", src, "--policy", policy,
                                        "--approve", ",".join(req["voters"]), "--trust-host", "--json"))
        require(simulation["status"] == "committed", "Native simulation rejected")
        keys = {}
        for role in ("program", "buffer", "mint", "source", "destination", "beneficiary",
                     "owner", "guardian", "backup", "refund_authority"):
            path = work / (role + ".json")
            if self.resume:
                previous, expected_hash = self.resume
                require(src.read_bytes() == (previous/"program.qorva").read_bytes() and
                        policy.read_bytes() == (previous/"policy.json").read_bytes(), "Resume input mismatch")
                path.symlink_to(previous / (role + ".json"))
            else:
                command("solana-keygen", "new", "--silent", "--no-bip39-passphrase", "-o", path)
            keys[role] = command("solana-keygen", "pubkey", path)
        mapping = {r: list(pubkey(keys[r])) for r in
                   ("program", "mint", "source", "destination", "beneficiary", "refund_authority")}
        mapping.update(schema_version=2, decimals=0, voters=[
            dict(domain=r, key=list(pubkey(keys[r]))) for r in ("owner", "guardian", "backup")])
        public = work / "mapping.json"
        public.write_text(json.dumps(mapping))
        generated = work / "generated"
        command(self.binary, "build", src, "--target", "solana", "--out", generated,
                "--policy", policy, "--deployment", public, "--json")
        manifest = json.loads((generated / "manifest.json").read_bytes())
        require(manifest["identity"]["qir_sha256"] == req["qirHash"] and
                manifest["identity"]["deployment"] == mapping and
                manifest["identity"]["source_sha256"] == digest(src.read_bytes()) and
                manifest["identity"]["policy_sha256"] == digest(policy.read_bytes()), "Build identity mismatch")
        command("cargo-build-sbf", "--offline", "--tools-version", "v1.57", "--arch", "v3",
                "--sbf-out-dir", work / "out", "--", "--locked", cwd=generated, timeout=300)
        elf = (work / "out/qorva_vault.so").read_bytes()
        require(elf[:4] == b"\x7fELF" and len(elf) <= 100000, "Unexpected SBF image")
        rent = sum(rpc("getMinimumBalanceForRentExemption", n) for n in (36, 45+len(elf)))
        if self.resume:
            require(digest(elf) == expected_hash, "Recompiled bytes differ from the approved build")
            require(rpc("getAccountInfo", keys["program"])["value"] is None, "Program already exists")
            rent -= min(rent, check_buffer(keys["buffer"], self.payer, len(elf))[0])
        balance = rpc("getBalance", self.payer)["value"]
        require(balance >= rent + 5_000_000, "Insufficient devnet SOL for rent and fee reserve")
        details = dict(program=keys["program"], buffer=keys["buffer"], resume=bool(self.resume), payer=self.payer, rent=rent, balance=balance,
                       size=len(elf), sha256=digest(elf), qirHash=req["qirHash"],
                       sourceHash=digest(src.read_bytes()), token=secrets.token_hex(32))
        self.plan = work, details, time.monotonic()
        print("Prepared devnet program", details["program"], "in", work, flush=True)
        return details

    def deploy(self, req):
        require(not self.used and self.plan, "Prepare a new build")
        work, details, at = self.plan
        require(time.monotonic() - at <= 600 and req == {"token": details["token"]},
                "Stale or unknown deployment")
        devnet()
        elf = work / "out/qorva_vault.so"
        image = elf.read_bytes()
        require(digest(image) == details["sha256"] and
                command("solana-keygen", "pubkey", work / "program.json") == details["program"]
                and command("solana", "address", "-k", self.key) == details["payer"], "Changed build or signer")
        require(rpc("getAccountInfo", details["program"])["value"] is None, "Program already exists")
        require(command("solana-keygen","pubkey",work / "buffer.json") == details["buffer"], "Changed buffer")
        previous = check_buffer(details["buffer"], self.payer, len(image))[1] if self.resume else None
        self.used = True
        self.update("Uploading the reviewed program to the devnet buffer.")
        try:
            stage_buffer(rpc, self.key, work / "buffer.json", details, image, previous, self.update)
        except Exception as error:
            print("Staging stopped", type(error).__name__, flush=True)
            raise Refused("Upload interrupted. Reconcile the buffer before resuming.") from None
        self.update("Verifying every byte in the finalized upload buffer.")
        for _ in range(30):
            try:
                if check_buffer(details["buffer"], self.payer, len(image))[1] == image:
                    break
            except Refused:
                pass
            time.sleep(1)
        else:
            raise Refused("Finalized upload did not match. Check buffer before retrying.")
        devnet()
        require(rpc("getAccountInfo", details["program"])["value"] is None and
                command("solana-keygen", "pubkey", work / "program.json") == details["program"] and
                command("solana", "address", "-k", self.key) == self.payer, "Deployment identity changed")
        self.update("Publishing the program and checking the finalized upgrade authority.")
        try:
            result = json.loads(command("solana", "program", "deploy", "-u", RPC, "-k", self.key,
                "--program-id", work / "program.json", "--buffer", details["buffer"],
                "--max-len", str(len(image)), "--output", "json", timeout=180))
            require(result["programId"] == details["program"], "Unexpected deployment response")
        except Exception:
            # Never resubmit after ambiguous transport failure.
            print("No definitive CLI result. Check program and buffer:", work, flush=True)
        for _ in range(20):
            try:
                devnet()
                address = verify_program(details["program"], self.payer, image)
                receipt = dict(program=details["program"], programData=address, payer=self.payer,
                               genesis=GENESIS, sha256=digest(image), qirHash=details["qirHash"],
                               sourceHash=details["sourceHash"], verified=True)
                (work / "receipt.json").write_text(json.dumps(receipt, indent=2))
                return receipt
            except Exception:
                time.sleep(2)
        raise Refused("Outcome unknown. Inspect this program and local buffer before any retry.")


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kw):
        super().__init__(*args, directory=str(HERE / "site"), **kw)

    def end_headers(self):
        self.send_header("X-Frame-Options", "DENY")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def do_GET(self):
        if self.headers.get("Host") != ADDRESS:
            return self.send_error(403)
        if self.path == "/progress":
            body = json.dumps({"message": self.server.signer.progress}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        return super().do_GET()

    def do_POST(self):
        if (self.headers.get("Host") != ADDRESS or self.headers.get("Origin") != "http://" + ADDRESS
                or self.headers.get("Content-Type") != "application/json"
                or self.headers.get("X-Qorva") != "preview" or "Transfer-Encoding" in self.headers):
            return self.send_error(403)
        signer = self.server.signer
        if not signer.lock.acquire(blocking=False):
            return self.send_error(409)
        try:
            size = int(self.headers.get("Content-Length", 0))
            require(0 < size <= 100000, "Invalid request length")
            self.connection.settimeout(10)
            req = json.loads(self.rfile.read(size))
            action = {"/prepare": signer.prepare, "/deploy": signer.deploy}.get(self.path)
            require(action, "Unknown operation")
            result, status = action(req), 200
        except Refused as error:
            result, status = {"error": str(error)}, 400
        except Exception:
            result, status = {"error": "Local build or RPC failed. Check the signer terminal."}, 500
        finally:
            signer.lock.release()
        body = json.dumps(result).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass


if __name__ == "__main__":
    os.umask(0o077)
    from importlib.metadata import version
    require(version("solders") == "0.29.0", "Install solders==0.29.0 in the signer environment")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, default=HERE.parent / "target/release/qorva")
    parser.add_argument("--devnet-payer", type=Path, required=True)
    parser.add_argument("--allow-one-deploy", action="store_true", required=True)
    parser.add_argument("--resume", nargs=2, metavar=("PROJECT_ID", "APPROVED_ELF_SHA256"))
    args = parser.parse_args()
    root = Path.home() / ".local/share/qorva/devnet/projects"
    resume = None
    if args.resume:
        project, approved = args.resume
        require(re.fullmatch("[a-f0-9]{24}", project) and re.fullmatch("[a-f0-9]{64}", approved),
                "Invalid project or build digest")
        resume = (root / project, approved)
    require((HERE / "site/index.html").is_file(), "Build the website first")
    signer = Deployer(args.compiler.resolve(strict=True), args.devnet_payer.resolve(strict=True),
                      root, resume)
    server = ThreadingHTTPServer(("127.0.0.1", 8742), Handler)
    server.signer = signer
    print("One devnet deployment enabled for", signer.payer, "at http://" + ADDRESS, flush=True)
    server.serve_forever()
