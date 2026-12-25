"""Rebuild from two clean source trees and compare every deliverable."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
BINARIES = ("qorva", "qorva-agent")
SOURCE = "examples/guarded.qorva"
POLICY = "examples/treasury.json"
DEPLOYMENT = "examples/solana-public.json"
BUNDLE = ("wasm/program.qir.json", "wasm/program.wasm", "wasm/manifest.json",
          "solana/program.qir.json", "solana/manifest.json", "solana/Cargo.toml",
          "solana/Cargo.lock", "solana/src/lib.rs")
ELF = "solana/qorva_vault.so"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def canonical(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":")).encode()


def write(path, obj):
    path.write_bytes((json.dumps(obj, indent=2, sort_keys=True) + "\n").encode())


def inputs():
    paths = [ROOT / n for n in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
                               SOURCE, POLICY, DEPLOYMENT)]
    for name in ("qorva", "qorva-agent", "qorva-cli"):
        crate = ROOT / "crates" / name
        paths.append(crate / "Cargo.toml")
        paths.extend(p for p in (crate / "src").rglob("*") if p.is_file())
    result = {}
    for path in sorted(paths):
        require(not path.is_symlink(), "symlink in build inputs")
        result[path.relative_to(ROOT).as_posix()] = path.read_bytes().replace(b"\r\n", b"\n")
    return result


def source_hash(files):
    return digest(canonical({k: digest(v) for k, v in files.items()}))


def run(args, cwd, env=None):
    return subprocess.run(args, cwd=cwd, env=env, check=True,
                          stdout=subprocess.PIPE, timeout=1800).stdout


def generate(root, compiler, dest):
    def cli(*args):
        row = json.loads(run([compiler, *args, "--json"], root))
        require(row["schema_version"] == 1, "schema")
        return row
    review = cli("verify", SOURCE, POLICY)
    require(review["status"] == "checked" and len(review["properties"]) == 8 and
            all(p["status"] == "CHECKED" for p in review["properties"]), "policy gate")
    write(dest / "review.json", review)
    wasm = dest / "wasm"
    solana = dest / "solana"
    cli("build", SOURCE, "--target", "wasm", "--out", wasm, "--policy", POLICY)
    cli("validate", SOURCE, wasm, "--policy", POLICY)
    paid = cli("run-wasm", SOURCE, wasm, "--policy", POLICY,
               "--approve", "guardian,backup", "--trust-host")["wasm"]
    require(paid["balances"] == {"source": 75, "destination": 25, "remaining": 35}, "execution")
    cli("build", SOURCE, "--target", "solana", "--out", solana,
        "--policy", POLICY, "--deployment", DEPLOYMENT, "--qir", wasm / "program.qir.json")
    check_bundle(dest, compiler)


def check_bundle(dest, compiler):
    a = json.loads((dest / "wasm/manifest.json").read_bytes())
    b = json.loads((dest / "solana/manifest.json").read_bytes())
    review = json.loads((dest / "review.json").read_bytes())
    qir = (dest / "wasm/program.qir.json").read_bytes()
    require(qir == (dest / "solana/program.qir.json").read_bytes(), "QIR substitution")
    require(a["qir_sha256"] == b["identity"]["qir_sha256"] == digest(qir), "QIR binding")
    require(a["wasm_sha256"] == digest((dest / "wasm/program.wasm").read_bytes()), "Wasm binding")
    require(b["rust_sha256"] == digest((dest / "solana/src/lib.rs").read_bytes()), "Rust binding")
    require(b["binding_sha256"] == digest(canonical(b["identity"])), "deployment binding")
    require(review["security_abi"]["host_executable_sha256"] == digest(compiler.read_bytes()),
            "wrong compiler")
    require(a["review_sha256"] == b["review_sha256"] == digest(canonical(review)), "review binding")


def inventory(dest, expected):
    paths = list(dest.rglob("*"))
    require(not any(p.is_symlink() for p in paths), "unexpected symlink")
    names = {p.relative_to(dest).as_posix() for p in paths if p.is_file()}
    require(names == set(expected), f"artifact set differs: {names ^ set(expected)}")
    return {name: digest((dest / name).read_bytes()) for name in sorted(names)}


def compare(left, right):
    changed = sorted(k for k in set(left) | set(right) if left.get(k) != right.get(k))
    require(not changed, f"rebuild mismatch: {changed}")


def pack(folder, hashes, path):
    # Fixed timestamps and file modes. No compressor-specific metadata.
    with zipfile.ZipFile(path, "x", compression=zipfile.ZIP_STORED) as archive:
        for name, expected in sorted(hashes.items()):
            data = (folder / name).read_bytes()
            require(digest(data) == expected, f"changed before packaging: {name}")
            info = zipfile.ZipInfo(name, date_time=(2000, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.external_attr = (0o100755 if name in BINARIES else 0o100644) << 16
            archive.writestr(info, data)


def verify_zip(path, hashes):
    with zipfile.ZipFile(path) as archive:
        require(archive.namelist() == sorted(hashes), "archive file set or order")
        for name, sha in hashes.items():
            require(digest(archive.read(name)) == sha, f"archive mismatch: {name}")


def build(work, files, sbf):
    work.mkdir()
    for name, data in files.items():
        path = work / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    out = work / "deliverables"
    out.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.startswith(("CARGO_TARGET_", "RUSTFLAGS",
           "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"))}
    env.update(CARGO_INCREMENTAL="0", CARGO_NET_OFFLINE="true", SOURCE_DATE_EPOCH="946684800",
               TZ="UTC", LC_ALL="C", CARGO_TARGET_DIR=str(work / "target"))
    # Wasmtime generates Rust sources under the Cargo target directory.
    # Canonicalize embedded file!() paths without rewriting executable bytes.
    home = Path(env.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([
        f"--remap-path-prefix={work}=/qorva", f"--remap-path-prefix={home}=/cargo"])
    run(["cargo", "build", "--release", "--frozen", "--bin", "qorva", "--bin", "qorva-agent"],
        work, env)
    for name in BINARIES:
        shutil.copyfile(work / "target/release" / name, out / name)
        (out / name).chmod(0o755)
    generate(work, out / "qorva", out)
    if sbf:
        del env["CARGO_ENCODED_RUSTFLAGS"]
        env["CARGO_TARGET_DIR"] = str(work / "sbf-target")
        run(["cargo-build-sbf", "--offline", "--tools-version", "v1.57", "--arch", "v3",
             "--sbf-out-dir", str(work / "sbf"), "--", "--locked"], out / "solana", env)
        binary = work / "sbf/qorva_vault.so"
        require(binary.read_bytes().startswith(b"\x7fELF"), "invalid ELF")
        shutil.copyfile(binary, out / ELF)
    hashes = inventory(out, [*BINARIES, *BUNDLE, "review.json"] + ([ELF] if sbf else []))
    pack(out, hashes, work / "preview.zip")
    verify_zip(work / "preview.zip", hashes)
    return hashes


def rebuild(out, sbf):
    require(platform.system() == "Linux" and platform.machine() == "x86_64", "Linux x86_64 only")
    out.mkdir()
    files = inputs()
    tools = {name: run([name, flag], ROOT).decode().strip()
             for name, flag in (("rustc", "-vV"), ("cargo", "-V"), ("cc", "-dumpfullversion"),
                                ("ld", "--version"))}
    tools["ld"] = tools["ld"].splitlines()[0]
    require(tools["rustc"].startswith("rustc 1.98.1 "), "toolchain")
    if sbf:
        tools["cargo-build-sbf"] = run(["cargo-build-sbf", "--version"], ROOT).decode().strip()
        require(tools["cargo-build-sbf"].startswith("cargo-build-sbf 4.5.0"), "SBF builder")
    with tempfile.TemporaryDirectory(prefix="qorva-rebuild-") as tmp:
        a, b = Path(tmp) / "a", Path(tmp) / "different-root"
        left = build(a, files, sbf)
        print("First clean build", left, flush=True)
        right = build(b, files, sbf)
        print("Second clean build", right, flush=True)
        if left != right:
            for root in (a, b):
                shutil.copyfile(root / "preview.zip", out / (root.name + "-mismatch.zip"))
        compare(left, right)
        one, two = (p / "preview.zip" for p in (a,b))
        require(one.read_bytes() == two.read_bytes(), "ZIP bytes differ")
        shutil.copyfile(one, out / "preview.zip")
        write(out / "rebuild.json", dict(schema=1, builds=2, sbf=sbf, tools=tools,
              source_sha256=source_hash(files), artifacts=left, archive_sha256=digest(one.read_bytes())))
    print("Independent clean builds matched", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--sbf", action="store_true")
    args = parser.parse_args()
    rebuild(args.out.resolve(), args.sbf)
