//! Fixture metadata parser and runtime outcome verifier.
//!
//! Fixtures use a minimal, line-oriented `key = value` header format followed
//! by an optional `--- source ---` separator and raw source body:
//!
//! ```text
//! # Comment lines and blank lines are ignored in the metadata header.
//! name = day3_exit_42
//! expected_exit = 42
//! expected_stdout =
//! expected_stderr =
//! opt_level = both
//! oracle = none
//! --- source ---
//! // Optional future JS or IR source body
//! ```

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use njc_codegen::OptLevel;

use crate::runner::{ExecOutcome, Termination};

/// Default per-fixture execution timeout in milliseconds.
const DEFAULT_TIMEOUT_MS: u64 = 5_000;

/// Separator line dividing metadata header from optional fixture source body.
const SOURCE_SEPARATOR: &str = "--- source ---";

/// Errors produced while loading, parsing, or verifying a test fixture.
#[derive(Debug)]
pub enum FixtureError {
    /// Failed to read a fixture file from disk.
    Io {
        /// Path to the fixture file that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// A metadata line did not conform to the `key = value` syntax.
    InvalidSyntax {
        /// 1-based line number in the fixture input.
        line: usize,
        /// Human-readable description of the syntax error.
        message: String,
    },
    /// An unrecognized metadata key was encountered.
    UnknownKey {
        /// 1-based line number in the fixture input.
        line: usize,
        /// The unrecognized key name.
        key: String,
    },
    /// A recognized metadata key had an invalid value.
    InvalidValue {
        /// 1-based line number in the fixture input.
        line: usize,
        /// The metadata key name.
        key: String,
        /// The raw value supplied in the fixture.
        value: String,
        /// Explanation of why the value was rejected.
        reason: String,
    },
    /// A required metadata field was omitted from the fixture header.
    MissingRequiredField {
        /// Name of the missing required field.
        field: &'static str,
    },
    /// An observed execution outcome did not match the fixture specification.
    OutcomeMismatch {
        /// Name of the fixture being verified.
        fixture: String,
        /// Detailed explanation of the mismatch.
        reason: String,
    },
}

impl fmt::Display for FixtureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "failed to read fixture `{}`: {source}", path.display())
            }
            Self::InvalidSyntax { line, message } => {
                write!(f, "fixture syntax error on line {line}: {message}")
            }
            Self::UnknownKey { line, key } => {
                write!(f, "unknown fixture key `{key}` on line {line}")
            }
            Self::InvalidValue {
                line,
                key,
                value,
                reason,
            } => write!(
                f,
                "invalid value `{value}` for fixture key `{key}` on line {line}: {reason}"
            ),
            Self::MissingRequiredField { field } => {
                write!(f, "fixture is missing required field `{field}`")
            }
            Self::OutcomeMismatch { fixture, reason } => {
                write!(f, "fixture `{fixture}` outcome mismatch: {reason}")
            }
        }
    }
}

impl Error for FixtureError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::InvalidSyntax { .. }
            | Self::UnknownKey { .. }
            | Self::InvalidValue { .. }
            | Self::MissingRequiredField { .. }
            | Self::OutcomeMismatch { .. } => None,
        }
    }
}

/// Expected outcome of compiling and/or executing a test fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpectedOutcome {
    /// Compilation is expected to fail, optionally matching a diagnostic ID.
    CompileError {
        /// Expected diagnostic identifier or substring, if specified.
        diagnostic: Option<String>,
    },
    /// Compilation succeeds and executing the native binary produces these results.
    Run {
        /// Expected process exit status code.
        exit_code: i32,
        /// Expected UTF-8 standard output.
        stdout: String,
        /// Expected UTF-8 standard error.
        stderr: String,
    },
}

/// Parsed specification of a test fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureSpec {
    /// Unique human-readable fixture identifier.
    pub name: String,
    /// Expected compile-time or run-time outcome.
    pub outcome: ExpectedOutcome,
    /// Required language or runtime feature tags.
    pub features: Vec<String>,
    /// Maximum allowed execution time for the compiled binary.
    pub timeout: Duration,
    /// Optimization levels under which this fixture must be verified.
    pub opt_levels: Vec<OptLevel>,
    /// Optional differential oracle name (e.g. `"node"`), or `None`.
    pub oracle: Option<String>,
    /// Optional fixture source body appearing after `--- source ---`.
    pub source: String,
}

/// Unescapes `\n`, `\t`, and `\\` sequences in a metadata string value.
fn unescape_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Parses a boolean metadata value (`true` or `false`).
fn parse_bool(line: usize, key: &str, value: &str) -> Result<bool, FixtureError> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(FixtureError::InvalidValue {
            line,
            key: key.to_string(),
            value: value.to_string(),
            reason: "expected `true` or `false`".to_string(),
        }),
    }
}

/// Parses an `opt_level` metadata value (`debug`, `release`, or `both`).
fn parse_opt_levels(line: usize, value: &str) -> Result<Vec<OptLevel>, FixtureError> {
    match value {
        "debug" => Ok(vec![OptLevel::Debug]),
        "release" => Ok(vec![OptLevel::Release]),
        "both" => Ok(vec![OptLevel::Debug, OptLevel::Release]),
        _ => Err(FixtureError::InvalidValue {
            line,
            key: "opt_level".to_string(),
            value: value.to_string(),
            reason: "expected `debug`, `release`, or `both`".to_string(),
        }),
    }
}

/// Parses an `oracle` metadata value (`none` or `node`).
fn parse_oracle(line: usize, value: &str) -> Result<Option<String>, FixtureError> {
    match value {
        "none" => Ok(None),
        "node" => Ok(Some("node".to_string())),
        _ => Err(FixtureError::InvalidValue {
            line,
            key: "oracle".to_string(),
            value: value.to_string(),
            reason: "expected `none` or `node`".to_string(),
        }),
    }
}

/// Parses a fixture specification from a UTF-8 string.
///
/// # Errors
///
/// Returns [`FixtureError`] if the header contains malformed lines, unknown
/// keys, invalid field values, or omits the required `name` field.
pub fn parse_fixture_str(input: &str) -> Result<FixtureSpec, FixtureError> {
    let mut name: Option<String> = None;
    let mut expected_exit: i32 = 0;
    let mut expected_stdout = String::new();
    let mut expected_stderr = String::new();
    let mut expect_compile_error = false;
    let mut expected_diagnostic: Option<String> = None;
    let mut features: Vec<String> = Vec::new();
    let mut timeout_ms: u64 = DEFAULT_TIMEOUT_MS;
    let mut opt_levels = vec![OptLevel::Debug, OptLevel::Release];
    let mut oracle: Option<String> = None;

    let mut lines = input.lines().enumerate();
    let mut source_lines: Vec<&str> = Vec::new();
    let mut in_source = false;

    for (idx, raw_line) in &mut lines {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed == SOURCE_SEPARATOR {
            in_source = true;
            break;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let Some((raw_key, raw_val)) = raw_line.split_once('=') else {
            return Err(FixtureError::InvalidSyntax {
                line: line_no,
                message: "expected `key = value`".to_string(),
            });
        };

        let key = raw_key.trim();
        let value = raw_val.trim();

        if key.is_empty() {
            return Err(FixtureError::InvalidSyntax {
                line: line_no,
                message: "key name cannot be empty".to_string(),
            });
        }

        match key {
            "name" => {
                if value.is_empty() {
                    return Err(FixtureError::InvalidValue {
                        line: line_no,
                        key: key.to_string(),
                        value: value.to_string(),
                        reason: "fixture name cannot be empty".to_string(),
                    });
                }
                name = Some(value.to_string());
            }
            "expected_exit" => {
                expected_exit = value
                    .parse::<i32>()
                    .map_err(|_| FixtureError::InvalidValue {
                        line: line_no,
                        key: key.to_string(),
                        value: value.to_string(),
                        reason: "expected a signed 32-bit integer".to_string(),
                    })?;
            }
            "expected_stdout" => {
                expected_stdout = unescape_string(value);
            }
            "expected_stderr" => {
                expected_stderr = unescape_string(value);
            }
            "expect_compile_error" => {
                expect_compile_error = parse_bool(line_no, key, value)?;
            }
            "expected_diagnostic" => {
                expected_diagnostic = if value.is_empty() {
                    None
                } else {
                    Some(value.to_string())
                };
            }
            "features" => {
                features = value
                    .split(',')
                    .map(str::trim)
                    .filter(|tag| !tag.is_empty())
                    .map(ToString::to_string)
                    .collect();
            }
            "timeout_ms" => {
                let parsed = value
                    .parse::<u64>()
                    .map_err(|_| FixtureError::InvalidValue {
                        line: line_no,
                        key: key.to_string(),
                        value: value.to_string(),
                        reason: "expected a positive integer".to_string(),
                    })?;
                if parsed == 0 {
                    return Err(FixtureError::InvalidValue {
                        line: line_no,
                        key: key.to_string(),
                        value: value.to_string(),
                        reason: "timeout_ms must be greater than zero".to_string(),
                    });
                }
                timeout_ms = parsed;
            }
            "opt_level" => {
                opt_levels = parse_opt_levels(line_no, value)?;
            }
            "oracle" => {
                oracle = parse_oracle(line_no, value)?;
            }
            _ => {
                return Err(FixtureError::UnknownKey {
                    line: line_no,
                    key: key.to_string(),
                });
            }
        }
    }

    if in_source {
        for (_, line) in lines {
            source_lines.push(line);
        }
    }

    let name = name.ok_or(FixtureError::MissingRequiredField { field: "name" })?;

    let outcome = if expect_compile_error {
        ExpectedOutcome::CompileError {
            diagnostic: expected_diagnostic,
        }
    } else {
        ExpectedOutcome::Run {
            exit_code: expected_exit,
            stdout: expected_stdout,
            stderr: expected_stderr,
        }
    };

    Ok(FixtureSpec {
        name,
        outcome,
        features,
        timeout: Duration::from_millis(timeout_ms),
        opt_levels,
        oracle,
        source: source_lines.join("\n"),
    })
}

/// Reads and parses a fixture file from disk.
///
/// # Errors
///
/// Returns [`FixtureError::Io`] if the file cannot be read, or any parsing
/// error produced by [`parse_fixture_str`].
pub fn parse_fixture_file(path: &Path) -> Result<FixtureSpec, FixtureError> {
    let contents = fs::read_to_string(path).map_err(|source| FixtureError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse_fixture_str(&contents)
}

/// Verifies an observed [`ExecOutcome`] against a [`FixtureSpec`].
///
/// # Errors
///
/// Returns [`FixtureError::OutcomeMismatch`] if:
/// - the fixture expects a compile error rather than runtime execution,
/// - the executable terminated via a signal instead of exiting normally,
/// - the exit status code differs from `expected_exit`, or
/// - `stdout` or `stderr` differs from the expected output.
pub fn verify_outcome(spec: &FixtureSpec, outcome: &ExecOutcome) -> Result<(), FixtureError> {
    let ExpectedOutcome::Run {
        exit_code: expected_code,
        stdout: expected_stdout,
        stderr: expected_stderr,
    } = &spec.outcome
    else {
        return Err(FixtureError::OutcomeMismatch {
            fixture: spec.name.clone(),
            reason: "fixture expects a compile error, not a runtime execution outcome".to_string(),
        });
    };

    match outcome.termination {
        Termination::Signaled(sig) => {
            return Err(FixtureError::OutcomeMismatch {
                fixture: spec.name.clone(),
                reason: format!(
                    "expected exit code {expected_code}, but process died on signal {sig}"
                ),
            });
        }
        Termination::Exited(actual_code) if actual_code != *expected_code => {
            return Err(FixtureError::OutcomeMismatch {
                fixture: spec.name.clone(),
                reason: format!("expected exit code {expected_code}, got {actual_code}"),
            });
        }
        Termination::Exited(_) => {}
    }

    if outcome.stdout != *expected_stdout {
        return Err(FixtureError::OutcomeMismatch {
            fixture: spec.name.clone(),
            reason: format!(
                "stdout mismatch: expected {:?}, got {:?}",
                expected_stdout, outcome.stdout
            ),
        });
    }

    if outcome.stderr != *expected_stderr {
        return Err(FixtureError::OutcomeMismatch {
            fixture: spec.name.clone(),
            reason: format!(
                "stderr mismatch: expected {:?}, got {:?}",
                expected_stderr, outcome.stderr
            ),
        });
    }

    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/fixture.rs"]
mod tests;
