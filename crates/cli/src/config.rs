//! Project configuration (`njc.toml`) parsing and discovery.

use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use njc_codegen::OptLevel;

/// Default project configuration filename searched in the current working directory.
pub const DEFAULT_CONFIG_FILENAME: &str = "njc.toml";

/// Errors produced while reading, parsing, or validating `njc.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// Failed to read the configuration file from disk.
    Io {
        /// Path of the configuration file that could not be read.
        path: PathBuf,
        /// Operating system error message.
        message: String,
    },
    /// Syntax or schema error while parsing a specific line of `njc.toml`.
    Parse {
        /// Path of the configuration file being parsed.
        path: PathBuf,
        /// 1-based line number where the parse error occurred.
        line: usize,
        /// Human-readable description of the parse error.
        message: String,
    },
    /// Semantic validation error on the parsed configuration.
    Validation {
        /// Path of the configuration file being validated.
        path: PathBuf,
        /// Human-readable description of the validation failure.
        message: String,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(f, "failed to read config `{}`: {message}", path.display())
            }
            Self::Parse {
                path,
                line,
                message,
            } => {
                write!(
                    f,
                    "invalid config `{}` at line {line}: {message}",
                    path.display()
                )
            }
            Self::Validation { path, message } => {
                write!(f, "invalid config `{}`: {message}", path.display())
            }
        }
    }
}

impl Error for ConfigError {}

/// Parsed and validated NativeJS project configuration (`njc.toml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectConfig {
    /// Optional human-readable project name (`[project].name`).
    pub name: Option<String>,
    /// Entry-point JavaScript source path (`[project].entry`).
    pub entry: PathBuf,
    /// Build output directory (`[build].output-dir`, defaults to `out`).
    pub output_dir: PathBuf,
    /// Optional output binary name (`[build].output-name`).
    pub output_name: Option<String>,
    /// Optimization profile (`[build].optimization`, defaults to [`OptLevel::Debug`]).
    pub opt_level: OptLevel,
}

/// A configuration file loaded from disk along with its location for path resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedConfig {
    /// Resolved path to the loaded `njc.toml` file.
    pub config_path: PathBuf,
    /// Directory containing the loaded `njc.toml` file.
    pub config_dir: PathBuf,
    /// Parsed project configuration.
    pub config: ProjectConfig,
}

impl LoadedConfig {
    /// Resolves `config.entry` relative to `self.config_dir`.
    pub fn resolve_entry(&self) -> PathBuf {
        self.config_dir.join(&self.config.entry)
    }

    /// Resolves the output executable path relative to `self.config_dir`.
    ///
    /// Uses `config.output_name` when set; otherwise falls back to the file stem of
    /// `config.entry`, or `"main"` if `config.entry` has no file stem.
    pub fn resolve_output(&self) -> PathBuf {
        let output_name: &OsStr = match self.config.output_name.as_deref() {
            Some(name) => OsStr::new(name),
            None => self
                .config
                .entry
                .file_stem()
                .unwrap_or_else(|| OsStr::new("main")),
        };
        self.config_dir
            .join(&self.config.output_dir)
            .join(output_name)
    }
}

#[derive(Clone, Copy)]
enum Section {
    Project,
    Build,
}

fn parse_error(path: &Path, line: usize, message: impl Into<String>) -> ConfigError {
    ConfigError::Parse {
        path: path.to_path_buf(),
        line,
        message: message.into(),
    }
}

fn validation_error(path: &Path, message: impl Into<String>) -> ConfigError {
    ConfigError::Validation {
        path: path.to_path_buf(),
        message: message.into(),
    }
}

fn set_unique<T>(
    slot: &mut Option<T>,
    value: T,
    path: &Path,
    line: usize,
    section: &str,
    key: &str,
) -> Result<(), ConfigError> {
    if slot.is_some() {
        return Err(parse_error(
            path,
            line,
            format!("duplicate key `{key}` in [{section}]"),
        ));
    }
    *slot = Some(value);
    Ok(())
}

fn parse_quoted_string(path: &Path, line: usize, input: &str) -> Result<String, ConfigError> {
    let Some(rest) = input.strip_prefix('"') else {
        return Err(parse_error(
            path,
            line,
            "expected double-quoted string value",
        ));
    };

    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => {
                let trailing = rest[idx + 1..].trim();
                if trailing.is_empty() || trailing.starts_with('#') {
                    return Ok(out);
                }
                return Err(parse_error(
                    path,
                    line,
                    format!("unexpected trailing characters after string: `{trailing}`"),
                ));
            }
            '\\' => {
                let Some((_, escaped)) = chars.next() else {
                    return Err(parse_error(path, line, "unterminated escape sequence"));
                };
                match escaped {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => {
                        return Err(parse_error(
                            path,
                            line,
                            format!("unsupported escape sequence `\\{other}`"),
                        ));
                    }
                }
            }
            _ => out.push(ch),
        }
    }

    Err(parse_error(path, line, "unterminated string literal"))
}

fn parse_opt_level(path: &Path, line: usize, value: &str) -> Result<OptLevel, ConfigError> {
    match value {
        "0" | "debug" => Ok(OptLevel::Debug),
        "2" | "release" => Ok(OptLevel::Release),
        other => Err(parse_error(
            path,
            line,
            format!(
                "invalid `build.optimization` value `{other}` (expected \"0\", \"debug\", \"2\", or \"release\")"
            ),
        )),
    }
}

/// Parses and validates an `njc.toml` configuration document from `text`.
///
/// The `path` argument is attached to any returned [`ConfigError`] for diagnostics.
pub fn parse_config_str(path: &Path, text: &str) -> Result<ProjectConfig, ConfigError> {
    let mut section: Option<Section> = None;
    let mut seen_project = false;
    let mut seen_build = false;

    let mut name: Option<String> = None;
    let mut entry: Option<String> = None;
    let mut output_dir: Option<String> = None;
    let mut output_name: Option<String> = None;
    let mut opt_level: Option<OptLevel> = None;

    for (index, raw_line) in text.lines().enumerate() {
        let line = index + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix('[') {
            let Some((header, after)) = rest.split_once(']') else {
                return Err(parse_error(path, line, "unclosed section header"));
            };
            let trailing = after.trim();
            if !trailing.is_empty() && !trailing.starts_with('#') {
                return Err(parse_error(
                    path,
                    line,
                    format!("unexpected trailing characters after section header: `{trailing}`"),
                ));
            }
            match header.trim() {
                "project" => {
                    if seen_project {
                        return Err(parse_error(path, line, "duplicate section `[project]`"));
                    }
                    seen_project = true;
                    section = Some(Section::Project);
                }
                "build" => {
                    if seen_build {
                        return Err(parse_error(path, line, "duplicate section `[build]`"));
                    }
                    seen_build = true;
                    section = Some(Section::Build);
                }
                other => {
                    return Err(parse_error(
                        path,
                        line,
                        format!("unknown section `[{other}]`"),
                    ));
                }
            }
            continue;
        }

        let Some(current_section) = section else {
            return Err(parse_error(
                path,
                line,
                "key-value pair found before any section header",
            ));
        };

        let Some((raw_key, raw_value)) = trimmed.split_once('=') else {
            return Err(parse_error(
                path,
                line,
                "expected `key = \"value\"` assignment",
            ));
        };

        let key = raw_key.trim();
        let value = parse_quoted_string(path, line, raw_value.trim_start())?;

        match current_section {
            Section::Project => match key {
                "name" => set_unique(&mut name, value, path, line, "project", "name")?,
                "entry" => set_unique(&mut entry, value, path, line, "project", "entry")?,
                other => {
                    return Err(parse_error(
                        path,
                        line,
                        format!("unknown key `{other}` in [project]"),
                    ));
                }
            },
            Section::Build => match key {
                "output-dir" => {
                    set_unique(&mut output_dir, value, path, line, "build", "output-dir")?;
                }
                "output-name" => {
                    set_unique(&mut output_name, value, path, line, "build", "output-name")?;
                }
                "optimization" => {
                    let parsed = parse_opt_level(path, line, &value)?;
                    set_unique(&mut opt_level, parsed, path, line, "build", "optimization")?;
                }
                other => {
                    return Err(parse_error(
                        path,
                        line,
                        format!("unknown key `{other}` in [build]"),
                    ));
                }
            },
        }
    }

    let Some(entry_str) = entry else {
        return Err(validation_error(
            path,
            "missing required key `project.entry`",
        ));
    };
    if entry_str.trim().is_empty() {
        return Err(validation_error(path, "`project.entry` must not be empty"));
    }

    let resolved_output_dir = match output_dir {
        Some(dir) => {
            if dir.trim().is_empty() {
                return Err(validation_error(
                    path,
                    "`build.output-dir` must not be empty",
                ));
            }
            PathBuf::from(dir)
        }
        None => PathBuf::from("out"),
    };

    if let Some(ref out_name) = output_name {
        if out_name.trim().is_empty() {
            return Err(validation_error(
                path,
                "`build.output-name` must not be empty",
            ));
        }
        if out_name.contains('/') || out_name.contains("..") {
            return Err(validation_error(
                path,
                "`build.output-name` must not contain `/` or `..`",
            ));
        }
    }

    Ok(ProjectConfig {
        name,
        entry: PathBuf::from(entry_str),
        output_dir: resolved_output_dir,
        output_name,
        opt_level: opt_level.unwrap_or(OptLevel::Debug),
    })
}

fn config_dir_for(config_path: &Path, fallback: &Path) -> PathBuf {
    match config_path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => fallback.to_path_buf(),
    }
}

fn load_parsed(config_path: PathBuf, cwd: &Path, text: &str) -> Result<LoadedConfig, ConfigError> {
    let config = parse_config_str(&config_path, text)?;
    let config_dir = config_dir_for(&config_path, cwd);
    Ok(LoadedConfig {
        config_path,
        config_dir,
        config,
    })
}

/// Discovers and loads an `njc.toml` configuration file.
///
/// - When `explicit` is `Some(path)`, resolves `path` relative to `cwd` (if relative) and
///   requires the file to exist and parse cleanly.
/// - When `explicit` is `None`, checks `cwd.join(DEFAULT_CONFIG_FILENAME)`; returns
///   `Ok(None)` if the file does not exist.
pub fn load_config(
    explicit: Option<&Path>,
    cwd: &Path,
) -> Result<Option<LoadedConfig>, ConfigError> {
    if let Some(explicit_path) = explicit {
        let config_path = cwd.join(explicit_path);
        let text = fs::read_to_string(&config_path).map_err(|err| ConfigError::Io {
            path: config_path.clone(),
            message: err.to_string(),
        })?;
        return load_parsed(config_path, cwd, &text).map(Some);
    }

    let config_path = cwd.join(DEFAULT_CONFIG_FILENAME);
    match fs::read_to_string(&config_path) {
        Ok(text) => load_parsed(config_path, cwd, &text).map(Some),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(ConfigError::Io {
            path: config_path,
            message: err.to_string(),
        }),
    }
}

#[cfg(test)]
#[path = "../tests/unit/config.rs"]
mod tests;
