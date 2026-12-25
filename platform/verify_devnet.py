"""Read-only check of the example deployment. No local signer required."""
import base64
import json
from pathlib import Path
import hashlib
import time
import urllib.request
import urllib.error
RPC = "https://api.devnet.solana.com"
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

            time.sleep(min(20, 2**(retry + 1)))
    require("result" in answer, "Devnet RPC unavailable. Check your connection.")
    return answer["result"]


def devnet():
    require(rpc("getGenesisHash") == GENESIS, "Refusing a non-devnet cluster")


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

HERE = Path(__file__).resolve().parent


def verify(receipt):
    devnet()
    require(receipt["genesis"] == GENESIS, "Wrong cluster")
    source = (HERE.parent/"examples/guarded.qorva").read_bytes().replace(b"\r\n", b"\n")
    require(digest(source) == receipt["sourceHash"], "Example source drift")
    qir = json.loads((HERE.parent/"docs/evidence/m9-rebuild.json").read_bytes())
    require(qir["artifacts"]["solana/program.qir.json"] == receipt["qirHash"], "Example QIR drift")
    tx = rpc("getTransaction", receipt.get("signature") or receipt["transaction"], {"commitment": "finalized",
             "encoding": "json", "maxSupportedTransactionVersion": 0})
    require(tx and tx["slot"] == receipt["slot"] and tx["meta"]["err"] is None and
            receipt["program"] in tx["transaction"]["message"]["accountKeys"], "Deployment receipt mismatch")
    data = rpc("getAccountInfo", receipt["programData"],
               {"commitment":"finalized","encoding":"base64"})["value"]
    require(data and data["owner"] == LOADER, "Loader mismatch")
    image = base64.b64decode(data["data"][0], validate=True)[45:]
    require(digest(image) == receipt["sha256"], "Deployed ELF changed")
    require(verify_program(receipt["program"], receipt["payer"], image) == receipt["programData"],
            "ProgramData link mismatch")
    if receipt.get("buffer"):
        require(rpc("getAccountInfo", receipt["buffer"], {"commitment": "finalized"})["value"] is None,
                "Upload buffer still present")
        require(tx["transaction"]["message"]["accountKeys"][0] == receipt["payer"],
                "Deployment payer mismatch")
    print("Finalized devnet program, upgrade authority and ELF hash match", receipt["program"])


if __name__ == "__main__":
    verify(json.loads((HERE/"browser-devnet.json").read_bytes()))
