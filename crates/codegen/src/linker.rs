//! Native ELF executable linking via the configured system linker driver.
//!
//! Invokes the linker driver (defaulting to `clang` per ADR 0003 §5) directly
//! via [`std::process::Command`] without a shell, passing relocatable object
//! files before `-o <output>` and removing any stale output binary on link
//! failure (`GOAL.md` §6).

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::CodegenError;

/// Approved glibc interpreter for generated Linux x86-64 PIEs (ADR 0003).
pub const LINUX_X86_64_INTERPRETER: &str = "/lib64/ld-linux-x86-64.so.2";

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

/// An explicitly selected Linux x86-64 Rust runtime archive.
///
/// The caller selects the archive for its Cargo target, profile, and coverage
/// mode. The linker requires the current ABI marker from the link inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeArchive {
    path: PathBuf,
    profiler: Option<PathBuf>,
}

impl RuntimeArchive {
    /// Selects a normal static runtime archive.
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            profiler: None,
        }
    }

    /// Selects an instrumented archive and the profiler runtime from the
    /// same Rust toolchain and target that built it.
    pub fn instrumented(path: PathBuf, profiler: PathBuf) -> Self {
        Self {
            path,
            profiler: Some(profiler),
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
    link(config, None)
}

/// Links generated objects with the selected runtime as a Linux x86-64 GNU PIE.
///
/// # Errors
/// Returns the same errors as [`link_executable`]. Missing input or a bad
/// archive header returns `InvalidRuntimeArchive`. Incompatible objects or a
/// missing ABI marker produce linker diagnostics in `LinkerFailed`.
pub fn link_runtime_executable(
    config: &LinkConfig,
    runtime: &RuntimeArchive,
) -> Result<(), CodegenError> {
    link(config, Some(runtime))
}

fn linker_command(config: &LinkConfig, runtime: Option<&RuntimeArchive>) -> Command {
    let mut command = Command::new(&config.linker);
    command.args(["--target=x86_64-unknown-linux-gnu", "-fuse-ld=bfd", "-pie"]);
    command.arg(format!("-Wl,--dynamic-linker={LINUX_X86_64_INTERPRETER}"));
    if let Some(runtime) = runtime {
        command.arg(format!(
            "-Wl,--require-defined={}",
            njc_runtime_abi::RUNTIME_ABI_MARKER_SYMBOL
        ));
        if runtime.profiler.is_some() {
            command.arg("-Wl,--require-defined=__llvm_profile_runtime");
        }
    }
    command.args(&config.object_paths);
    if let Some(runtime) = runtime {
        command.arg(Path::new(".").join(&runtime.path));
        command.args(
            runtime
                .profiler
                .iter()
                .map(|path| Path::new(".").join(path)),
        );
        command.args([
            "-lgcc_s",
            "-lutil",
            "-lrt",
            "-lpthread",
            "-lm",
            "-ldl",
            "-lc",
        ]);
    }
    command.arg("-o").arg(&config.output_path);
    command
}

fn validate_archive(path: &Path) -> Result<(), CodegenError> {
    let mut magic = [0; 8];
    File::open(path)
        .and_then(|mut archive| archive.read_exact(&mut magic))
        .and_then(|()| {
            if &magic == b"!<arch>\n" {
                Ok(())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "expected regular ar archive",
                ))
            }
        })
        .map_err(|source| CodegenError::InvalidRuntimeArchive {
            path: path.to_owned(),
            source,
        })
}

fn link(config: &LinkConfig, runtime: Option<&RuntimeArchive>) -> Result<(), CodegenError> {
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

    for path in runtime
        .into_iter()
        .flat_map(|runtime| std::iter::once(&runtime.path).chain(runtime.profiler.iter()))
    {
        validate_archive(path).inspect_err(|_| {
            let _ = std::fs::remove_file(&config.output_path);
        })?;
    }

    let output = linker_command(config, runtime).output().map_err(|source| {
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
#[path = "../tests/unit/linker.rs"]
mod tests;
