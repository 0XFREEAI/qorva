"""Collect public observations from completed disposable validator runs."""
import argparse
import json
from pathlib import Path

from rebuild import ROOT, digest, require, write


def harnesses():
    return {n: digest((ROOT / n).read_bytes().replace(b"\r\n", b"\n")) for n in (
        "tools/solana/localnet.py", "tools/solana/agent_localnet.py",
        "adapters/qday/localnet.py", "adapters/qday/adapter.mjs", "adapters/qday/network.mjs",
        "adapters/qday/evidence.mjs", "adapters/qday/protocol.mjs", "adapters/qday/package-lock.json",
    )}


def expected_cases():
    # These are independent expectations. Counts alone can hide a lost negative test.
    common = {
        0: "mint accounts fund seal_mint set_beneficiary delegate revoke init pay_1 pay_2",
        1: "truncated trailing_data unknown_opcode missing_account extra_account",
        2: "wrong_mint wrong_destination voter_substitution foreign_token_program wrong_source",
        3: "readonly_source writable_mint readonly_state readonly_destination writable_voter non_executable_token",
        4: "alias duplicate_voter",
        5: "bad_bump wrong_pda",
        6: "live_mint wrong_beneficiary delegated_destination",
        7: "before_init reinitialize",
        8: "wrong_version",
        9: "bad_init_nonce nonce_gap transaction_rollback replay_fresh_message",
        10: "missing_founder missing_signers single_vote_1 single_vote_2 single_vote_4",
        12: "budget_exhausted",
    }
    extra = {
        0: "prefund pay_3 delegate_after_expiry retire restore_destination",
        2: "wrong_refund_init wrong_refund_retire",
        7: "init_rollback retired_init",
        9: "retire_nonce retire_rollback retire_replay retired_execute",
        10: "retire_quorum",
        15: "early_retire expired_grant",
    }
    expected = {}
    for prefix, cases in [("guarded", common), ("solana", common), ("solana", extra)]:
        for code, names in cases.items():
            for case in names.split():
                index = 2 if case.endswith("_rollback") else 1
                error = {"InstructionError": [index, {"Custom": code}]} if code else None
                expected[f"{prefix}/{case}"] = error
    return expected


def check(record, binaries, qday_dir=None):
    require(record["schema"] == 1 and record["binaries"] == binaries, "localnet binary identity")
    require(record.get("harnesses") == harnesses(), "stale validator harnesses")
    run = record["vaults"]
    require(run["network"] == "disposable-localnet" and
            run["runtime"]["solana-core"] == "4.4.2", "validator profile")
    rows = run["transactions"]
    require(len(rows) == len({r["signature"] for r in rows}) == 108 and
            sum(r["error"] is not None for r in rows) == 83, "transaction coverage")
    require([v["balances"] for v in run["vaults"]] == [[50, 50], [40, 60]] and
            len({v["elf_sha256"] for v in run["vaults"]}) == 2, "vault results")
    cases = {r["case"]: r for r in rows}
    require(len(cases) == len(rows) and all(
        0 < r["units"] <= r["limit"] <= 200000 and 0 < r["wire_bytes"] <= 1232 and
        0 < r["message_keys"] <= 12 for r in rows), "transaction limits or duplicate cases")
    legacy, vault = run["vaults"]
    exit_record = vault["retirement"]
    require(legacy["retirement"] is None and exit_record["terminal"] is True and
            exit_record["owner_only_change"] is True and exit_record["source_amount"] == 40 and
            exit_record["state_rent"] > 0 and vault["remaining"] == 0, "custody return")
    require({k: v["error"] for k, v in cases.items()} == expected_cases(), "unexpected case or outcome")
    require(cases["solana/retire"]["error"] is None and
            cases["solana/early_retire"]["slot"] < vault["expiry"] <= cases["solana/retire"]["slot"],
            "expiry boundary")
    agent = run["agent"]
    paid = cases["guarded/pay_1"]
    receipt = agent["operation"]["receipt"]
    require(agent["audit"] == dict(schema=1, consistent=True, events=11, policy_id=agent["policy_id"])
            and len(agent["events"]) == 11 and agent["duplicate_permits"] == 0
            and agent["program"] == legacy["program"] and agent["elf_sha256"] == legacy["elf_sha256"]
            and agent["genesis"] == run["genesis"] and paid["error"] is None
            and receipt["finalized_slot"] == paid["slot"] and receipt["amount"] == 25
            and receipt["fee_lamports"] == paid["fee"] == agent["budget"]["paid_fees"]
            and agent["budget"]["held_fees"] == 0, "agent audit and receipt")
    require(agent["operation"]["phase"] == "finalized" and not agent["duplicate_settlement_changed"]
            and agent["budget"]["reserved"] == 0 and agent["budget"]["settled"] == 25 and
            agent["transaction"] == next(r["signature"] for r in rows if r["case"] == "guarded/pay_1"),
            "agent result")
    for name, count in [("fresh", 8), ("retained", 7)]:
        row = record["qday"][name]
        bundle = (qday_dir / f"{name}-evidence.json" if qday_dir else
                  ROOT / "docs/evidence" / f"m9-{name}-evidence.json")
        require(digest(bundle.read_bytes()) == row["evidenceSha256"], "signed record digest")
        require(row["network"] == "localnet" and row["cacheAndUploadClosed"] and
                row["originalInRecovery"] is False and row["recoveryTransactions"] == count and
                len(row["ids"]["recover"]) == count and row["claimSlot"] <= row["checkedSlot"]
                and [x["reason"] for x in row["negativeSimulations"]] ==
                ["InvalidChunk", "InvalidRecoveryProof"], name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--vaults", type=Path, required=True)
    parser.add_argument("--qday", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    require(not args.out.exists(), "use a new output")
    hashes = {n: digest((args.bin_dir / n).read_bytes()) for n in ("qorva", "qorva-agent")}
    summary = dict(schema=1, binaries=hashes, harnesses=harnesses(),
                   vaults=json.loads((args.vaults / "report.json").read_bytes()), qday={})
    for mode in ["fresh", "retained"]:
        report = json.loads((args.qday / (mode + "-report.json")).read_bytes())
        require(report["evidenceSha256"] == digest((args.qday / (mode + "-evidence.json")).read_bytes()),
                "local evidence changed")
        summary["qday"][mode] = report
    check(summary, hashes, args.qday)
    write(args.out, summary)
