"""Stage the existing language front end without the native Wasmtime engine."""
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parents[1] / "crates/qorva/src"
OUT = HERE / "generated"


def stage():
    shutil.copytree(SOURCE, OUT, dirs_exist_ok=True, ignore=shutil.ignore_patterns("wasm"))
    # Preserve include paths relative to the repository and normalize checkout line endings.
    for path in OUT.rglob("*"):
        if path.is_file():
            path.write_bytes(path.read_bytes().replace(b"\r\n", b"\n"))
    policy = OUT / "policy/mod.rs"
    data = policy.read_text().replace("use std::sync::OnceLock;", "")
    first = data.index("fn host_digest()")
    last = data.index("fn inventory(", first)
    policy.write_text(data[:first] + """fn host_digest() -> Result<&'static str, Diagnostic> {
        crate::HOST_ID.get().map(String::as_str).ok_or_else(|| invalid("E_BINDING","missing browser module identity"))
    }
""" + data[last:])
    # Only the type declaration is referenced by the shared policy module.
    wasm = (SOURCE / "wasm/mod.rs").read_text()
    fixture = wasm[wasm.index("pub(crate) struct Fixture"):wasm.index("pub struct Artifact")]
    (OUT / "wasm.rs").write_text("use crate::vault::{Context,Grant,Vault};\n" + fixture)
    with (OUT / "lib.rs").open("a") as dest:
        dest.write('\ninclude!("../browser.rs");\n')


if __name__ == "__main__":
    stage()
    subprocess.run(["cargo", "build", "--release", "--target", "wasm32-unknown-unknown",
                    "--locked"], cwd=HERE, check=True)
