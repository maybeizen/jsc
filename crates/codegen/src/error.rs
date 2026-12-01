//! Structured error types for LLVM code generation, object emission, and linking.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

/// Errors returned by `njc-codegen` target setup, verification, optimization,
/// object emission, and native linking operations.
#[derive(Debug)]
pub enum CodegenError {
    /// The requested target triple is not a supported Linux x86-64 triple.
    UnsupportedTargetTriple {
        /// The unsupported target triple string.
        triple: String,
    },
    /// LLVM could not resolve a registered target for the requested triple.
    TargetLookup {
        /// The target triple passed to LLVM.
        triple: String,
        /// The error message reported by LLVM.
        message: String,
    },
    /// LLVM module verification failed prior to optimization or object emission.
    ModuleVerification {
        /// The verification diagnostic message reported by LLVM.
        message: String,
    },
    /// Running an LLVM New Pass Manager pipeline failed.
    PassExecution {
        /// The pass pipeline specification passed to LLVM.
        pipeline: String,
        /// The error message reported by LLVM.
        message: String,
    },
    /// Emitting ELF relocatable object bytes from LLVM failed.
    ObjectEmission {
        /// The error message reported by LLVM.
        message: String,
    },
    /// A caller-supplied output path is invalid (for example, empty or a directory).
    InvalidOutputPath {
        /// The invalid destination path.
        path: PathBuf,
        /// Short explanation of why the path is invalid.
        reason: &'static str,
    },
    /// Writing emitted object bytes to disk failed.
    OutputWrite {
        /// The destination object file path.
        path: PathBuf,
        /// Underlying filesystem I/O error.
        source: std::io::Error,
    },
    /// Linking was requested with an empty list of input object files.
    EmptyObjectList,
    /// Spawning the configured linker driver process failed.
    LinkerSpawn {
        /// The linker executable path or program name.
        linker: PathBuf,
        /// Underlying process spawn I/O error.
        source: std::io::Error,
    },
    /// The linker driver exited with a non-zero status.
    LinkerFailed {
        /// The linker executable path or program name.
        linker: PathBuf,
        /// Process exit code, if terminated normally.
        status_code: Option<i32>,
        /// Captured standard error output from the linker driver.
        stderr: String,
    },
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedTargetTriple { triple } => {
                write!(
                    f,
                    "unsupported target triple `{triple}` (expected Linux x86-64)"
                )
            }
            Self::TargetLookup { triple, message } => {
                write!(f, "failed to resolve LLVM target for `{triple}`: {message}")
            }
            Self::ModuleVerification { message } => {
                write!(f, "LLVM module verification failed: {message}")
            }
            Self::PassExecution { pipeline, message } => {
                write!(f, "LLVM pass pipeline `{pipeline}` failed: {message}")
            }
            Self::ObjectEmission { message } => {
                write!(f, "LLVM object emission failed: {message}")
            }
            Self::InvalidOutputPath { path, reason } => {
                write!(f, "invalid output path `{}`: {reason}", path.display())
            }
            Self::OutputWrite { path, source } => {
                write!(
                    f,
                    "failed to write object file `{}`: {source}",
                    path.display()
                )
            }
            Self::EmptyObjectList => {
                write!(f, "cannot link executable with no input object files")
            }
            Self::LinkerSpawn { linker, source } => {
                write!(
                    f,
                    "failed to invoke linker `{}`: {source}",
                    linker.display()
                )
            }
            Self::LinkerFailed {
                linker,
                status_code,
                stderr,
            } => {
                write!(
                    f,
                    "linker `{}` failed (status: {status_code:?}): {}",
                    linker.display(),
                    stderr.trim()
                )
            }
        }
    }
}

impl Error for CodegenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::OutputWrite { source, .. } | Self::LinkerSpawn { source, .. } => Some(source),
            Self::UnsupportedTargetTriple { .. }
            | Self::TargetLookup { .. }
            | Self::ModuleVerification { .. }
            | Self::PassExecution { .. }
            | Self::ObjectEmission { .. }
            | Self::InvalidOutputPath { .. }
            | Self::EmptyObjectList
            | Self::LinkerFailed { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::io;
    use std::path::PathBuf;

    use super::CodegenError;

    #[test]
    fn display_and_source_cover_all_variants() {
        let cases: Vec<(CodegenError, &str, bool)> = vec![
            (
                CodegenError::UnsupportedTargetTriple {
                    triple: "wasm32-unknown-unknown".into(),
                },
                "wasm32-unknown-unknown",
                false,
            ),
            (
                CodegenError::TargetLookup {
                    triple: "x86_64bogus-unknown-linux-gnu".into(),
                    message: "no target".into(),
                },
                "no target",
                false,
            ),
            (
                CodegenError::ModuleVerification {
                    message: "missing terminator".into(),
                },
                "missing terminator",
                false,
            ),
            (
                CodegenError::PassExecution {
                    pipeline: "bad-pass".into(),
                    message: "unknown pass".into(),
                },
                "bad-pass",
                false,
            ),
            (
                CodegenError::ObjectEmission {
                    message: "emit failed".into(),
                },
                "emit failed",
                false,
            ),
            (
                CodegenError::InvalidOutputPath {
                    path: PathBuf::from("/tmp/dir"),
                    reason: "output path is a directory",
                },
                "output path is a directory",
                false,
            ),
            (
                CodegenError::OutputWrite {
                    path: PathBuf::from("/tmp/out.o"),
                    source: io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
                },
                "denied",
                true,
            ),
            (
                CodegenError::EmptyObjectList,
                "no input object files",
                false,
            ),
            (
                CodegenError::LinkerSpawn {
                    linker: PathBuf::from("clang"),
                    source: io::Error::new(io::ErrorKind::NotFound, "not found"),
                },
                "not found",
                true,
            ),
            (
                CodegenError::LinkerFailed {
                    linker: PathBuf::from("clang"),
                    status_code: Some(1),
                    stderr: "  undefined reference  \n".into(),
                },
                "undefined reference",
                false,
            ),
        ];

        for (err, expected_substr, expects_source) in cases {
            let rendered = err.to_string();
            assert!(
                rendered.contains(expected_substr),
                "`{rendered}` missing `{expected_substr}`"
            );
            assert_eq!(err.source().is_some(), expects_source);
        }
    }
}
