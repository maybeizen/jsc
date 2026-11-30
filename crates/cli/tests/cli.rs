//! Process-level tests for the `njc` binary's scaffold-level behaviour.

use std::process::Command;

fn njc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_njc"))
}

#[test]
fn version_flag_prints_name_and_version() {
    let out = njc().arg("--version").output().expect("spawn njc");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("njc {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn no_arguments_exits_successfully() {
    let out = njc().output().expect("spawn njc");
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
}

#[test]
fn unknown_argument_is_rejected() {
    let out = njc()
        .arg("--definitely-not-a-flag")
        .output()
        .expect("spawn njc");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--definitely-not-a-flag"));
}
