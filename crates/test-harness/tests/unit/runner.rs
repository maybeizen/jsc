use super::*;
use crate::workspace::TestWorkspace;

fn assert_descendant_terminated(pid_file: &std::path::Path) {
    let pid: u32 = std::fs::read_to_string(pid_file)
        .expect("descendant pid file written")
        .trim()
        .parse()
        .expect("descendant pid");
    let proc_stat = format!("/proc/{pid}/stat");
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match std::fs::read_to_string(&proc_stat) {
            Ok(stat) => {
                let (_, fields) = stat.rsplit_once(") ").expect("process stat fields");
                if matches!(fields.as_bytes().first(), Some(b'Z' | b'X')) {
                    return;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return,
            Err(err) => panic!("could not read {proc_stat}: {err}"),
        }
        assert!(
            Instant::now() < deadline,
            "descendant {pid} is still running"
        );
        std::thread::sleep(POLL_INTERVAL);
    }
}

#[test]
fn exec_config_helpers_set_expected_defaults() {
    let clean = ExecConfig::clean("/bin/true");
    assert_eq!(clean.program, PathBuf::from("/bin/true"));
    assert_eq!(clean.env, EnvMode::Clean);
    assert_eq!(clean.timeout, DEFAULT_TIMEOUT);
    assert!(clean.args.is_empty());
    assert!(clean.cwd.is_none());
    assert!(clean.extra_env.is_empty());

    let inherit = ExecConfig::inherit("/bin/true");
    assert_eq!(inherit.program, PathBuf::from("/bin/true"));
    assert_eq!(inherit.env, EnvMode::Inherit);
    assert_eq!(inherit.timeout, DEFAULT_TIMEOUT);
}

#[test]
fn run_executable_clean_vs_inherit_env_and_extra_env() {
    let mut clean = ExecConfig::clean("/usr/bin/env");
    clean
        .extra_env
        .push(("NJC_CLEAN_ONLY".to_string(), "1".to_string()));
    let clean_outcome = run_executable(&clean).expect("run env in clean mode");
    assert_eq!(clean_outcome.termination, Termination::Exited(0));
    assert_eq!(clean_outcome.stdout.trim(), "NJC_CLEAN_ONLY=1");

    let mut inherit = ExecConfig::inherit("/usr/bin/env");
    inherit
        .extra_env
        .push(("NJC_INHERIT_EXTRA".to_string(), "yes".to_string()));
    let inherit_outcome = run_executable(&inherit).expect("run env in inherit mode");
    assert_eq!(inherit_outcome.termination, Termination::Exited(0));
    assert!(inherit_outcome.stdout.contains("NJC_INHERIT_EXTRA=yes"));
    assert!(inherit_outcome.stdout.contains("PATH="));
}

#[test]
fn run_executable_captures_stdout_stderr_cwd_and_exit_code() {
    let ws = TestWorkspace::new("runner-cwd").expect("create workspace");
    let mut cfg = ExecConfig::inherit("/bin/sh");
    cfg.args = vec![
        "-c".to_string(),
        "pwd; echo out_msg; echo err_msg >&2; exit 42".to_string(),
    ];
    cfg.cwd = Some(ws.path().to_path_buf());

    let outcome = run_executable(&cfg).expect("run sh");
    assert_eq!(outcome.termination, Termination::Exited(42));
    assert!(outcome.stdout.contains("out_msg"));
    assert!(
        outcome.stdout.contains(
            ws.path()
                .file_name()
                .and_then(|n| n.to_str())
                .expect("dir name")
        )
    );
    assert_eq!(outcome.stderr.trim(), "err_msg");
}

#[test]
fn run_executable_drains_large_concurrent_stdout_and_stderr() {
    let mut cfg = ExecConfig::inherit("/bin/sh");
    cfg.args = vec![
        "-c".to_string(),
        "head -c 131072 /dev/zero | tr '\\0' 'A'; head -c 131072 /dev/zero | tr '\\0' 'B' >&2"
            .to_string(),
    ];
    let outcome = run_executable(&cfg).expect("run large output command");
    assert_eq!(outcome.termination, Termination::Exited(0));
    assert_eq!(outcome.stdout.len(), 131_072);
    assert_eq!(outcome.stderr.len(), 131_072);
}

#[test]
fn run_executable_detects_signal_termination() {
    let mut cfg = ExecConfig::inherit("/bin/sh");
    cfg.args = vec!["-c".to_string(), "kill -9 $$".to_string()];

    let outcome = run_executable(&cfg).expect("run self-killing sh");
    assert_eq!(outcome.termination, Termination::Signaled(9));
}

#[test]
fn run_executable_missing_binary_returns_spawn_failed() {
    let cfg = ExecConfig::clean("/nonexistent/njc-missing-binary");
    let err = run_executable(&cfg).expect_err("missing binary must fail");
    assert!(matches!(err, HarnessError::SpawnFailed { .. }));
}

#[test]
fn run_executable_timeout_kills_process_and_descendants() {
    let ws = TestWorkspace::new("runner-timeout").expect("create workspace");
    let pid_file = ws.artifact_path("descendant.pid");
    let pid_file_str = pid_file.to_str().expect("utf8 path").to_string();

    let mut cfg = ExecConfig::inherit("/bin/sh");
    cfg.args = vec![
        "-c".to_string(),
        "echo before_out; echo before_err >&2; sleep 30 & echo $! > \"$1\"; wait".to_string(),
        "_".to_string(),
        pid_file_str,
    ];
    cfg.timeout = Duration::from_millis(450);

    let start = Instant::now();
    let err = run_executable(&cfg).expect_err("sleeping process must time out");
    let elapsed = start.elapsed();
    assert!(matches!(
        err,
        HarnessError::Timeout {
            ref stdout,
            ref stderr,
            timeout,
            ..
        } if timeout == Duration::from_millis(450)
            && stdout.contains("before_out")
            && stderr.contains("before_err")
    ));

    assert!(
        elapsed < Duration::from_secs(3),
        "timeout should not block on descendant pipes (elapsed: {elapsed:?})"
    );
    assert_descendant_terminated(&pid_file);
}

#[test]
fn run_executable_kills_same_pgid_descendant_after_early_child_exit() {
    let ws = TestWorkspace::new("runner-early-exit").expect("create workspace");
    let pid_file = ws.artifact_path("descendant.pid");
    let pid_file_str = pid_file.to_str().expect("utf8 path").to_string();

    let mut cfg = ExecConfig::inherit("/bin/sh");
    cfg.args = vec![
        "-c".to_string(),
        "echo early_out; sleep 30 & echo $! > \"$1\"; exit 0".to_string(),
        "_".to_string(),
        pid_file_str,
    ];
    cfg.timeout = Duration::from_millis(500);

    let start = Instant::now();
    let outcome = run_executable(&cfg).expect("child exiting early must not hang on pipes");
    let elapsed = start.elapsed();

    assert_eq!(outcome.termination, Termination::Exited(0));
    assert!(outcome.stdout.contains("early_out"));
    assert!(
        elapsed < Duration::from_secs(2),
        "early child exit should not block on descendant stdout pipe (elapsed: {elapsed:?})"
    );

    assert_descendant_terminated(&pid_file);
}

#[test]
fn run_executable_with_waiter_propagates_wait_failed() {
    let mut cfg = ExecConfig::inherit("/bin/sleep");
    cfg.args = vec!["10".to_string()];

    let err = run_executable_with_waiter(&cfg, &mut |_| {
        Err(std::io::Error::other("injected try_wait failure"))
    })
    .expect_err("injected wait failure must return WaitFailed");
    assert!(matches!(err, HarnessError::WaitFailed { .. }));
}
