//! Process-level tests for the `jsc` binary's scaffold-level behaviour.

use std::process::Command;

fn jsc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_jsc"))
}

#[test]
fn version_flag_prints_name_and_version() {
    let out = jsc().arg("--version").output().expect("spawn jsc");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("jsc {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn no_arguments_exits_successfully() {
    let out = jsc().output().expect("spawn jsc");
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
}

#[test]
fn unknown_argument_is_rejected() {
    let out = jsc()
        .arg("--definitely-not-a-flag")
        .output()
        .expect("spawn jsc");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--definitely-not-a-flag"));
}
