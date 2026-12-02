//! Compiler driver, project configuration, and CLI orchestration for NativeJS (`njc`).

#![forbid(unsafe_code)]

pub mod cli;
pub mod config;
pub mod driver;

pub use cli::{EXIT_OK, EXIT_USAGE, run_process, run_with_io};
pub use config::{ConfigError, DEFAULT_CONFIG_FILENAME, LoadedConfig, ProjectConfig, load_config};
pub use driver::{
    CompileOutput, CompileRequest, CompileStage, DriverError, EmitKind, check_source,
    check_source_with_observer, compile, compile_with_observer, discover_runtime_archive,
    discover_runtime_archive_from_env,
};
