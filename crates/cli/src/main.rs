//! Command-line binary entrypoint for NativeJS (`njc`), the Native JavaScript Compiler.

#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    std::process::ExitCode::from(njc_cli::run_process())
}
