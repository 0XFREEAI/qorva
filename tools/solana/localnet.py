"""Generate, compile and run two local-only QORVA vaults. Requires solders 0.29.0."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import struct
import subprocess
import tempfile
import time
import urllib.request

from solders.compute_budget import set_compute_unit_limit
from solders.hash import Hash
from solders.instruction import AccountMeta, Instruction
from solders.keypair import Keypair
from solders.pubkey import Pubkey
from solders.system_program import ID as SYSTEM, create_account, transfer
from solders.token import ID as TOKEN
from solders.token.state import TokenAccount
from solders.transaction import Transaction

ROOT = Path(__file__).resolve().parents[2]
PORT = 18899
URL = f"http://127.0.0.1:{PORT}"
COMMIT = {"commitment": "confirmed"}
HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def dump(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def rpc(method, *params):
    data = json.dumps(dict(jsonrpc="2.0", id=1, method=method, params=params)).encode()
    req = urllib.request.Request(URL, data, {"Content-Type": "application/json"})
    with HTTP.open(req, timeout=5) as response:
        body = json.load(response)
    check("result" in body, body)
    return body["result"]


def account(key):
    result = rpc("getAccountInfo", str(key), {**COMMIT, "encoding": "base64"})["value"]
    if not result:
        return None
    return result["owner"], base64.b64decode(result["data"][0]), result["lamports"]


def meta(key, signer=False, writable=False):
    return AccountMeta(key, signer, writable)


def token_ix(data, *metas):
    return Instruction(TOKEN, bytes(data), metas)


class Local:
    def __init__(self):
        self.payer = Keypair()
        self.records = []

    def send(self, name, instructions, signers=(), error=None, failure_index=1):
        # A new compute limit changes the signed message even for identical
        # replay attempts within a single recent blockhash window.
        limit = 200000 - len(self.records)
        recent = rpc("getLatestBlockhash", COMMIT)["value"]["blockhash"]
        tx = Transaction.new_signed_with_payer(
            [set_compute_unit_limit(limit), *instructions], self.payer.pubkey(),
            [self.payer, *signers], Hash.from_string(recent))
        wire = bytes(tx)
        check(len(wire) <= 1232 and len(tx.message.account_keys) <= 12, name)
        sig = rpc("sendTransaction", base64.b64encode(wire).decode(),
                  {"encoding": "base64", "skipPreflight": True, "maxRetries": 3})
        check(str(tx.signatures[0]) == sig, "wrong RPC signature")
        end = time.monotonic() + 20
        while time.monotonic() < end:
            result = rpc("getTransaction", sig, {**COMMIT, "encoding": "json",
                                                 "maxSupportedTransactionVersion": 0})
            if result:
                break
            time.sleep(.05)
        check(result, f"confirmation timeout {name}")
        m = result["meta"]
        expected = None if error is None else {"InstructionError": [failure_index, {"Custom": error}]}
        check(m["err"] == expected, (name, expected, m["err"], m["logMessages"]))
        cu = m["computeUnitsConsumed"]
        check(0 < cu <= limit, (name, cu))
        self.records.append(dict(case=name, signature=sig, slot=result["slot"], error=m["err"],
                                 units=cu, limit=limit, wire_bytes=len(wire),
                                 message_keys=len(tx.message.account_keys), fee=m["fee"]))
        print(name, "committed" if not error else f"rejected {error}", cu, "CU", flush=True)
        return m


class Vault:
    def __init__(self, name, policy, version):
        self.name, self.policy, self.version = name, policy, version
        self.refund = None
        self.program = Keypair().pubkey()
        self.mint, self.source, self.dest, self.beneficiary = [Keypair() for _ in range(4)]
        self.voters = [Keypair() for _ in range(3)]
        self.state, self.bump = Pubkey.find_program_address(
            [b"qorva-v1", bytes(self.mint.pubkey())], self.program)

    def public_mapping(self):
        mapping = dict(schema_version=1, program=list(bytes(self.program)), decimals=0,
                    mint=list(bytes(self.mint.pubkey())), source=list(bytes(self.source.pubkey())),
                    destination=list(bytes(self.dest.pubkey())), beneficiary=list(bytes(self.beneficiary.pubkey())),
                    voters=[dict(domain=name, key=list(bytes(k.pubkey())))
                            for name, k in zip(["owner", "guardian", "backup"], self.voters)])

        if self.refund:
            mapping.update(schema_version=2, refund_authority=list(bytes(self.refund)))
        return mapping

    def build(self, compiler, work, output):
        def path(p):
            if compiler.suffix == ".exe":
                return subprocess.check_output(["wslpath", "-w", str(p)], text=True).strip()
            return str(p)

        def run(*args):
            return json.loads(subprocess.check_output([compiler, *args, "--json"], cwd=ROOT))

        source = f"examples/{self.name}.qorva"
        policy = ["--policy", f"examples/{self.policy}.json"]
        self.base = output / self.name
        self.base.mkdir()
        (ROOT / "target").mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ROOT / "target") as directory:
            tmp = Path(directory)
            dump(tmp / "public.json", self.public_mapping())
            run("build", source, "--target", "wasm", "--out", path(tmp / "wasm"), *policy)
            bundle = tmp / "generated"
            result = run("build", source, "--target", "solana", "--out", path(bundle), *policy,
                         "--deployment", path(tmp / "public.json"),
                         "--qir", path(tmp / "wasm" / "program.qir.json"))
            self.manifest = json.loads((bundle / "manifest.json").read_text())
            check(result["manifest"] == self.manifest, "manifest mismatch")
            identity = json.dumps(self.manifest["identity"], sort_keys=True, separators=(",", ":"))
            check(hashlib.sha256(identity.encode()).hexdigest() == self.manifest["binding_sha256"], "binding")
            check(sha(bundle / "src/lib.rs") == self.manifest["rust_sha256"], "source mismatch")
            for key, file in [("qir", "program.qir.json"), ("lockfile", "Cargo.lock"), ("cargo", "Cargo.toml")]:
                check(sha(bundle / file) == self.manifest["identity"][key + "_sha256"], key)
            shutil.copytree(bundle, self.base / "generated")
            shutil.copyfile(tmp / "public.json", self.base / "public.json")
        match = run("differential", source, *policy, "--approve", "guardian,backup", "--trust-host")
        check(match["status"] == "matched", match)
        self.reference = match["reference"]
        dump(self.base / "comparison.json", match)
        # Keep tool-generated keypairs and all intermediate objects outside the report.
        build = work / self.name
        shutil.copytree(self.base / "generated", build)
        cmd = ["cargo-build-sbf", "--tools-version", "v1.57", "--arch", "v3",
               "--sbf-out-dir", str(build / "elf"), "--", "--locked"]
        # The generated packages share a Cargo name and version. A shared target
        # can reuse the other public mapping's binary when source mtimes coincide.
        env = dict(os.environ, CARGO_TARGET_DIR=str(build / "target"))
        result = subprocess.run(cmd, cwd=build, env=env, text=True, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT)
        (self.base / "build.log").write_text(result.stdout)
        check(result.returncode == 0 and "stack offset" not in result.stdout.lower(), result.stdout[-3000:])
        self.elf = self.base / "qorva_vault.so"
        shutil.copyfile(build / "elf/qorva_vault.so", self.elf)
        check(self.elf.read_bytes()[:4] == b"\x7fELF", "missing SBF ELF")
        print(self.name, "SBF", self.elf.stat().st_size, sha(self.elf), flush=True)

    def snapshot(self):
        src, dst = [account(k.pubkey()) for k in (self.source, self.dest)]
        check(src[0] == dst[0] == str(TOKEN), "token owner")
        return account(self.state), src, dst

    def verify_state(self, nonce, total):
        state, src, dst = self.snapshot()
        check(state[0] == str(self.program), "state owner")
        data = state[1]
        check(len(data) == 72 and data[:8] == b"QORVA01" + bytes([self.bump]), "header")
        check(data[8:40].hex() == self.manifest["binding_sha256"], "binding")
        version, seq, remaining, expiry = struct.unpack_from("<QQQQ", data, 40)
        check((version, seq, remaining) == (self.version, nonce, 60-total), "state mismatch")
        balances = [TokenAccount.from_bytes(t[1]).amount for t in (src, dst)]
        check(balances == [100-total, total], "token conservation")
        if nonce == 1:
            check(dict(source=balances[0], destination=balances[1], remaining=remaining)
                  == self.reference["balances"], "interpreter balance mismatch")
        return expiry

    def exercise(self, local):
        payer = local.payer.pubkey()
        mint, src, dst, recipient = [k.pubkey() for k in (self.mint, self.source, self.dest, self.beneficiary)]
        sign = meta(payer, True)
        prefix = self.name + "/"

        def create(address, size):
            rent = rpc("getMinimumBalanceForRentExemption", size)
            return create_account(dict(from_pubkey=payer, to_pubkey=address, lamports=rent,
                                       space=size, owner=TOKEN))

        def init_token(address, owner):
            return token_ix(b"\x12" + bytes(owner), meta(address, False, True), meta(mint))

        def setup(name, instructions, signers=()):
            return local.send(prefix + name, instructions, signers)

        setup("mint", [create(mint, 82), token_ix(b"\x14\x00" + bytes(payer) + b"\0",
                       meta(mint, False, True))], [self.mint])
        setup("accounts", [create(src, 165), init_token(src, self.refund or self.state),
                           create(dst, 165), init_token(dst, payer)], [self.source, self.dest])
        setup("fund", [token_ix(struct.pack("<BQ", 7, 100), meta(mint, False, True),
                                meta(src, False, True), sign)])

        def ix(nonce, mask=7, change=None, raw=None, op=None, version=None, bump=None):
            accs = [meta(self.state, False, True), meta(src, False, True), meta(dst, False, True),
                    meta(mint), meta(TOKEN)]
            accs.extend(meta(k.pubkey(), bool(mask & (1 << i))) for i, k in enumerate(self.voters))
            accs.extend([meta(payer, True, True), meta(SYSTEM)])
            if change:
                accs[change[0]] = change[1]
            data = struct.pack("<BBQQ", int(nonce != 0) if op is None else op,
                               self.bump if bump is None else bump,
                               self.version if version is None else version, nonce)
            return Instruction(self.program, data if raw is None else raw, accs)

        def submit(name, instructions, error=None, failure_index=1):
            snapshot = self.snapshot()
            keys = {a.pubkey for instruction in instructions for a in instruction.accounts if a.is_signer}
            signers = [k for k in self.voters if k.pubkey() in keys]
            result = local.send(prefix + name, instructions, signers, error, failure_index)
            if error:
                check(snapshot == self.snapshot(), f"failed transaction published changes: {name}")
            return result

        submit("live_mint", [ix(0)], 6)
        setup("seal_mint", [token_ix([6, 0, 0], meta(mint, False, True), sign)])
        submit("wrong_beneficiary", [ix(0)], 6)
        setup("set_beneficiary", [token_ix(bytes([6, 2, 1]) + bytes(recipient),
                                            meta(dst, False, True), sign)])
        setup("delegate", [token_ix(struct.pack("<BQ", 4, 1), meta(dst, False, True), meta(payer),
                                    meta(recipient, True))], [self.beneficiary])
        submit("delegated_destination", [ix(0)], 6)
        setup("revoke", [token_ix([5], meta(dst, False, True), meta(recipient, True))], [self.beneficiary])
        submit("before_init", [ix(1)], 7)
        submit("missing_founder", [ix(0, 3)], 10)
        submit("bad_init_nonce", [ix(1, op=0)], 9)
        if self.version == 2:
            rent = rpc("getMinimumBalanceForRentExemption", 0)
            setup("prefund", [transfer(dict(from_pubkey=payer, to_pubkey=self.state, lamports=rent)),
                              transfer(dict(from_pubkey=payer, to_pubkey=recipient, lamports=2*rent))])

            def wrong_refund(name, instruction):
                original = local.payer
                try:
                    local.payer = self.beneficiary
                    submit(name, [instruction], 2)
                finally:
                    local.payer = original

            substitute = (8, meta(recipient, True, True))
            wrong_refund("wrong_refund_init", ix(0, change=substitute))
            submit("init_rollback", [ix(0), ix(0)], 7, 2)
            check(TokenAccount.from_bytes(account(src)[1]).owner == self.refund, "premature custody")
        submit("init", [ix(0)])
        expiry = self.verify_state(0, 0)
        check(TokenAccount.from_bytes(account(src)[1]).owner == self.state, "missing custody")
        submit("reinitialize", [ix(0)], 7)
        submit("missing_signers", [ix(1, 0)], 10)
        for mask in [1, 2, 4]:
            submit(f"single_vote_{mask}", [ix(1, mask)], 10)
        for name, kwargs, error in [
            ("truncated", dict(raw=b"\x01"), 1),
            ("trailing_data", dict(raw=bytes(19)), 1),
            ("unknown_opcode", dict(op=3 if self.refund else 2), 1),
            ("wrong_version", dict(version=self.version+1), 8),
            ("bad_bump", dict(bump=self.bump ^ 1), 5),
            ("wrong_pda", dict(change=(0, meta(recipient, False, True))), 5),
            ("readonly_source", dict(change=(1, meta(src))), 3),
            ("writable_mint", dict(change=(3, meta(mint, False, True))), 3),
            ("alias", dict(change=(2, meta(src, False, True))), 4),
            ("wrong_mint", dict(change=(3, meta(recipient))), 2),
            ("wrong_destination", dict(change=(2, meta(recipient, False, True))), 2),
            ("voter_substitution", dict(change=(5, meta(recipient))), 2),
            ("foreign_token_program", dict(change=(4, meta(Pubkey.from_string(
                "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")))), 2),
        ]:
            submit(name, [ix(1, **kwargs)], error)
        for name, change, error in [
            ("readonly_state", (0, meta(self.state)), 3),
            ("readonly_destination", (2, meta(dst)), 3),
            ("writable_voter", (5, meta(self.voters[0].pubkey(), True, True)), 3),
            ("wrong_source", (1, meta(recipient, False, True)), 2),
            ("duplicate_voter", (6, meta(self.voters[0].pubkey(), True)), 4),
            ("non_executable_token", (4, meta(recipient)), 3),
        ]:
            submit(name, [ix(1, change=change)], error)
        valid = ix(1)
        for name, accounts in [("missing_account", valid.accounts[:-1]),
                               ("extra_account", [*valid.accounts, meta(SYSTEM)])]:
            submit(name, [Instruction(self.program, valid.data, accounts)], 1)
        submit("nonce_gap", [ix(2)], 9)
        # The first CPI executes, then the second instruction fails. All writes roll back.
        failed = submit("transaction_rollback", [ix(1), ix(1)], 9, 2)
        check(any(str(TOKEN) + " success" in line for line in failed["logMessages"]), "CPI missing")
        self.verify_state(0, 0)
        amount = self.reference["events"][0]["amount"]
        check(amount == (25 if self.version == 1 else 20), amount)
        total = 0
        masks = [6, 3] if self.version == 1 else [6, 7, 5]
        for nonce, mask in enumerate(masks, 1):
            receipt = submit(f"pay_{nonce}", [ix(nonce, mask)])
            ret = receipt["returnData"]
            check(ret["programId"] == str(self.program), "return program")
            total += amount
            expected = (self.reference["value"], amount, 60-total, nonce)
            check(struct.unpack("<qQQQ", base64.b64decode(ret["data"][0])) == expected, ret)
            local.records[-1]["receipt"] = list(expected)
            self.verify_state(nonce, total)
            if nonce == 1:
                submit("replay_fresh_message", [ix(nonce, mask)], 9)
        submit("budget_exhausted", [ix(nonce+1)], 12)
        self.verify_state(nonce, total)
        retirement = None
        if self.refund:
            submit("early_retire", [ix(nonce+1, op=2)], 15)
            end = time.monotonic() + 40
            while rpc("getSlot", COMMIT) < expiry:
                check(time.monotonic() < end, "slot clock stopped")
                time.sleep(.2)
            submit("expired_grant", [ix(nonce+1)], 15)
            wrong_refund("wrong_refund_retire", ix(nonce+1, op=2, change=substitute))
            submit("retire_quorum", [ix(nonce+1, 3, op=2)], 10)
            submit("retire_nonce", [ix(nonce, op=2)], 9)
            # A beneficiary can change their own token account after payment.
            setup("delegate_after_expiry", [token_ix(struct.pack("<BQ", 4, 1), meta(dst, False, True),
                  meta(payer), meta(recipient, True))], [self.beneficiary])
            state, before, destination = self.snapshot()
            retire = ix(nonce+1, op=2)
            submit("retire_rollback", [retire, retire], 9, 2)
            submit("retire", [retire])
            final, after, unchanged = self.snapshot()
            expected = before[1][:32] + bytes(self.refund) + before[1][64:]
            check(after == (before[0], expected, before[2]) and unchanged == destination, "custody return")
            terminal = state[1][:48] + struct.pack("<QQ", 2**64-1, 0) + state[1][64:]
            check(final == (state[0], terminal, state[2]), "terminal state")
            submit("retire_replay", [retire], 9)
            setup("restore_destination", [token_ix([5], meta(dst, False, True), meta(recipient, True))],
                  [self.beneficiary])
            submit("retired_init", [ix(0)], 7)
            submit("retired_execute", [ix(nonce+1)], 9)
            retirement = dict(authority=str(self.refund), source_amount=100-total, terminal=True,
                              owner_only_change=True, state_rent=final[2])
        return dict(program=str(self.program), pda=str(self.state), mint=str(mint),
                    binding=self.manifest["binding_sha256"], elf_sha256=sha(self.elf),
                    payments=nonce, retirement=retirement, balances=[100-total, total], remaining=60-total, expiry=expiry)


def run(compiler, output, agent=None):
    output.mkdir()
    with socket.socket() as probe:
        probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        probe.bind(("127.0.0.1", PORT))
    versions = {}
    for command, expected in [("solana-test-validator", "4.4.2"), ("cargo-build-sbf", "4.5.0")]:
        version = subprocess.check_output([command, "--version"], text=True)
        check(version.splitlines()[0].split()[1] == expected, version)
        versions[command] = version.strip()
    local = agent if agent is not None else Local()
    vaults = [Vault("guarded", "treasury", 1), Vault("solana", "treasury-v2", 2)]
    vaults[1].refund = local.payer.pubkey()
    with tempfile.TemporaryDirectory(prefix="qorva-sbf-") as tmp:
        work = Path(tmp)
        cmd = ["solana-test-validator", "--quiet", "--ledger", str(work / "ledger"),
               "--bind-address", "127.0.0.1", "--rpc-port", str(PORT), "--faucet-port", "18901",
               "--dynamic-port-range", "18910-18990", "--mint", str(local.payer.pubkey())]
        for vault in vaults:
            vault.build(compiler, work, output)
            cmd.extend(["--bpf-program", str(vault.program), str(vault.elf)])
        check(len({sha(v.elf) for v in vaults}) == len(vaults), "duplicate generated ELF")
        with (output / "validator.log").open("w") as log:
            validator = subprocess.Popen(cmd, cwd=work, stdout=log, stderr=subprocess.STDOUT)
        try:
            end = time.monotonic() + 60
            while True:
                check(validator.poll() is None and time.monotonic() < end,
                      (output / "validator.log").read_text()[-1800:])
                try:
                    if rpc("getHealth") == "ok" and rpc("getSlot", COMMIT) > 0:
                        break
                except (OSError, RuntimeError):
                    pass
                time.sleep(.3)
            version = rpc("getVersion")
            check(version["solana-core"] == "4.4.2" and version["feature-set"] == 2681577653, version)
            for vault in vaults:
                deployed = account(vault.program)
                loader = Pubkey.from_string("BPFLoaderUpgradeab1e11111111111111111111111")
                address = Pubkey.find_program_address([bytes(vault.program)], loader)[0]
                check(deployed and deployed[0] == str(loader) and
                      deployed[1] == struct.pack("<I", 2) + bytes(address), "program link mismatch")
                owner, data, _ = account(address)
                check(owner == str(loader) and data[:4] == struct.pack("<I", 3)
                      and data[12:45] == b"\x01" + bytes(32), "unexpected upgrade authority")
                check(data[45:] == vault.elf.read_bytes(), "genesis ELF mismatch")
            if agent is not None:
                agent.attach(vaults[0])
            results = [v.exercise(local) for v in vaults]
            report = dict(schema_version=1, network="disposable-localnet", genesis=rpc("getGenesisHash"),
                          runtime=version, tools=versions, vaults=results, transactions=local.records)
            if agent is not None:
                report["agent"] = agent.resolve()
                dump(output / "agent.json", report["agent"])
            dump(output / "report.json", report)
            print("Localnet passed", len(local.records), "confirmed transactions")
        finally:
            if validator.poll() is None:
                validator.send_signal(signal.SIGINT)
                try:
                    validator.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    validator.kill()
                    validator.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--compiler", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    run(args.compiler.resolve(), args.out.resolve())
