"""Build the browser's parameterized vault with the pinned Solana toolchain."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parents[1] / "crates/qorva/src/solana"
# These are data relocations only. Never substitute instruction immediates.
FIELDS = {
    "keys": "PROGRAM REFUND MINT SOURCE DESTINATION BENEFICIARY OWNER GUARDIAN BACKUP",
    "signed": "SOURCE_ID ASSET_ID DESTINATION_ID GRANT AMOUNT RESULT",
    "unsigned": "VERSION BUDGET TTL INITIAL_SOURCE INITIAL_DEST",
    "bytes": "APPROVED DECIMALS",
}
SIZE = 32 + 9*32 + 11*8 + 2
MARKER = hashlib.shake_256(b"qorva/browser/v1").digest(SIZE)
GUEST = """
fn guest(plan: &mut Plan, cap: Cap) -> Result<Answer, ProgramError> {
    let funds = plan.withdraw(cap, SOURCE_ID, ASSET_ID, AMOUNT)?;
    plan.deposit(funds, DESTINATION_ID)?;
    Ok(Ok(RESULT))
}
"""


def generate():
    # Prevent LLVM specializing the runtime against the placeholder bytes.
    extra = """
#[used]
static SETTINGS: [u8; SIZE_BYTES] = *include_bytes!("settings.bin");
fn field<const N: usize>(start: usize) -> [u8; N] {
    core::hint::black_box(&SETTINGS)[start..start+N].try_into().unwrap()
}
""".replace("SIZE_BYTES", str(SIZE))
    expressions = {"BINDING": "field::<32>(0)", "REFUNDABLE": "true"}
    offset = 32
    for group, names in FIELDS.items():
        for name in names.split():
            width, expr = {
                "keys": (32, "Pubkey::new_from_array(field(@))"),
                "signed": (8, "i64::from_le_bytes(field(@))"),
                "unsigned": (8, "u64::from_le_bytes(field(@))"),
                "bytes": (1, "field::<1>(@)[0]"),
            }[group]
            expressions[name] = expr.replace("@", str(offset))
            offset += width
    assert offset == SIZE
    source = (SOURCE / "vault.rs.in").read_text() + GUEST
    source = source.replace("VOTERS[i]", "[OWNER, GUARDIAN, BACKUP][i]")
    source = source.replace("let init =", "let bound_mint = MINT; let refund = REFUND; let init =")
    source = source.replace("MINT.as_ref()", "bound_mint.as_ref()").replace("&REFUND", "&refund")
    return re.sub(r"\b(" + "|".join(expressions) + r")\b",
                  lambda m: expressions[m.group()], source) + extra


def build(work):
    (work / "src").mkdir()
    (work / "src/lib.rs").write_text(generate())
    (work / "src/settings.bin").write_bytes(MARKER)
    for ext in ("toml", "lock"):
        (work / f"Cargo.{ext}").write_text((SOURCE / f"program.{ext}").read_text())
    subprocess.run(["cargo-build-sbf", "--tools-version", "v1.57", "--arch", "v3",
                    "--sbf-out-dir", str(work / "out"), "--", "--locked"], cwd=work, check=True)
    elf = (work / "out/qorva_vault.so").read_bytes()
    assert elf.startswith(b"\x7fELF") and elf.count(MARKER) == 1 and len(elf) < 100000
    info = dict(offset=elf.index(MARKER), size=SIZE, sha256=hashlib.sha256(elf).hexdigest(),
                fields=FIELDS, marker=MARKER.hex())
    (HERE / "vault.bin").write_bytes(elf)
    (HERE / "layout.json").write_text(json.dumps(info, indent=2) + "\n")
    print(len(elf), info["sha256"])


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        build(Path(tmp))
