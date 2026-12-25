use super::{failure, read_text, report};
use qorva::{
    compile, policy, qir,
    wasm::{self, Artifact, Budget, Profile},
    MAX_SOURCE_BYTES,
};
use serde_json::json;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    process::ExitCode,
};

fn save(dir: &Path, artifact: &Artifact<'_>) -> std::io::Result<()> {
    fs::create_dir(dir)?;
    // Write the manifest last. Partial bundles never validate.
    for (name, bytes) in [
        ("program.qir.json", artifact.qir().encode()),
        ("program.wasm", artifact.bytes().to_vec()),
        (
            "manifest.json",
            artifact.manifest().to_string().into_bytes(),
        ),
    ] {
        File::create_new(dir.join(name))?.write_all(&bytes)?;
    }
    Ok(())
}

fn read(dir: &Path, file: &str, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(dir.join(file))?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "artifact exceeds profile limit",
        ));
    }
    Ok(bytes)
}

pub(super) fn command(args: &[String], json: bool) -> ExitCode {
    match execute(args, json) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}
fn execute(args: &[String], json: bool) -> Result<(), ExitCode> {
    let usage = || {
        failure(
            2,
            "E_USAGE",
            "invalid Wasm command, see qorva --help".into(),
            json,
        )
    };
    let command = args[0].as_str();
    let (dir, remaining) = match command {
        "build"
            if args.len() >= 6
                && args[2] == "--target"
                && args[3] == "wasm"
                && args[4] == "--out" =>
        {
            (Some(Path::new(&args[5])), &args[6..])
        }
        "validate" | "run-wasm" if args.len() >= 3 => (Some(Path::new(&args[2])), &args[3..]),
        "differential" if args.len() >= 2 => (None, &args[2..]),
        _ => return Err(usage()),
    };
    let execution = matches!(command, "run-wasm" | "differential");
    let (policy_path, votes) = match remaining {
        [] => (None, vec![]),
        [flag] if flag == "--fixture" => (None, vec![]),
        [flag, path] if flag == "--policy" && !execution => (Some(path), vec![]),
        [flag, path, approve, list, host]
            if flag == "--policy"
                && approve == "--approve"
                && host == "--trust-host"
                && execution =>
        {
            (Some(path), list.split(',').collect())
        }
        _ => return Err(usage()),
    };
    let io = |e: std::io::Error| failure(4, "E_INPUT", e.to_string(), json);
    let source = read_text(&args[1], MAX_SOURCE_BYTES).map_err(io)?;
    let p = compile(&source).map_err(|d| {
        report(&d, &source, &args[1], json);
        ExitCode::from(1)
    })?;
    let reject = |d: qorva::Diagnostic| {
        report(&d, &source, &args[1], json);
        ExitCode::from(6)
    };
    let review;
    let profile = if let Some(path) = policy_path {
        let text = read_text(path, 65536).map_err(io)?;
        review = policy::verify(&p, text.as_bytes()).map_err(|d| {
            report(&d, &text, path, json);
            ExitCode::from(6)
        })?;
        Profile::Guarded(&review)
    } else if remaining.is_empty() {
        Profile::Scalar
    } else {
        Profile::Fixture
    };
    let artifact = wasm::build(&p, profile).map_err(reject)?;
    if let Some(dir) = dir {
        if command == "build" {
            save(dir, &artifact).map_err(io)?;
        }
        artifact
            .validate_files(
                &read(dir, "program.qir.json", qir::MAX_BYTES).map_err(io)?,
                &read(dir, "program.wasm", wasm::MAX_WASM).map_err(io)?,
                &read(dir, "manifest.json", 65536).map_err(io)?,
            )
            .map_err(reject)?;
    }
    let record = match command {
        "differential" => artifact.differential(&votes).map_err(reject)?,
        "run-wasm" => {
            let outcome = artifact
                .execute(&votes, Budget::default())
                .map_err(reject)?;
            let exit = match outcome["status"].as_str() {
                Some("trap") => 3,
                Some("guest_error") => 5,
                _ => 0,
            };
            let record = json!({"schema_version":1,"status":"executed","wasm":outcome});
            if exit != 0 {
                println!("{record}");
                return Err(ExitCode::from(exit));
            }
            record
        }
        _ => {
            json!({"schema_version":1,"status":if command=="build"{"built"}else{"validated"},"manifest":artifact.manifest(),"operations":artifact.qir().operations()})
        }
    };
    println!("{record}");
    Ok(())
}
