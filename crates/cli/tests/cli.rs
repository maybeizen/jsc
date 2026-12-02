//! Process-level tests for the `njc` binary's scaffold-level behaviour.

use std::process::Command;

fn njc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_njc"))
}

#[test]
fn version_flag_prints_name_and_version() {
    for flag in ["--version", "-V"] {
        let out = njc().arg(flag).output().expect("spawn njc");
        assert!(out.status.success(), "flag {flag} failed");
        assert!(out.stderr.is_empty(), "flag {flag} wrote unexpected stderr");
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            format!("njc {}\n", env!("CARGO_PKG_VERSION"))
        );
    }
}

#[test]
fn help_flag_prints_usage_and_exits_zero() {
    for flag in ["--help", "-h"] {
        let out = njc().arg(flag).output().expect("spawn njc");
        assert!(out.status.success(), "flag {flag} failed");
        assert!(out.stderr.is_empty(), "flag {flag} wrote unexpected stderr");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains("Usage: njc"), "missing usage: {stdout}");
        assert!(stdout.contains("--help"), "missing --help: {stdout}");
        assert!(stdout.contains("--version"), "missing --version: {stdout}");
    }
}

#[test]
fn no_arguments_exits_successfully() {
    let out = njc().output().expect("spawn njc");
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    assert!(out.stderr.is_empty());
}

#[test]
fn unknown_argument_is_rejected() {
    let out = njc()
        .arg("--definitely-not-a-flag")
        .output()
        .expect("spawn njc");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--definitely-not-a-flag"));
}

#[test]
fn unimplemented_subcommands_and_positional_files_are_rejected() {
    for args in [
        vec!["build"],
        vec!["build", "main.js", "-o", "out/main"],
        vec!["run", "main.js"],
        vec!["check", "main.js"],
        vec!["main.js"],
        vec!["--config", "njc.toml"],
    ] {
        let out = njc().args(&args).output().expect("spawn njc");
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for args {args:?}"
        );
        assert!(
            out.stdout.is_empty(),
            "expected empty stdout for rejected args {args:?}"
        );
        assert!(
            !out.stderr.is_empty(),
            "expected diagnostic on stderr for rejected args {args:?}"
        );
    }
}
