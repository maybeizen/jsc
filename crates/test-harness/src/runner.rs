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
        .args(["-KILL", "--", &format!("-{pgid}")])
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
#[path = "../tests/unit/runner.rs"]
mod tests;
