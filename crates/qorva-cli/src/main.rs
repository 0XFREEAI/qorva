mod backend;
mod migration;
use qorva::vault::{Context, Operation, Policy, Vault};
use qorva::{compile, policy, run, Diagnostic, Limits, MAX_SOURCE_BYTES};
use std::{
    env,
    fs::File,
    io::{self, Read},
    process::ExitCode,
};

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < '\u{20}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn report(d: &Diagnostic, source: &str, file: &str, json: bool) {
    let (line, column) = d.location(source);
    if json {
        let inner = diagnostic_fields(d, file, line, column);
        println!("{{\"schema_version\":1,\"status\":\"error\",\"diagnostic\":{{{inner}}}}}");
    } else {
        eprintln!("{file}:{line}:{column}: {}: {}", d.code, d.message);
    }
}
fn diagnostic_fields(d: &Diagnostic, file: &str, line: usize, column: usize) -> String {
    format!("\"code\":{},\"severity\":\"error\",\"message\":{},\"file\":{},\"span\":{{\"start\":{},\"end\":{}}},\"line\":{},\"column\":{}", quote(d.code), quote(&d.message), quote(file), d.span.start, d.span.end, line, column)
}
fn failure(code: u8, name: &'static str, message: String, json: bool) -> ExitCode {
    report(
        &Diagnostic {
            code: name,
            message,
            span: qorva::Span { start: 0, end: 0 },
        },
        "",
        "",
        json,
    );
    ExitCode::from(code)
}
fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().skip(1).collect();
    let json = args.iter().any(|s| s == "--json");
    args.retain(|s| s != "--json");
    if args == ["--version"] {
        println!("qorva {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args == ["--help"] || args.is_empty() {
        println!("QORVA by 0xFree\nUsage: qorva <check|run|simulate> <file.qorva> [--json]\n       qorva verify <source> <policy.json> [--json]\n       qorva inspect --security-abi <source> <policy.json>\n       qorva replay <source> <policy.json> <report.json>\n       qorva simulate <source> --policy <policy.json> --approve <domain,...> --trust-host\n       qorva diff <from.qorva> <from.json> <to.qorva> <to.json>\n       qorva migrate <from.qorva> <from.json> <to.qorva> <to.json> --governors <domains> --approve <domains> --expires-at <slot> --trust-host [--prepay <domains>]\n       qorva build <source> --target wasm --out <new-directory> [profile]\n       qorva build <source> --target solana --out <new-directory> --policy <file.json> --deployment <public.json> [--qir <file>]\n       qorva validate <source> <directory> [profile]\n       qorva run-wasm <source> <directory> [profile] [votes]\n       qorva differential <source> [profile] [votes]\n       profile = --fixture | --policy <file.json>   votes = --approve <domain,...> --trust-host\nResearch preview. Interpreter and Wasm balances are simulated. Solana builds emit localnet source.");
        return ExitCode::SUCCESS;
    }
    if matches!(
        args[0].as_str(),
        "build" | "validate" | "run-wasm" | "differential"
    ) {
        return backend::command(&args, json);
    }
    if matches!(args[0].as_str(), "diff" | "migrate") {
        return migration::command(&args, json);
    }
    if args[0] == "inspect"
        && args.get(1).is_some_and(|arg| arg == "--security-abi")
        && args.len() == 4
    {
        args.remove(1);
    } else if !matches!(
        (args[0].as_str(), args.len()),
        ("run" | "check" | "simulate", 2) | ("verify", 3) | ("replay", 4)
    ) && !(args[0] == "simulate"
        && (args.len() == 6 || (args.len() == 7 && args[6] == "--trust-host"))
        && args[2] == "--policy"
        && args[4] == "--approve")
    {
        return failure(
            2,
            "E_USAGE",
            "invalid arguments, see qorva --help".into(),
            json,
        );
    }
    let source = match read_text(&args[1], MAX_SOURCE_BYTES) {
        Ok(s) => s,
        Err(e) => return failure(4, "E_INPUT", e.to_string(), json),
    };
    let program = match compile(&source) {
        Ok(p) => p,
        Err(d) => {
            report(&d, &source, &args[1], json);
            return ExitCode::from(1);
        }
    };
    if args.len() > 2 {
        return review_command(&args, &program, &source, json);
    }
    if args[0] == "check" {
        if json {
            println!("{{\"schema_version\":1,\"status\":\"checked\"}}");
        } else {
            println!("Checked {}", args[1]);
        }
        return ExitCode::SUCCESS;
    }
    if args[0] == "simulate" {
        return simulate(&program, &source, &args[1], json);
    }
    match run(&program, Limits::default()) {
        Ok(v) => {
            if json {
                println!("{{\"schema_version\":1,\"status\":\"returned\",\"value\":{v}}}");
            } else {
                println!("{v}");
            }
            ExitCode::SUCCESS
        }
        Err(d) => {
            report(&d, &source, &args[1], json);
            ExitCode::from(3)
        }
    }
}

fn simulate(program: &qorva::Program, source: &str, file: &str, json: bool) -> ExitCode {
    let policy = Policy {
        principal: 42,
        source: 1,
        destination: 2,
        asset: 7,
        version: 1,
        domain: 10,
        budget: 60,
    };
    let mut vault = Vault::new(policy, 100, 0).expect("valid demo policy");
    let grant = vault.issue(Operation::Transfer, 40, 100);
    let context = Context {
        principal: policy.principal,
        slot: 50,
    };
    let result = vault.execute(program, grant, context, Limits::default());
    let b = vault.balances();
    if json {
        let fields = match &result {
            Ok(receipt) => format!("\"status\":\"committed\",\"value\":{}", receipt.value),
            Err(d) => {
                let (line, col) = d.location(source);
                let diagnostic = diagnostic_fields(d, file, line, col);
                format!("\"status\":\"rolled_back\",\"diagnostic\":{{{diagnostic}}}")
            }
        };
        let event = vault.events().first().map(|e|format!(
            "{{\"source\":{},\"destination\":{},\"asset\":{},\"amount\":{},\"principal\":{},\"version\":{},\"domain\":{},\"epoch\":{}}}",
            e.source,e.destination,e.asset,e.amount,e.principal,e.version,e.domain,e.epoch
        )).unwrap_or_default();
        println!("{{\"schema_version\":1,{fields},\"balances\":{{\"source\":{},\"destination\":{},\"remaining\":{}}},\"events\":[{event}],\"obligations\":[]}}",b.source,b.destination,b.remaining);
    } else {
        match &result {
            Ok(receipt) => println!("Committed simulation, returned {}", receipt.value),
            Err(d) => {
                report(d, source, file, false);
                eprintln!("Simulation rolled back");
            }
        }
        println!(
            "source={} destination={} remaining={} events={}",
            b.source,
            b.destination,
            b.remaining,
            vault.events().len()
        );
    }
    match result {
        Ok(_) => ExitCode::SUCCESS,
        Err(d) if d.code == "G_ERR" => ExitCode::from(5),
        Err(_) => ExitCode::from(3),
    }
}

fn read_text(path: &str, limit: usize) -> io::Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("input exceeds {limit} bytes"),
        ));
    }
    String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn review_command(args: &[String], p: &qorva::Program, source: &str, json: bool) -> ExitCode {
    let command = args[0].as_str();
    let path = if command == "simulate" {
        &args[3]
    } else {
        &args[2]
    };
    let policy = match read_text(path, 65536) {
        Ok(s) => s,
        Err(e) => return failure(4, "E_INPUT", e.to_string(), json),
    };
    let review = match policy::verify(p, policy.as_bytes()) {
        Ok(review) => review,
        Err(d) => {
            report(&d, &policy, path, json);
            return ExitCode::from(6);
        }
    };
    match command {
        "inspect" => println!("{}", review.abi()),
        "verify" => {
            if json {
                println!("{}", review.report());
            } else {
                for f in review.findings() {
                    println!(
                        "{} {} {:?} ({}/{}) {}",
                        f.scenario.as_deref().unwrap_or("program"),
                        f.property,
                        f.status,
                        f.explored,
                        f.bound,
                        f.reason
                    );
                    if f.status == policy::Status::Violated {
                        println!("{}", f.trace);
                    }
                }
            }
            if !review.passed() {
                return ExitCode::from(6);
            }
        }
        "replay" => {
            let evidence = match read_text(&args[3], policy::MAX_REPORT) {
                Ok(s) => s,
                Err(e) => return failure(4, "E_INPUT", e.to_string(), json),
            };
            if let Err(d) = review.replay(&evidence) {
                report(&d, &evidence, &args[3], json);
                return ExitCode::from(6);
            }
            println!(
                "{}",
                serde_json::json!({"schema_version":1,"status":"reproduced","properties_passed":review.passed()})
            );
        }
        "simulate" => {
            let votes: Vec<_> = args[5].split(',').collect();
            match review.simulate(&votes, args.len() == 7) {
                Ok(r) => println!(
                    "{}",
                    serde_json::json!({"schema_version":1,"status":"committed","receipt":r,"obligations":[]})
                ),
                Err(d) => {
                    report(&d, source, &args[1], json);
                    return ExitCode::from(if d.code.starts_with("R_") { 3 } else { 6 });
                }
            }
        }
        _ => unreachable!(),
    }
    ExitCode::SUCCESS
}
