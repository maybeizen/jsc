use std::path::PathBuf;
use std::time::Duration;

use crate::error::HarnessError;
use crate::oracle::{NodeOracle, NodeVersion, parse_node_version};
use crate::runner::{ExecOutcome, Termination};

#[test]
fn parse_node_version_accepts_valid_inputs_and_formats_display() {
    let with_v = parse_node_version("v26.13.1\n").expect("v-prefixed version should parse");
    assert_eq!(
        with_v,
        NodeVersion {
            major: 26,
            minor: 13,
            patch: 1,
        }
    );
    assert_eq!(with_v.to_string(), "v26.13.1");

    let without_v = parse_node_version("  26.13.1 \r\n").expect("bare version should parse");
    assert_eq!(without_v, with_v);
}

#[test]
fn parse_node_version_rejects_malformed_inputs() {
    for bad in [
        "",
        "v26.13",
        "v26.13.1.0",
        "v26.x.1",
        "v26.13.-1",
        "vv1.2.3",
    ] {
        let err = parse_node_version(bad).expect_err("malformed version should fail");
        assert!(
            matches!(err, HarnessError::InvalidOracleVersion { ref raw } if raw == bad),
            "unexpected error for {bad:?}: {err:?}"
        );
    }
}

#[test]
fn verify_version_succeeds_against_host_node_and_checks_expected_pin() {
    let oracle = NodeOracle::system_default(None);
    let actual = oracle
        .verify_version()
        .expect("host node --version should succeed");
    assert!(actual.major >= 18, "unexpected host node version: {actual}");

    let pinned_ok = NodeOracle::system_default(Some(actual));
    assert_eq!(
        pinned_ok
            .verify_version()
            .expect("matching pin should pass"),
        actual
    );

    let wrong_version = NodeVersion {
        major: actual.major + 1,
        minor: 0,
        patch: 0,
    };
    let pinned_mismatch = NodeOracle::system_default(Some(wrong_version));
    let err = pinned_mismatch
        .verify_version()
        .expect_err("mismatched pin should fail");
    assert!(
        matches!(
            err,
            HarnessError::OracleVersionMismatch {
                ref expected,
                ref actual,
            } if expected == &wrong_version.to_string() && actual == &pinned_ok.expected_version.unwrap().to_string()
        ),
        "unexpected error: {err:?}"
    );
}

#[test]
fn verify_version_reports_spawn_failure_tool_failure_and_invalid_output() {
    let missing = NodeOracle {
        binary: PathBuf::from("/nonexistent/njc-missing-node-binary"),
        expected_version: None,
        timeout: Duration::from_secs(2),
    };
    let spawn_err = missing
        .verify_version()
        .expect_err("missing binary should fail with SpawnFailed");
    assert!(matches!(spawn_err, HarnessError::SpawnFailed { .. }));

    let oracle = NodeOracle::system_default(None);

    let nonzero_err = oracle
        .check_version_outcome(&ExecOutcome {
            termination: Termination::Exited(7),
            stdout: String::new(),
            stderr: "boom\n".to_owned(),
            duration: Duration::from_millis(1),
        })
        .expect_err("non-zero --version should fail with ToolFailed");
    assert!(matches!(
        nonzero_err,
        HarnessError::ToolFailed {
            status_code: Some(7),
            ref stderr,
            ..
        } if stderr.contains("boom")
    ));

    let sig_err = oracle
        .check_version_outcome(&ExecOutcome {
            termination: Termination::Signaled(9),
            stdout: String::new(),
            stderr: String::new(),
            duration: Duration::from_millis(1),
        })
        .expect_err("signaled --version should fail with ToolFailed");
    assert!(matches!(
        sig_err,
        HarnessError::ToolFailed {
            status_code: None,
            ..
        }
    ));

    let parse_err = oracle
        .check_version_outcome(&ExecOutcome {
            termination: Termination::Exited(0),
            stdout: "not-a-version\n".to_owned(),
            stderr: String::new(),
            duration: Duration::from_millis(1),
        })
        .expect_err("malformed --version output should fail with InvalidOracleVersion");
    assert!(matches!(
        parse_err,
        HarnessError::InvalidOracleVersion { .. }
    ));
}

#[test]
fn run_strict_script_captures_stdout_enforces_script_isolation_and_handles_errors() {
    let oracle = NodeOracle::system_default(None);

    let ok = oracle
        .run_strict_script(
            r#""use strict"; console.log(20 + 22, this === globalThis, typeof module, typeof require, typeof process, -0);"#,
        )
        .expect("valid strict script should execute");
    assert_eq!(ok.termination, Termination::Exited(0));
    assert_eq!(ok.stdout, "42 true undefined undefined undefined 0\n");
    assert_eq!(ok.stderr, "");

    let thrown = oracle
        .run_strict_script(r#""use strict"; throw new TypeError("boom");"#)
        .expect("thrown JS error should return OracleResult");
    assert_eq!(thrown.termination, Termination::Exited(1));
    assert!(
        thrown.stderr.contains("TypeError: boom"),
        "stderr was: {}",
        thrown.stderr
    );

    let top_level_return = oracle
        .run_strict_script(r#""use strict"; return 1;"#)
        .expect("top-level return should return SyntaxError OracleResult");
    assert_eq!(top_level_return.termination, Termination::Exited(1));
    assert!(
        top_level_return.stderr.contains("SyntaxError"),
        "stderr was: {}",
        top_level_return.stderr
    );
}

#[test]
fn run_strict_script_enforces_timeout_and_reports_spawn_failure() {
    let timeout = Duration::from_millis(500);
    let fast_timeout = NodeOracle {
        binary: PathBuf::from("node"),
        expected_version: None,
        timeout,
    };
    let start = std::time::Instant::now();
    let timeout_err = fast_timeout
        .run_strict_script(r#""use strict"; while (true) {}"#)
        .expect_err("infinite loop should time out");
    let elapsed = start.elapsed();
    assert!(
        matches!(timeout_err, HarnessError::Timeout { .. }),
        "unexpected error: {timeout_err:?}"
    );
    assert!(
        elapsed < Duration::from_secs(3),
        "node timeout should fire promptly after {timeout:?} (elapsed: {elapsed:?})"
    );

    let missing = NodeOracle {
        binary: PathBuf::from("/nonexistent/njc-missing-node-binary"),
        expected_version: None,
        timeout: Duration::from_secs(2),
    };
    let spawn_err = missing
        .run_strict_script(r#""use strict"; console.log(1);"#)
        .expect_err("missing binary should fail with SpawnFailed");
    assert!(matches!(spawn_err, HarnessError::SpawnFailed { .. }));
}
