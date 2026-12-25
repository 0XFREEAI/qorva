//! Single-session migration demo. Inputs are never written back to disk.
use super::{failure, read_text, report};
use qorva::{
    compile,
    migration::{compare, ManagedVault},
    policy::{verify, Review, Status},
    Diagnostic, Program, MAX_SOURCE_BYTES,
};
use serde_json::{json, Value};
use std::process::ExitCode;

fn load(source_path: &str, policy_path: &str, json: bool) -> Result<(Program, String), ExitCode> {
    let read = |path: &str, limit| {
        read_text(path, limit).map_err(|e| failure(4, "E_INPUT", e.to_string(), json))
    };
    let source = read(source_path, MAX_SOURCE_BYTES)?;
    let program = compile(&source).map_err(|d| {
        report(&d, &source, source_path, json);
        ExitCode::from(1)
    })?;
    Ok((program, read(policy_path, 65536)?))
}

fn review<'a>(p: &'a Program, text: &str, path: &str, json: bool) -> Result<Review<'a>, ExitCode> {
    verify(p, text.as_bytes()).map_err(|d| {
        report(&d, text, path, json);
        ExitCode::from(6)
    })
}

fn simulate(
    from: &Review<'_>,
    to: &Review<'_>,
    args: &[String],
    expiry: u64,
) -> Result<Value, Diagnostic> {
    let governors: Vec<_> = args[6].split(',').collect();
    let approvals: Vec<_> = args[8].split(',').collect();
    let mut vault = ManagedVault::open("cli-vault", from, &governors, true)?;
    if let Some(prepay) = args.get(13) {
        vault.transfer(
            vault.issue_transfer(),
            &prepay.split(',').collect::<Vec<_>>(),
        )?;
    }
    let plan = vault.propose(to, expiry)?;
    let approval = vault.approve(&plan, &approvals)?;
    let receipt = vault.execute(&plan, &approval)?;
    Ok(
        json!({"schema_version":1,"status":"migrated","simulation":true,"receipt":receipt,"events":vault.events()}),
    )
}

pub(super) fn command(args: &[String], json: bool) -> ExitCode {
    let diff = args[0] == "diff";
    let expiry = if diff && args.len() == 5 {
        None
    } else if !diff
        && (args.len() == 12 || (args.len() == 14 && args[12] == "--prepay"))
        && args[5] == "--governors"
        && args[7] == "--approve"
        && args[9] == "--expires-at"
        && args[11] == "--trust-host"
    {
        let Ok(n) = args[10].parse::<u64>() else {
            return failure(2, "E_USAGE", "expected unsigned expiry slot".into(), json);
        };
        Some(n)
    } else {
        return failure(
            2,
            "E_USAGE",
            "invalid migration command, see qorva --help".into(),
            json,
        );
    };
    let execute = || -> Result<ExitCode, ExitCode> {
        let (p, a) = load(&args[1], &args[2], json)?;
        let (q, b) = load(&args[3], &args[4], json)?;
        let from = review(&p, &a, &args[2], json)?;
        let to = review(&q, &b, &args[4], json)?;
        if let Some(expiry) = expiry {
            match simulate(&from, &to, args, expiry) {
                Ok(value) => println!("{value}"),
                Err(d) => {
                    return Err(failure(
                        if d.code.starts_with("R_") { 3 } else { 6 },
                        d.code,
                        d.message,
                        json,
                    ));
                }
            }
        } else {
            let difference = compare(&from, &to);
            println!(
                "{}",
                json!({"schema_version":1,"status":if difference.status==Status::Checked{"eligible"}else{"rejected"},"difference":difference})
            );
            if difference.status != Status::Checked {
                return Err(ExitCode::from(6));
            }
        }
        Ok(ExitCode::SUCCESS)
    };
    execute().unwrap_or_else(|code| code)
}
