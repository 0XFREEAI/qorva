"""Read-only check of the example deployment. No local signer required."""
import base64
import json
from pathlib import Path
from serve import GENESIS, LOADER, devnet, digest, require, rpc, verify_program

HERE = Path(__file__).resolve().parent


def verify(receipt):
    devnet()
    require(receipt["genesis"] == GENESIS, "Wrong cluster")
    source = (HERE.parent/"examples/guarded.qorva").read_bytes().replace(b"\r\n", b"\n")
    require(digest(source) == receipt["sourceHash"], "Example source drift")
    qir = json.loads((HERE.parent/"docs/evidence/m9-rebuild.json").read_bytes())
    require(qir["artifacts"]["solana/program.qir.json"] == receipt["qirHash"], "Example QIR drift")
    tx = rpc("getTransaction", receipt["transaction"], {"commitment": "finalized",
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
    print("Finalized devnet program, upgrade authority and ELF hash match", receipt["program"])


if __name__ == "__main__":
    verify(json.loads((HERE/"devnet.json").read_bytes()))
