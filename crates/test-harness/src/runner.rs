//! Direct (non-shell) subprocess execution with isolated process groups and timeouts.

use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::error::HarnessError;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Environment inheritance policy for a spawned subprocess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvMode {
    /// Start with a completely empty environment (`env -i` semantics), plus any
    /// explicit [`ExecConfig::extra_env`] overrides.
    Clean,
    /// Inherit the current process environment, plus any explicit
    /// [`ExecConfig::extra_env`] overrides.
    Inherit,
}

/// Configuration for running an executable directly without a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecConfig {
    /// Path or program name to invoke directly via `exec`.
    pub program: PathBuf,
    /// Positional command-line arguments passed to `program`.
    pub args: Vec<String>,
    /// Optional working directory for the child process.
    pub cwd: Option<PathBuf>,
    /// Whether to start with a clean or inherited environment.
    pub env: EnvMode,
    /// Additional `(key, value)` environment variables to set on the child.
    pub extra_env: Vec<(String, String)>,
    /// Maximum wall-clock duration to wait before killing the child process group.
    pub timeout: Duration,
}

impl ExecConfig {
    /// Creates an [`ExecConfig`] with [`EnvMode::Clean`] and a 5-second timeout.
    #[must_use]
    pub fn clean(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: EnvMode::Clean,
            extra_env: Vec::new(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Creates an [`ExecConfig`] with [`EnvMode::Inherit`] and a 5-second timeout.
    #[must_use]
    pub fn inherit(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: EnvMode::Inherit,
            extra_env: Vec::new(),
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

/// How a completed subprocess terminated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Termination {
    /// The process exited normally with the given status code.
    Exited(i32),
    /// The process was terminated by the given Unix signal number.
    Signaled(i32),
}

/// Captured outcome of executing a subprocess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecOutcome {
    /// Process exit code or terminating signal.
    pub termination: Termination,
    /// Captured standard output (lossily decoded as UTF-8).
    pub stdout: String,
    /// Captured standard error (lossily decoded as UTF-8).
    pub stderr: String,
    /// Elapsed wall-clock execution duration.
    pub duration: Duration,
}

/// Runs `config.program` directly (never via a shell), capturing stdout and stderr
/// concurrently and enforcing `config.timeout`.
///
/// The child is placed in its own Unix process group (`process_group(0)`). Both
/// on timeout and after the direct child exits, the entire process group is
/// terminated with `SIGKILL` so no same-group descendant can outlive the test or
/// hold stdout/stderr pipes open past `config.timeout`.
///
/// # Limitations
///
/// Process-group cleanup cannot terminate a descendant that explicitly leaves
/// the child's process group (for example via `setsid()` or `setpgid()`). If
/// such a detached descendant retains open stdout/stderr pipe descriptors,
/// pipe draining will wait until those descriptors are closed.
///
/// # Errors
///
/// - [`HarnessError::SpawnFailed`] if spawning the process fails.
/// - [`HarnessError::WaitFailed`] if polling child exit status fails.
/// - [`HarnessError::Timeout`] if the child does not exit within `config.timeout`.
pub fn run_executable(config: &ExecConfig) -> Result<ExecOutcome, HarnessError> {
    run_executable_with_waiter(config, &mut |child| child.try_wait())
}

fn run_executable_with_waiter(
    config: &ExecConfig,
    try_wait: &mut dyn FnMut(&mut Child) -> std::io::Result<Option<ExitStatus>>,
) -> Result<ExecOutcome, HarnessError> {
    let mut cmd = Command::new(&config.program);
    cmd.args(&config.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);

    if let Some(cwd) = &config.cwd {
        cmd.current_dir(cwd);
    }

    match config.env {
        EnvMode::Clean => {
            cmd.env_clear();
        }
        EnvMode::Inherit => {}
    }

    for (key, value) in &config.extra_env {
        cmd.env(key, value);
    }

    let start = Instant::now();
    let mut child = cmd.spawn().map_err(|source| HarnessError::SpawnFailed {
        program: config.program.clone(),
        source,
    })?;

    let stdout_pipe = child
        .stdout
        .take()
        .expect("stdout was configured as Stdio::piped");
    let stderr_pipe = child
        .stderr
        .take()
        .expect("stderr was configured as Stdio::piped");

    std::thread::scope(|scope| {
        let stdout_thread = scope.spawn(move || read_pipe_to_string(stdout_pipe));
        let stderr_thread = scope.spawn(move || read_pipe_to_string(stderr_pipe));

        let wait_result = loop {
            match try_wait(&mut child) {
                Ok(Some(status)) => {
                    kill_process_group_by_id(child.id());
                    break Ok(Some(status));
                }
                Ok(None) => {
                    if start.elapsed() >= config.timeout {
                        kill_process_group(&mut child);
                        break Ok(None);
                    }
                    std::thread::sleep(POLL_INTERVAL);
                }
                Err(source) => {
                    kill_process_group(&mut child);
                    break Err(HarnessError::WaitFailed {
                        program: config.program.clone(),
                        source,
                    });
                }
            }
        };

        let duration = start.elapsed();
        let stdout = stdout_thread
            .join()
            .expect("stdout reader thread should not panic");
        let stderr = stderr_thread
            .join()
            .expect("stderr reader thread should not panic");

        match wait_result? {
            Some(status) => Ok(ExecOutcome {
                termination: status_to_termination(status),
                stdout,
                stderr,
                duration,
            }),
            None => Err(HarnessError::Timeout {
                program: config.program.clone(),
                timeout: config.timeout,
                stdout,
                stderr,
            }),
        }
    })
}

fn read_pipe_to_string(mut pipe: impl Read) -> String {
    let mut buf = Vec::new();
    let _ = pipe.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

fn kill_process_group_by_id(pgid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", &format!("-{pgid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn kill_process_group(child: &mut Child) {
    kill_process_group_by_id(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

fn status_to_termination(status: ExitStatus) -> Termination {
    if let Some(code) = status.code() {
        Termination::Exited(code)
    } else {
        Termination::Signaled(
            status
                .signal()
                .expect("Unix process must terminate by exit code or signal"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::TestWorkspace;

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

        let err = run_executable(&cfg).expect_err("sleeping process must time out");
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

        let pid_text = std::fs::read_to_string(&pid_file).expect("descendant pid file written");
        let descendant_pid = pid_text.trim();
        assert!(
            !descendant_pid.is_empty(),
            "descendant pid should have been recorded"
        );

        std::thread::sleep(Duration::from_millis(20));
        let status = Command::new("kill")
            .args(["-0", descendant_pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("invoke kill -0");
        assert!(
            !status.success(),
            "descendant process {descendant_pid} must be terminated on timeout"
        );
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

        let pid_text = std::fs::read_to_string(&pid_file).expect("descendant pid file written");
        let descendant_pid = pid_text.trim();
        assert!(
            !descendant_pid.is_empty(),
            "descendant pid should have been recorded"
        );

        std::thread::sleep(Duration::from_millis(20));
        let status = Command::new("kill")
            .args(["-0", descendant_pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("invoke kill -0");
        assert!(
            !status.success(),
            "same-pgid descendant {descendant_pid} must be terminated after child exits"
        );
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
}
