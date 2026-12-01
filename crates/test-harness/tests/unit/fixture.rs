
use super::*;
use crate::workspace::TestWorkspace;

fn make_outcome(termination: Termination, stdout: &str, stderr: &str) -> ExecOutcome {
    ExecOutcome {
        termination,
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
        duration: Duration::from_millis(1),
    }
}

#[test]
fn parse_minimal_defaults() {
    let spec = parse_fixture_str("# comment\n\nname = minimal\n").expect("parse minimal");
    assert_eq!(spec.name, "minimal");
    assert_eq!(
        spec.outcome,
        ExpectedOutcome::Run {
            exit_code: 0,
            stdout: String::new(),
            stderr: String::new(),
        }
    );
    assert!(spec.features.is_empty());
    assert_eq!(spec.timeout, Duration::from_millis(5_000));
    assert_eq!(spec.opt_levels, vec![OptLevel::Debug, OptLevel::Release]);
    assert_eq!(spec.oracle, None);
    assert_eq!(spec.source, "");

    // Exercise derived traits for full coverage.
    let cloned = spec.clone();
    assert_eq!(cloned, spec);
    assert!(!format!("{spec:?}").is_empty());
    let outcome_clone = spec.outcome.clone();
    assert_eq!(outcome_clone, spec.outcome);
    assert!(!format!("{outcome_clone:?}").is_empty());
}

#[test]
fn parse_full_run_fixture_with_escapes_and_source() {
    let raw = r#"
# Day 4 full metadata test
name = full_run
expected_exit = 42
expected_stdout = hello\nworld\t\\ok\x\
expected_stderr = warn\n
expect_compile_error = false
expected_diagnostic =
features = arithmetic, , functions , branching
timeout_ms = 2500
opt_level = both
oracle = node
--- source ---
function main() {
  return 42;
}
"#;
    let spec = parse_fixture_str(raw).expect("parse full fixture");
    assert_eq!(spec.name, "full_run");
    assert_eq!(
        spec.outcome,
        ExpectedOutcome::Run {
            exit_code: 42,
            stdout: "hello\nworld\t\\ok\\x\\".to_string(),
            stderr: "warn\n".to_string(),
        }
    );
    assert_eq!(spec.features, vec!["arithmetic", "functions", "branching"]);
    assert_eq!(spec.timeout, Duration::from_millis(2_500));
    assert_eq!(spec.opt_levels, vec![OptLevel::Debug, OptLevel::Release]);
    assert_eq!(spec.oracle, Some("node".to_string()));
    assert_eq!(spec.source, "function main() {\n  return 42;\n}");
}

#[test]
fn parse_compile_error_and_opt_levels_and_oracle_none() {
    let raw_debug = "\
name = err_case
expect_compile_error = true
expected_diagnostic = E0101
opt_level = debug
oracle = none
";
    let spec_debug = parse_fixture_str(raw_debug).expect("parse compile error");
    assert_eq!(
        spec_debug.outcome,
        ExpectedOutcome::CompileError {
            diagnostic: Some("E0101".to_string()),
        }
    );
    assert_eq!(spec_debug.opt_levels, vec![OptLevel::Debug]);
    assert_eq!(spec_debug.oracle, None);

    let raw_release = "\
name = rel_case
opt_level = release
";
    let spec_release = parse_fixture_str(raw_release).expect("parse release");
    assert_eq!(spec_release.opt_levels, vec![OptLevel::Release]);
}

#[test]
fn parse_errors_all_paths() {
    // Missing `=`
    let err = parse_fixture_str("not_a_key_value\n").expect_err("missing equals");
    assert!(matches!(err, FixtureError::InvalidSyntax { line: 1, .. }));
    assert!(err.source().is_none());
    assert!(err.to_string().contains("syntax error on line 1"));

    // Empty key
    let err = parse_fixture_str(" = value\n").expect_err("empty key");
    assert!(matches!(err, FixtureError::InvalidSyntax { line: 1, .. }));

    // Empty name
    let err = parse_fixture_str("name =   \n").expect_err("empty name");
    assert!(matches!(err, FixtureError::InvalidValue { line: 1, .. }));
    assert!(err.source().is_none());
    assert!(err.to_string().contains("invalid value"));

    // Invalid expected_exit
    let err = parse_fixture_str("name = a\nexpected_exit = nope\n").expect_err("bad exit");
    assert!(matches!(err, FixtureError::InvalidValue { line: 2, .. }));

    // Invalid expect_compile_error
    let err = parse_fixture_str("name = a\nexpect_compile_error = maybe\n").expect_err("bad bool");
    assert!(matches!(err, FixtureError::InvalidValue { line: 2, .. }));

    // Invalid timeout_ms (non-numeric)
    let err = parse_fixture_str("name = a\ntimeout_ms = fast\n").expect_err("bad timeout");
    assert!(matches!(err, FixtureError::InvalidValue { line: 2, .. }));

    // Invalid timeout_ms (zero)
    let err = parse_fixture_str("name = a\ntimeout_ms = 0\n").expect_err("zero timeout");
    assert!(matches!(err, FixtureError::InvalidValue { line: 2, .. }));

    // Invalid opt_level
    let err = parse_fixture_str("name = a\nopt_level = aggressive\n").expect_err("bad opt");
    assert!(matches!(err, FixtureError::InvalidValue { line: 2, .. }));

    // Invalid oracle
    let err = parse_fixture_str("name = a\noracle = v8\n").expect_err("bad oracle");
    assert!(matches!(err, FixtureError::InvalidValue { line: 2, .. }));

    // Unknown key
    let err = parse_fixture_str("name = a\nbogus = 1\n").expect_err("unknown key");
    assert!(matches!(err, FixtureError::UnknownKey { line: 2, .. }));
    assert!(err.source().is_none());
    assert!(err.to_string().contains("unknown fixture key `bogus`"));

    // Missing required name
    let err = parse_fixture_str("expected_exit = 0\n").expect_err("missing name");
    assert!(matches!(
        err,
        FixtureError::MissingRequiredField { field: "name" }
    ));
    assert!(err.source().is_none());
    assert!(err.to_string().contains("missing required field `name`"));
}

#[test]
fn parse_fixture_file_success_and_io_error() {
    let ws = TestWorkspace::new("fixture_file_test").expect("create workspace");
    let path = ws
        .write_file("sample.njc-fixture", b"name = sample\nexpected_exit = 7\n")
        .expect("write fixture");

    let spec = parse_fixture_file(&path).expect("parse fixture file");
    assert_eq!(spec.name, "sample");
    assert_eq!(
        spec.outcome,
        ExpectedOutcome::Run {
            exit_code: 7,
            stdout: String::new(),
            stderr: String::new(),
        }
    );

    let missing = ws.artifact_path("does_not_exist.njc-fixture");
    let err = parse_fixture_file(&missing).expect_err("missing file must fail");
    assert!(matches!(err, FixtureError::Io { .. }));
    assert!(err.source().is_some());
    assert!(err.to_string().contains("failed to read fixture"));
}

#[test]
fn verify_outcome_pass_and_all_mismatch_paths() {
    let run_spec = parse_fixture_str(
        "name = verify_run\nexpected_exit = 42\nexpected_stdout = ok\\n\nexpected_stderr = warn\n",
    )
    .expect("parse run spec");

    // Passing outcome
    let ok = make_outcome(Termination::Exited(42), "ok\n", "warn");
    verify_outcome(&run_spec, &ok).expect("matching outcome must pass");

    // Signal termination
    let signaled = make_outcome(Termination::Signaled(9), "ok\n", "warn");
    let err = verify_outcome(&run_spec, &signaled).expect_err("signal must fail");
    assert!(matches!(err, FixtureError::OutcomeMismatch { .. }));
    assert!(err.source().is_none());
    assert!(err.to_string().contains("signal 9"));

    // Wrong exit code
    let bad_exit = make_outcome(Termination::Exited(1), "ok\n", "warn");
    let err = verify_outcome(&run_spec, &bad_exit).expect_err("wrong exit must fail");
    assert!(matches!(err, FixtureError::OutcomeMismatch { .. }));
    assert!(err.to_string().contains("expected exit code 42, got 1"));

    // Wrong stdout
    let bad_stdout = make_outcome(Termination::Exited(42), "nope\n", "warn");
    let err = verify_outcome(&run_spec, &bad_stdout).expect_err("wrong stdout must fail");
    assert!(matches!(err, FixtureError::OutcomeMismatch { .. }));
    assert!(err.to_string().contains("stdout mismatch"));

    // Wrong stderr
    let bad_stderr = make_outcome(Termination::Exited(42), "ok\n", "other");
    let err = verify_outcome(&run_spec, &bad_stderr).expect_err("wrong stderr must fail");
    assert!(matches!(err, FixtureError::OutcomeMismatch { .. }));
    assert!(err.to_string().contains("stderr mismatch"));

    // Compile-error fixture passed to verify_outcome
    let compile_err_spec = parse_fixture_str("name = compile_err\nexpect_compile_error = true\n")
        .expect("parse compile error spec");
    let err = verify_outcome(&compile_err_spec, &ok)
        .expect_err("compile-error fixture cannot pass runtime verification");
    assert!(matches!(err, FixtureError::OutcomeMismatch { .. }));
    assert!(err.to_string().contains("expects a compile error"));
}
