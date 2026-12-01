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
mod tests {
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
}
