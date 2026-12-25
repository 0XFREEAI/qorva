"""Collect public observations from completed disposable validator runs."""
import argparse
import json
from pathlib import Path

from rebuild import digest, require, write


def check(record, binaries):
    require(record["schema"] == 1 and record["binaries"] == binaries, "localnet binary identity")
    run = record["vaults"]
    require(run["network"] == "disposable-localnet" and
            run["runtime"]["solana-core"] == "4.4.2", "validator profile")
    rows = run["transactions"]
    require(len(rows) == len({r["signature"] for r in rows}) == 95 and
            sum(r["error"] is not None for r in rows) == 73, "transaction coverage")
    require([v["balances"] for v in run["vaults"]] == [[50, 50], [40, 60]] and
            len({v["elf_sha256"] for v in run["vaults"]}) == 2, "vault results")
    agent = run["agent"]
    require(agent["operation"]["phase"] == "finalized" and not agent["duplicate_settlement_changed"]
            and agent["budget"]["reserved"] == 0 and agent["budget"]["settled"] == 25 and
            agent["transaction"] == next(r["signature"] for r in rows if r["case"] == "guarded/pay_1"),
            "agent result")
    for name, count in [("fresh", 8), ("retained", 7)]:
        row = record["qday"][name]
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
    summary = dict(schema=1, binaries=hashes,
                   vaults=json.loads((args.vaults / "report.json").read_bytes()), qday={})
    for mode in ["fresh", "retained"]:
        report = json.loads((args.qday / (mode + "-report.json")).read_bytes())
        require(report["evidenceSha256"] == digest((args.qday / (mode + "-evidence.json")).read_bytes()),
                "local evidence changed")
        summary["qday"][mode] = report
    check(summary, hashes)
    write(args.out, summary)
