//! Native ELF executable linking via the configured system linker driver.
//!
//! Invokes the linker driver (defaulting to `clang` per ADR 0003 §5) directly
//! via [`std::process::Command`] without a shell, passing relocatable object
//! files before `-o <output>` and removing any stale output binary on link
//! failure (`GOAL.md` §6).

use std::path::PathBuf;
use std::process::Command;

use crate::CodegenError;

/// Configuration for linking native relocatable object files into an ELF
/// executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkConfig {
    /// Path or program name of the system linker driver (defaults to `"clang"`).
    pub linker: PathBuf,
    /// Native relocatable object files to link.
    pub object_paths: Vec<PathBuf>,
    /// Destination path for the resulting ELF executable.
    pub output_path: PathBuf,
}

impl LinkConfig {
    /// Creates a link configuration using `clang` as the linker driver (ADR 0003).
    pub fn with_clang(object_paths: Vec<PathBuf>, output_path: PathBuf) -> Self {
        Self {
            linker: PathBuf::from("clang"),
            object_paths,
            output_path,
        }
    }
}

/// Links native object files into a Linux x86-64 ELF executable via the
/// configured linker driver.
///
/// The linker driver is invoked directly via [`Command`] (never through a
/// shell) with all `object_paths` followed by `-o <output_path>`. Once
/// `output_path` has been validated as non-empty and not a directory, any
/// subsequent failure (`EmptyObjectList`, `LinkerSpawn`, or `LinkerFailed`)
/// removes any pre-existing file at `output_path` so a failed build never
/// leaves a stale binary behind (`GOAL.md` §6, ADR 0003 §5).
///
/// # Errors
///
/// Returns:
/// - [`CodegenError::InvalidOutputPath`] if `config.output_path` is empty or
///   points to an existing directory.
/// - [`CodegenError::EmptyObjectList`] if `config.object_paths` is empty.
/// - [`CodegenError::LinkerSpawn`] if the linker process cannot be started.
/// - [`CodegenError::LinkerFailed`] if the linker exits with a non-zero status.
pub fn link_executable(config: &LinkConfig) -> Result<(), CodegenError> {
    if config.output_path.as_os_str().is_empty() {
        return Err(CodegenError::InvalidOutputPath {
            path: config.output_path.clone(),
            reason: "output path must not be empty",
        });
    }

    if config.output_path.is_dir() {
        return Err(CodegenError::InvalidOutputPath {
            path: config.output_path.clone(),
            reason: "output path is a directory",
        });
    }

    if config.object_paths.is_empty() {
        let _ = std::fs::remove_file(&config.output_path);
        return Err(CodegenError::EmptyObjectList);
    }

    let output = Command::new(&config.linker)
        .args(&config.object_paths)
        .arg("-o")
        .arg(&config.output_path)
        .output()
        .map_err(|source| {
            let _ = std::fs::remove_file(&config.output_path);
            CodegenError::LinkerSpawn {
                linker: config.linker.clone(),
                source,
            }
        })?;

    if !output.status.success() {
        let _ = std::fs::remove_file(&config.output_path);
        return Err(CodegenError::LinkerFailed {
            linker: config.linker.clone(),
            status_code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_clang_sets_default_driver_and_derives_work() {
        let config = LinkConfig::with_clang(vec![PathBuf::from("a.o")], PathBuf::from("a.out"));
        assert_eq!(config.linker, PathBuf::from("clang"));
        assert_eq!(config.object_paths, vec![PathBuf::from("a.o")]);
        assert_eq!(config.output_path, PathBuf::from("a.out"));

        let cloned = config.clone();
        assert_eq!(config, cloned);
        assert!(format!("{config:?}").contains("clang"));
    }

    #[test]
    fn rejects_empty_object_list() {
        let config = LinkConfig::with_clang(Vec::new(), PathBuf::from("out"));
        let err = link_executable(&config).unwrap_err();
        assert!(matches!(err, CodegenError::EmptyObjectList));
    }

    #[test]
    fn rejects_empty_output_path() {
        let config = LinkConfig::with_clang(vec![PathBuf::from("a.o")], PathBuf::new());
        let err = link_executable(&config).unwrap_err();
        assert!(matches!(
            err,
            CodegenError::InvalidOutputPath {
                reason: "output path must not be empty",
                ..
            }
        ));
    }

    #[test]
    fn rejects_directory_output_path() {
        let config = LinkConfig::with_clang(vec![PathBuf::from("a.o")], std::env::temp_dir());
        let err = link_executable(&config).unwrap_err();
        assert!(matches!(
            err,
            CodegenError::InvalidOutputPath {
                reason: "output path is a directory",
                ..
            }
        ));
    }

    #[test]
    fn reports_linker_spawn_failure() {
        let config = LinkConfig {
            linker: PathBuf::from("njc-nonexistent-linker-for-unit-test"),
            object_paths: vec![PathBuf::from("a.o")],
            output_path: std::env::temp_dir().join("njc-linker-spawn-test-out"),
        };
        let err = link_executable(&config).unwrap_err();
        assert!(matches!(err, CodegenError::LinkerSpawn { .. }));
    }
}
