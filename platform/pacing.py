"""Bounded loader-v3 staging. The CLI performs the final deployment."""
import base64
import struct
import time

RPC = "https://api.devnet.solana.com"
LOADER = "BPFLoaderUpgradeab1e11111111111111111111111"
CHUNK = 900


def writes(original, image):
    if len(image) != len(original):
        raise ValueError("Invalid buffer size")
    for start in range(0, len(image), CHUNK):
        piece = image[start:start+CHUNK]
        if original[start:start+CHUNK] != piece:
            yield start, piece


def stage_buffer(rpc, payer_file, buffer_file, details, image, existing, progress):
    from solders.hash import Hash
    from solders.instruction import AccountMeta, Instruction
    from solders.keypair import Keypair
    from solders.pubkey import Pubkey
    from solders.system_program import create_account, CreateAccountParams
    from solders.transaction import Transaction
    loader = Pubkey.from_string(LOADER)
    payer = Keypair.from_json(payer_file.read_text())
    buffer = Keypair.from_json(buffer_file.read_text())
    authority = payer.pubkey()
    address = buffer.pubkey()
    if str(authority) != details["payer"] or str(address) != details["buffer"]:
        raise ValueError("Signer changed")
    writable = AccountMeta(address, False, True)

    def send(instructions, signers):
        block = rpc("getLatestBlockhash", {"commitment": "confirmed"})["value"]
        tx = Transaction.new_signed_with_payer(instructions, authority, signers,
                                               Hash.from_string(block["blockhash"]))
        wire = bytes(tx)
        if len(wire) > 1232:
            raise ValueError("Packet exceeds limit")
        signature = rpc("sendTransaction", base64.b64encode(wire).decode(),
                        {"encoding": "base64", "preflightCommitment": "confirmed", "maxRetries": 3})
        if signature != str(tx.signatures[0]):
            raise ValueError("Signature mismatch")
        return signature

    def confirm(signatures):
        for _ in range(24):
            time.sleep(1)
            results = rpc("getSignatureStatuses", signatures)["value"]
            if len(results) != len(signatures) or any(r and r["err"] is not None for r in results):
                raise ValueError("Upload rejected")
            if all(r and r["confirmationStatus"] in ("confirmed", "finalized") for r in results):
                return
        raise TimeoutError("Upload requires reconciliation")

    # solana-loader-v3-interface InitializeBuffer and Write. No authority
    # changes or upgrades are accepted as input to this helper.
    if existing is None:
        size = len(image) + 37
        rent = rpc("getMinimumBalanceForRentExemption", size)
        if rent > details["rent"]:
            raise ValueError("Rent quote changed")
        create = create_account(CreateAccountParams(from_pubkey=authority, to_pubkey=address,
                                lamports=rent, space=size, owner=loader))
        init = Instruction(loader, bytes(4), [writable, AccountMeta(authority, False, False)])
        confirm([send([create, init], [payer, buffer])])
        existing = bytes(len(image))
    chunks = list(writes(existing, image))
    for start in range(0, len(chunks), 5):
        pending = []
        for offset, data in chunks[start:start+5]:
            payload = struct.pack("<IIQ", 1, offset, len(data)) + data
            ix = Instruction(loader, payload, [writable, AccountMeta(authority, True, False)])
            pending.append(send([ix], [payer]))
            time.sleep(.5)
        confirm(pending)
        progress(f"Confirmed {start+len(pending)} of {len(chunks)} upload chunks.")
