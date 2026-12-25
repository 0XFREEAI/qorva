"""Release gate tests using temporary copies only."""
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

import dependencies
import measure
import rebuild
import verify


class Preview(unittest.TestCase):
    def test_inventory_matches(self):
        self.assertEqual(dependencies.inventory(), json.loads(dependencies.REPORT.read_bytes()))

    def test_unpinned_registry_or_path(self):
        record = {"name": "external", "version": "1.2.3", "checksum": "a" * 64}
        for source in [None, "git+https://example.org/lib", "registry+file:///unknown"]:
            with self.assertRaises(ValueError):
                dependencies.rust({"package": [dict(record, source=source)]}, set())

    def test_modified_npm_inputs(self):
        manifest = json.loads((rebuild.ROOT / dependencies.NODE).read_bytes())
        dep = next(v for k, v in manifest["packages"].items() if k)
        for field, bad in (("resolved", "https://untrusted.invalid/a.tgz"),
                           ("integrity", "sha512-YQ=="), ("integrity", "sha1-AAAA")):
            old = dep[field]
            dep[field] = bad
            with self.assertRaises(ValueError):
                dependencies.npm(manifest)
            dep[field] = old

    def test_repeatable_archive_and_extra_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "a").write_bytes(b"abc")
            hashes = rebuild.inventory(root, ["a"])
            for name in ("one", "two"):
                rebuild.pack(root, hashes, root / name)
                rebuild.verify_zip(root / name, hashes)
            self.assertEqual((root / "one").read_bytes(), (root / "two").read_bytes())
            with zipfile.ZipFile(root / "one", "a") as archive:
                archive.writestr("unexpected.json", b"1")
            with self.assertRaises(ValueError):
                rebuild.verify_zip(root / "one", hashes)

    def test_missing_and_modified_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with self.assertRaises(ValueError):
                rebuild.inventory(root, ["missing"])
            (root / "a").write_bytes(b"a")
            hashes = rebuild.inventory(root, ["a"])
            (root / "a").write_bytes(b"changed")
            with self.assertRaises(ValueError):
                rebuild.compare(hashes, rebuild.inventory(root, ["a"]))
            with self.assertRaises(ValueError):
                rebuild.pack(root, hashes, root / "changed.zip")

    def test_rejects_wrong_localnet_settlement(self):
        row = json.loads((verify.DIRECTORY / "m9-localnet.json").read_bytes())
        row["vaults"]["agent"]["budget"]["reserved"] = 25
        with self.assertRaises(ValueError):
            verify.check_localnet(row, row["binaries"])

    def test_rejects_inconsistent_custody_and_signing_reports(self):
        for change in [
            lambda d: d.update(harnesses={}),
            lambda d: d["vaults"]["transactions"][0].update(case="unknown"),
            lambda d: d["vaults"]["transactions"][3].update(error={"InstructionError": [1, {"Custom": 7}]}),
            lambda d: d["vaults"]["vaults"][1]["retirement"].update(terminal=False),
            lambda d: d["vaults"]["vaults"][1]["retirement"].update(source_amount=39),
            lambda d: d["vaults"]["vaults"][1].update(expiry=0),
            lambda d: d["vaults"]["agent"]["audit"].update(events=10),
            lambda d: d["vaults"]["agent"]["budget"].update(paid_fees=0),
            lambda d: d["qday"]["fresh"].update(evidenceSha256="a"*64),
        ]:
            row = json.loads((verify.DIRECTORY / "m9-localnet.json").read_bytes())
            change(row)
            with self.assertRaises(ValueError):
                verify.check_localnet(row, row["binaries"])

    def test_percentiles(self):
        self.assertEqual(measure.summary(list(range(20, 0, -1))),
                         {"min": 1, "median": 10.5, "p95": 19, "max": 20})
        for times in [[], [0], [True], [-1], [2.5]]:
            with self.assertRaises(ValueError):
                measure.summary(times)

    def test_stale_or_inconsistent_evidence(self):
        for change in [
            lambda b, t: b.update(source_sha256="f" * 64),
            lambda b, t: b["artifacts"].pop(rebuild.ELF),
            lambda b, t: t["binaries"].update(qorva="0" * 64),
            lambda b, t: t["inputs"].pop(rebuild.SOURCE),
            lambda b, t: t["workloads"].pop("proposal"),
            lambda b, t: t["workloads"]["scalar"]["samples_ns"].pop(),
            lambda b, t: t["workloads"]["scalar"]["summary_ns"].update(median=1),
            lambda b, t: t["workloads"]["scalar"]["samples_ns"].append(-1),
        ]:
            build = json.loads(verify.REBUILD.read_bytes())
            bench = json.loads(verify.BENCH.read_bytes())
            change(build, bench)
            with self.assertRaises(ValueError):
                verify.validate_reports(build, bench)


if __name__ == "__main__":
    unittest.main()
