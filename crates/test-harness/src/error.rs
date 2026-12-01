//! Structured error types for the NativeJS (`njc`) test harness.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

/// Errors returned by test harness workspace, process execution, artifact
/// inspection, fixture parsing, and differential oracle operations.
#[derive(Debug)]
pub enum HarnessError {
    /// Filesystem I/O failed while creating or writing inside a test workspace.
    WorkspaceIo {
        /// Path where the filesystem operation failed.
        path: PathBuf,
        /// Underlying filesystem I/O error.
        source: std::io::Error,
    },
    /// A caller-supplied workspace-relative path was empty, absolute, or escaped the workspace.
    InvalidWorkspacePath {
        /// The rejected relative path.
        path: PathBuf,
        /// Short explanation of why the path was rejected.
        reason: &'static str,
    },
    /// LLVM code generation, object emission, or linking failed.
    Codegen(njc_codegen::CodegenError),
    /// Spawning a subprocess failed.
    SpawnFailed {
        /// Program path or name that failed to spawn.
        program: PathBuf,
        /// Underlying process spawn I/O error.
        source: std::io::Error,
    },
    /// Polling or waiting for a subprocess failed.
    WaitFailed {
        /// Program path or name being waited on.
        program: PathBuf,
        /// Underlying wait I/O error.
        source: std::io::Error,
    },
    /// A subprocess exceeded its configured timeout and was terminated.
    Timeout {
        /// Program path or name that timed out.
        program: PathBuf,
        /// Configured timeout duration that was exceeded.
        timeout: Duration,
        /// Standard output captured before termination.
        stdout: String,
        /// Standard error captured before termination.
        stderr: String,
    },
    /// An external inspection or oracle tool exited with a non-zero status or signal.
    ToolFailed {
        /// Tool name or command description.
        program: String,
        /// Exit code if the tool terminated normally, or `None` if signaled.
        status_code: Option<i32>,
        /// Captured standard error output from the tool.
        stderr: String,
    },
    /// A compiled object file or native executable violated an ELF/native invariant.
    ArtifactViolation {
        /// Human-readable description of the violated invariant.
        message: String,
    },
    /// The host Node.js oracle version did not match the pinned expected version.
    OracleVersionMismatch {
        /// Expected Node.js version string.
        expected: String,
        /// Actual Node.js version string detected on the host.
        actual: String,
    },
    /// The version string returned by the Node.js oracle could not be parsed.
    InvalidOracleVersion {
        /// Raw version string returned by the oracle.
        raw: String,
    },
    /// Parsing or validating a test fixture failed.
    Fixture(crate::fixture::FixtureError),
}

impl From<njc_codegen::CodegenError> for HarnessError {
    fn from(err: njc_codegen::CodegenError) -> Self {
        Self::Codegen(err)
    }
}

impl From<crate::fixture::FixtureError> for HarnessError {
    fn from(err: crate::fixture::FixtureError) -> Self {
        Self::Fixture(err)
    }
}

impl fmt::Display for HarnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorkspaceIo { path, source } => {
                write!(
                    f,
                    "test workspace I/O failed at `{}`: {source}",
                    path.display()
                )
            }
            Self::InvalidWorkspacePath { path, reason } => {
                write!(
                    f,
                    "invalid workspace-relative path `{}`: {reason}",
                    path.display()
                )
            }
            Self::Codegen(err) => write!(f, "codegen failed: {err}"),
            Self::SpawnFailed { program, source } => {
                write!(f, "failed to spawn `{}`: {source}", program.display())
            }
            Self::WaitFailed { program, source } => {
                write!(f, "failed to wait for `{}`: {source}", program.display())
            }
            Self::Timeout {
                program,
                timeout,
                stdout,
                stderr,
            } => {
                write!(
                    f,
                    "process `{}` timed out after {:?} (stdout: {:?}, stderr: {:?})",
                    program.display(),
                    timeout,
                    stdout.trim(),
                    stderr.trim()
                )
            }
            Self::ToolFailed {
                program,
                status_code,
                stderr,
            } => {
                write!(
                    f,
                    "tool `{program}` failed (status: {status_code:?}): {}",
                    stderr.trim()
                )
            }
            Self::ArtifactViolation { message } => {
                write!(f, "native artifact violation: {message}")
            }
            Self::OracleVersionMismatch { expected, actual } => {
                write!(
                    f,
                    "Node.js oracle version mismatch: expected `{expected}`, got `{actual}`"
                )
            }
            Self::InvalidOracleVersion { raw } => {
                write!(f, "invalid Node.js oracle version string: `{raw}`")
            }
            Self::Fixture(err) => write!(f, "fixture error: {err}"),
        }
    }
}

impl Error for HarnessError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::WorkspaceIo { source, .. }
            | Self::SpawnFailed { source, .. }
            | Self::WaitFailed { source, .. } => Some(source),
            Self::Codegen(err) => Some(err),
            Self::Fixture(err) => Some(err),
            Self::Timeout { .. }
            | Self::InvalidWorkspacePath { .. }
            | Self::ToolFailed { .. }
            | Self::ArtifactViolation { .. }
            | Self::OracleVersionMismatch { .. }
            | Self::InvalidOracleVersion { .. } => None,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/error.rs"]
mod tests;
