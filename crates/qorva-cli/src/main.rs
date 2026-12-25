use qorva::{compile, run, Diagnostic, Limits, MAX_SOURCE_BYTES};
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
        let inner = format!("\"code\":{},\"severity\":\"error\",\"message\":{},\"file\":{},\"span\":{{\"start\":{},\"end\":{}}},\"line\":{},\"column\":{}", quote(d.code), quote(&d.message), quote(file), d.span.start, d.span.end, line, column);
        println!("{{\"schema_version\":1,\"status\":\"error\",\"diagnostic\":{{{inner}}}}}");
    } else {
        eprintln!("{file}:{line}:{column}: {}: {}", d.code, d.message);
    }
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
        println!("QORVA by 0xFree\nUsage: qorva <check|run> <file.qorva> [--json]\nResearch preview. No blockchain backend or host effects.");
        return ExitCode::SUCCESS;
    }
    if args.len() != 2 || !matches!(args[0].as_str(), "check" | "run") {
        return failure(
            2,
            "E_USAGE",
            "expected qorva <check|run> <file.qorva> [--json]".into(),
            json,
        );
    }
    let source: io::Result<String> = (|| {
        let mut bytes = Vec::new();
        File::open(&args[1])?
            .take(MAX_SOURCE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_SOURCE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "source exceeds 262144 bytes",
            ));
        }
        String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    })();
    let source = match source {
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
    if args[0] == "check" {
        if json {
            println!("{{\"schema_version\":1,\"status\":\"checked\"}}");
        } else {
            println!("Checked {}", args[1]);
        }
        return ExitCode::SUCCESS;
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
