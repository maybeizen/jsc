//! Minimal Node.js differential oracle adapter.
//!
//! Node.js is strictly a **testing dependency only** (`GOAL.md` §2, §11) and is
//! never embedded in or linked into `njc`-generated native executables.
//!
//! Scripts are executed inside a fresh `node:vm` `Script` context via
//! `vm.runInNewContext` rather than `node <file.js>` so that CommonJS module
//! wrappers (`module`, `exports`, `require`, top-level `return`) do not leak
//! into ECMAScript `Script`-goal differential comparisons (`ADR 0002`).

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use crate::error::HarnessError;
use crate::runner::{ExecConfig, ExecOutcome, Termination, run_executable};

/// Default wall-clock timeout for a single Node.js oracle invocation.
const DEFAULT_ORACLE_TIMEOUT: Duration = Duration::from_secs(5);

/// Minimal `node:vm` wrapper executed via `node -e <wrapper> -- <script>`.
///
/// The target script is passed as a discrete argv element (`process.argv[1]`)
/// with no shell interpolation. The sandbox exposes only a deterministic
/// primitive `console.log` backed by `String(v)` so `-0` formats as `"0"`
/// matching ECMA-262 `Number::toString`, while omitting Node globals such as
/// `module`, `require`, `exports`, `process`, and `Buffer`.
const VM_SCRIPT_WRAPPER: &str = "\
const vm = require('node:vm');\
const script = process.argv[1];\
const sandbox = {\
  console: {\
    log: (...args) => {\
      process.stdout.write(args.map((v) => String(v)).join(' ') + '\\n');\
    },\
  },\
};\
vm.runInNewContext(script, sandbox, { filename: '<oracle>' });";

/// Parsed semantic version of the Node.js differential oracle binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeVersion {
    /// Major version component (for example, `26` in `v26.13.1`).
    pub major: u32,
    /// Minor version component (for example, `13` in `v26.13.1`).
    pub minor: u32,
    /// Patch version component (for example, `1` in `v26.13.1`).
    pub patch: u32,
}

impl fmt::Display for NodeVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Parses a Node.js version string such as `"v26.13.1\n"` or `"26.13.1"`.
///
/// Leading and trailing whitespace and an optional leading `'v'` prefix are
/// stripped before parsing three unsigned decimal components
/// (`major.minor.patch`).
///
/// # Errors
///
/// Returns [`HarnessError::InvalidOracleVersion`] if `raw` does not consist of
/// exactly three dot-separated `u32` components.
pub fn parse_node_version(raw: &str) -> Result<NodeVersion, HarnessError> {
    let trimmed = raw.trim();
    let without_v = trimmed.strip_prefix('v').unwrap_or(trimmed);
    let parts: Vec<&str> = without_v.split('.').collect();
    if let [major, minor, patch] = parts.as_slice()
        && let (Ok(major), Ok(minor), Ok(patch)) = (
            major.parse::<u32>(),
            minor.parse::<u32>(),
            patch.parse::<u32>(),
        )
    {
        return Ok(NodeVersion {
            major,
            minor,
            patch,
        });
    }
    Err(HarnessError::InvalidOracleVersion {
        raw: raw.to_owned(),
    })
}

/// Captured observable result from running a strict-mode script in the Node.js oracle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleResult {
    /// How the Node.js oracle process terminated.
    pub termination: Termination,
    /// Captured UTF-8 standard output.
    pub stdout: String,
    /// Captured UTF-8 standard error.
    pub stderr: String,
}

/// Configuration for executing strict-mode JavaScript fixtures against a pinned Node.js oracle.
///
/// Node.js is a **testing dependency only** (`GOAL.md` §2, §11) and is never
/// linked into or shipped with `njc`-generated executables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeOracle {
    /// Path or executable name of the `node` binary (for example, `"node"`).
    pub binary: PathBuf,
    /// Optional exact Node.js version required by [`NodeOracle::verify_version`].
    pub expected_version: Option<NodeVersion>,
    /// Maximum wall-clock duration allowed for each oracle invocation.
    pub timeout: Duration,
}

impl NodeOracle {
    /// Creates a [`NodeOracle`] targeting `"node"` on `PATH` with a 5-second timeout.
    pub fn system_default(expected_version: Option<NodeVersion>) -> Self {
        Self {
            binary: PathBuf::from("node"),
            expected_version,
            timeout: DEFAULT_ORACLE_TIMEOUT,
        }
    }

    /// Runs `<binary> --version`, parses the output, and checks `expected_version` if set.
    ///
    /// Uses [`crate::runner::EnvMode::Inherit`] so `PATH`-based `node` discovery
    /// (including `nvm` installations) works consistently across local hosts and CI.
    ///
    /// # Errors
    ///
    /// - [`HarnessError::SpawnFailed`] if the binary cannot be spawned.
    /// - [`HarnessError::Timeout`] if `--version` exceeds `self.timeout`.
    /// - [`HarnessError::ToolFailed`] if `--version` exits non-zero or is signaled.
    /// - [`HarnessError::InvalidOracleVersion`] if stdout is not a valid `major.minor.patch` version.
    /// - [`HarnessError::OracleVersionMismatch`] if `expected_version` is set and does not match.
    pub fn verify_version(&self) -> Result<NodeVersion, HarnessError> {
        let mut config = ExecConfig::inherit(&self.binary);
        config.args = vec!["--version".to_owned()];
        config.timeout = self.timeout;

        let outcome = run_executable(&config)?;
        self.check_version_outcome(&outcome)
    }

    fn check_version_outcome(&self, outcome: &ExecOutcome) -> Result<NodeVersion, HarnessError> {
        if outcome.termination != Termination::Exited(0) {
            let status_code = match outcome.termination {
                Termination::Exited(code) => Some(code),
                Termination::Signaled(_) => None,
            };
            return Err(HarnessError::ToolFailed {
                program: self.binary.display().to_string(),
                status_code,
                stderr: outcome.stderr.clone(),
            });
        }

        let actual = parse_node_version(&outcome.stdout)?;
        if let Some(expected) = self.expected_version
            && actual != expected
        {
            return Err(HarnessError::OracleVersionMismatch {
                expected: expected.to_string(),
                actual: actual.to_string(),
            });
        }
        Ok(actual)
    }

    /// Executes `script` inside a clean `vm.runInNewContext` ECMAScript `Script` sandbox.
    ///
    /// Invokes `<binary> -e <wrapper> -- <script>` directly with `NO_COLOR=1`,
    /// `self.timeout`, and zero shell interpolation.
    ///
    /// # Errors
    ///
    /// - [`HarnessError::SpawnFailed`] if the binary cannot be spawned.
    /// - [`HarnessError::Timeout`] if execution exceeds `self.timeout`.
    pub fn run_strict_script(&self, script: &str) -> Result<OracleResult, HarnessError> {
        let mut config = ExecConfig::inherit(&self.binary);
        config.args = vec![
            "-e".to_owned(),
            VM_SCRIPT_WRAPPER.to_owned(),
            "--".to_owned(),
            script.to_owned(),
        ];
        config
            .extra_env
            .push(("NO_COLOR".to_owned(), "1".to_owned()));
        config.timeout = self.timeout;

        let outcome = run_executable(&config)?;
        Ok(OracleResult {
            termination: outcome.termination,
            stdout: outcome.stdout,
            stderr: outcome.stderr,
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/oracle.rs"]
mod tests;
