use qorva_agent::{decode, execute, propose, Error, INPUT_LIMIT};
use serde_json::{json, Value};
use std::{
    env,
    io::{self, Read},
    path::Path,
    process::ExitCode,
};

fn run() -> Result<Value, Error> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() != 2 || (args[0] != "operator" && args[0] != "propose") {
        return Err(Error::Rejected(
            "usage_qorva_agent_operator_or_propose_ledger",
        ));
    }
    let mut bytes = Vec::new();
    io::stdin()
        .take(INPUT_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Rejected("stdin"))?;
    let db = Path::new(&args[1]);
    if args[0] == "propose" {
        propose(db, &bytes)
    } else {
        execute(db, decode(&bytes)?)
    }
}

fn main() -> ExitCode {
    let (code, result) = match run() {
        Ok(result) => (0, result),
        Err(e) => {
            let (status, kind) = match e {
                Error::Json(_) => (2, "invalid_json"),
                Error::Rejected(message) => (3, message),
                Error::Storage(_) => (5, "storage_unavailable"),
            };
            (status, json!({"schema":1,"error":kind}))
        }
    };
    println!("{result}");
    ExitCode::from(code)
}
