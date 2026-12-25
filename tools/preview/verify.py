"""Verify the review evidence and optionally the exact published ZIP without executing it."""
import argparse
import json
from pathlib import Path
import re

from dependencies import inventory, REPORT
from localnet import check as check_localnet
from measure import validate, workload_hashes
from rebuild import (BINARIES, BUNDLE, ELF, ROOT, compare, digest, inputs, require,
                     source_hash, verify_zip)

DIRECTORY = ROOT / "docs/evidence"
REBUILD = DIRECTORY / "m9-rebuild.json"
BENCH = DIRECTORY / "m9-benchmarks.json"


def validate_reports(build, bench):
    require(build["schema"] == 1 and build["builds"] == 2 and build["sbf"] is True,
            "rebuild profile")
    require(build["source_sha256"] == bench["source_sha256"] == source_hash(inputs()),
            "stale source")
    files = build["artifacts"]
    require(set(files) == {*BINARIES, *BUNDLE, "review.json", ELF}, "artifact scope")
    for sha in [*files.values(), build["archive_sha256"]]:
        require(re.fullmatch("[a-f0-9]{64}", sha), "digest format")
    require(files["wasm/program.qir.json"] == files["solana/program.qir.json"], "QIR mismatch")
    compare({name: files[name] for name in BINARIES}, bench["binaries"])
    compare(workload_hashes(), bench["inputs"])
    validate(bench)


def docs():
    for path in [*ROOT.glob("*.md"), *(ROOT / "docs").rglob("*.md"), *(ROOT / "spec").glob("*.md")]:
        for link in re.findall(r"\]\(([^\s)]+)\)", path.read_text(encoding="utf8")):
            if link.startswith(("https://", "http://", "#", "mailto:")):
                continue
            target = (path.parent / link.split("#")[0]).resolve()
            require(target.is_relative_to(ROOT) and target.exists(), f"{path.name}: {link}")


def main(archive):
    build = json.loads(REBUILD.read_bytes())
    bench = json.loads(BENCH.read_bytes())
    validate_reports(build, bench)
    require(json.loads(REPORT.read_bytes()) == inventory(), "dependency inventory drift")
    check_localnet(json.loads((DIRECTORY / "m9-localnet.json").read_bytes()), bench["binaries"])
    docs()
    if archive:
        require(digest(archive.read_bytes()) == build["archive_sha256"], "archive digest")
        verify_zip(archive, build["artifacts"])
    print("Verified build inputs, inventory, benchmark samples, validator summary, binary bindings and documentation")
    if archive:
        print("Verified archive and all 12 artifacts")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path)
    main(parser.parse_args().archive)
