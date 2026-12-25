"""Run the generated M6 vault with M8 admission and a lost send response."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import time

from solders.compute_budget import set_compute_unit_limit
from solders.hash import Hash
from solders.keypair import Keypair
from solders.transaction import Transaction

from localnet import COMMIT, Local, check, rpc, run, sha


def compact(value):
    return json.dumps(value, separators=(",", ":")).encode()


def identity(pubkey):
    return bytes(pubkey).hex()


def send_and_exit():
    # No secret keys cross this process boundary. Lose the acknowledgment.
    wire = sys.stdin.buffer.read(1233)
    check(len(wire) <= 1232, "packet")
    result = rpc("sendTransaction", base64.b64encode(wire).decode(),
                 {"encoding": "base64", "preflightCommitment": "confirmed", "maxRetries": 0})
    check(result == str(Transaction.from_bytes(wire).signatures[0]), "RPC signature")
    os._exit(86)


class Agent(Local):
    def __init__(self, binary, output):
        super().__init__()
        self.binary = binary
        self.db = str(output / "agent.sqlite")
        if binary.suffix == ".exe":
            self.db = subprocess.check_output(["wslpath", "-w", self.db], text=True).strip()
        self.roles = {r: Keypair() for r in ("approver", "signer", "submitter", "observer")}

    def call(self, command, **fields):
        mode = "propose" if command == "propose" else "operator"
        req = compact(dict(command=command, **fields))
        result = subprocess.run([self.binary, mode, self.db], input=req, stdout=subprocess.PIPE,
                                timeout=12, check=False)
        check(result.returncode == 0, (command, result.stdout))
        return json.loads(result.stdout)

    def authorize(self, role, action, **payload):
        statement = dict(id=self.id, action=dict(action=action, **payload))
        message = b"qorva/agent/authorization/v1\0" + compact(statement)
        proof = bytes(self.roles[role].sign_message(message)).hex()
        return self.call("authorize", statement=statement, proof=proof)

    def attach(self, vault):
        self.vault = vault
        self.genesis = rpc("getGenesisHash")

    def send(self, name, instructions, signers=(), error=None, failure_index=1):
        if name != "guarded/pay_1":
            return super().send(name, instructions, signers, error, failure_index)
        v = self.vault
        check(len(instructions) == 1 and v.version == 1, "profile")
        ix = instructions[0]
        check(ix.program_id == v.program and ix.data == struct.pack("<BBQQ", 1, v.bump, 1, 1),
              "unexpected payment")
        check([a.pubkey for a in ix.accounts[:4]] == [
            v.state, v.source.pubkey(), v.dest.pubkey(), v.mint.pubkey()], "wrong mapping")
        check([k.pubkey() for k in signers] == [k.pubkey() for k in v.voters[1:]], "quorum")
        v.verify_state(0, 0)
        scope = dict(principal=42, operation="vault_transfer", chain=identity(Hash.from_string(self.genesis)),
                     program=identity(v.program), source=identity(v.source.pubkey()), asset=identity(v.mint.pubkey()),
                     destination=identity(v.dest.pubkey()), unit="spl_raw", policy_version=1,
                     artifact=v.manifest["binding_sha256"])
        keys = {role: identity(k.pubkey()) for role, k in self.roles.items()}
        policy = dict(schema=1, scope=scope, period_seconds=86400, limit=60,
                      fee_limit_lamports=40000, transfer_amount=25, max_fee_lamports=20000,
                      compute_units=200000, **keys)
        self.policy = policy
        self.policy_id = self.call("init", policy=policy)["policy_id"]
        intent = dict(schema=1, scope=scope, nonce=1, expires_at=int(time.time())+120,
                      amount=25, fee_cap_lamports=20000, compute_units=200000)
        self.id = self.call("propose", intent=intent)["operation"]["id"]
        held = self.call("tick", id=self.id)
        check(held["next"] == "request_approval", "scheduler stalled")
        check(held["budget"]["reserved"] == 25, "reservation missing")
        self.authorize("approver", "approve")
        latest = rpc("getLatestBlockhash", COMMIT)["value"]
        tx = Transaction.new_signed_with_payer(
            [set_compute_unit_limit(200000), ix], self.payer.pubkey(),
            [self.payer, *signers], Hash.from_string(latest["blockhash"]))
        tx.verify()
        quoted = rpc("getFeeForMessage", base64.b64encode(bytes(tx.message)).decode(), COMMIT)["value"]
        check(0 < quoted <= intent["fee_cap_lamports"], "fee cap")
        self.wire = bytes(tx)
        self.signature = str(tx.signatures[0])
        self.sig_hex = identity(tx.signatures[0])
        digest = hashlib.sha256(self.wire).hexdigest()
        self.authorize("signer", "signed", wire=dict(tx_signature=self.sig_hex, wire_sha256=digest,
                                                     last_valid_height=latest["lastValidBlockHeight"]))
        first = dict(wire_sha256=digest, attempt=1)
        check(self.authorize("submitter", "dispatch", **first)["broadcast"], "permit")
        # Simulate a lost dispatch result before sending. A read never issues a permit.
        check(not self.authorize("submitter", "dispatch", **first)["broadcast"], "duplicate permit")
        check(self.call("tick", id=self.id)["next"] == "reconcile", "expected reconciliation")
        result = rpc("getSignatureStatuses", [self.signature], {"searchTransactionHistory": True})
        check(result["value"] == [None], "known signature")
        v.verify_state(0, 0)
        height = rpc("getBlockHeight", COMMIT)
        self.authorize("observer", "absent", tx_signature=self.sig_hex, attempt=1,
                       vault_nonce=0, block_height=height, observed_at=int(time.time()))
        second = dict(wire_sha256=digest, attempt=2)
        check(self.authorize("submitter", "dispatch", **second)["broadcast"], "retry permit")
        check(rpc("getBlockHeight", COMMIT) <= latest["lastValidBlockHeight"], "expired")
        child = subprocess.run([sys.executable, __file__, "--send-and-exit"], input=self.wire,
                               timeout=12, check=False)
        check(child.returncode == 86, "sender failure")
        check(not self.authorize("submitter", "dispatch", **second)["broadcast"], "repeat send")
        lost = self.call("tick", id=self.id)
        check(lost["budget"]["reserved"] == 25, "early refund")
        self.lost = lost["operation"]["phase"]
        pending = self.call("pending", after=0)["pending"]
        check(len(pending) == 1 and pending[0]["operation"]["id"] == self.id, "recovery scan")
        row = self.fetch("confirmed")
        m = row["meta"]
        self.records.append(dict(case=name, signature=self.signature, slot=row["slot"], error=m["err"],
                                 units=m["computeUnitsConsumed"], limit=200000, wire_bytes=len(self.wire),
                                 message_keys=len(tx.message.account_keys), fee=m["fee"]))
        print(name, "reconciled after lost response", flush=True)
        return m

    def fetch(self, commitment):
        end = time.monotonic()+45
        while time.monotonic() < end:
            row = rpc("getTransaction", self.signature, {"encoding": "base64",
                      "commitment": commitment, "maxSupportedTransactionVersion": 0})
            if row:
                check(base64.b64decode(row["transaction"][0]) == self.wire, "wire changed")
                check(row["meta"]["err"] is None, "execution failed")
                return row
            time.sleep(.15)
        raise RuntimeError("unresolved transaction")

    def resolve(self):
        v = self.vault
        final = self.fetch("finalized")
        m = final["meta"]
        check(rpc("getGenesisHash") == self.genesis, "wrong chain")
        check(m["returnData"]["programId"] == str(v.program), "return program")
        _, amount, remaining, nonce = struct.unpack("<qQQQ", base64.b64decode(m["returnData"]["data"][0]))
        check((amount, remaining, nonce) == (25, 35, 1), "wrong receipt")
        keys = Transaction.from_bytes(self.wire).message.account_keys
        for field, expected in (("preTokenBalances", [100, 0]), ("postTokenBalances", [75, 25])):
            balances = {keys[b["accountIndex"]]: int(b["uiTokenAmount"]["amount"]) for b in m[field]
                        if b["mint"] == str(v.mint.pubkey())}
            check([balances[v.source.pubkey()], balances[v.dest.pubkey()]] == expected, "balances")
        receipt = dict(tx_signature=self.sig_hex, outcome="paid", finalized_slot=final["slot"],
                       vault_nonce=nonce, amount=amount, fee_lamports=m["fee"])
        settled = self.authorize("observer", "settle", receipt=receipt)
        again = self.authorize("observer", "settle", receipt=receipt)
        b = settled["budget"]
        check(not again["changed"] and b == again["budget"] and b["reserved"] == b["held_fees"] == 0
              and b["settled"] == 25 and b["paid_fees"] == m["fee"], "double settlement")
        check(not self.call("pending", after=0)["pending"], "stale obligation")
        events = self.call("history", id=self.id)["events"]
        audit = self.call("audit")
        check(audit["consistent"] and audit["events"] == len(events) and
              audit["policy_id"] == self.policy_id, "ledger reconciliation")
        return dict(network="disposable-localnet", genesis=self.genesis, audit=audit, policy_id=self.policy_id,
                    program=str(v.program), elf_sha256=sha(v.elf), transaction=self.signature,
                    policy=self.policy, events=list(reversed(events)),
                    validator=rpc("getVersion"), states=[e["phase"] for e in reversed(events)], lost_response=self.lost,
                    duplicate_permits=0, duplicate_settlement_changed=again["changed"],
                    pre_balances=[100, 0], post_balances=[75, 25], **settled)


if __name__ == "__main__":
    if sys.argv[1:] == ["--send-and-exit"]:
        send_and_exit()
    parser = argparse.ArgumentParser()
    parser.add_argument("--compiler", required=True, type=Path)
    parser.add_argument("--host", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    run(args.compiler.resolve(), args.out.resolve(), Agent(args.host.resolve(), args.out.resolve()))
