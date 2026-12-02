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
            CodegenError::IrVerification {
                details: "function is missing entry block bb0".into(),
            },
            "missing entry block bb0",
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
            CodegenError::InvalidRuntimeArchive {
                path: PathBuf::from("/tmp/libnjc_runtime.a"),
                source: io::Error::new(io::ErrorKind::InvalidData, "bad archive"),
            },
            "bad archive",
            true,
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
