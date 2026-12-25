use std::process::{Command, Output};
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qorva"))
        .args(args)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .output()
        .unwrap()
}
#[test]
fn real_program_prints_value() {
    let o = cli(&["run", "examples/hello.qorva"]);
    assert!(o.status.success());
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "42");
    assert!(o.stderr.is_empty());
}
#[test]
fn check_does_not_execute_runtime_traps() {
    assert!(cli(&["check", "conformance/overflow.qorva"])
        .status
        .success());
    assert_eq!(
        cli(&["run", "conformance/overflow.qorva"]).status.code(),
        Some(3)
    );
}
#[test]
fn exit_codes_are_distinct() {
    assert_eq!(
        cli(&["check", "conformance/immutable.qorva"]).status.code(),
        Some(1)
    );
    assert_eq!(cli(&["build", "--target", "solana"]).status.code(), Some(2));
    assert_eq!(cli(&["run", "does-not-exist.qorva"]).status.code(), Some(4));
    assert!(cli(&["--help"]).status.success());
    assert!(cli(&["--version"]).status.success());
}
#[test]
fn json_diagnostics_and_values() {
    let o = cli(&["--json", "run", "examples/hello.qorva"]);
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).trim(),
        "{\"schema_version\":1,\"status\":\"returned\",\"value\":42}"
    );
    let o = cli(&["check", "conformance/immutable.qorva", "--json"]);
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(s.contains("\"code\":\"E_IMMUTABLE\""));
    assert!(s.contains("\"column\":"));
    assert!(o.stderr.is_empty());
}
