//! Public command-line interface (`njc`) argument parsing and dispatch.
//!
//! Translates CLI arguments and optional `njc.toml` project configuration into
//! [`CompileRequest`]s for [`crate::driver`], keeping terminal I/O and exit
//! codes separate from compiler orchestration.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand, ValueEnum};
use njc_codegen::{OptLevel, RuntimeArchive};

use crate::config::{LoadedConfig, load_config};
use crate::driver::{CompileRequest, EmitKind, check_source, compile};

/// Exit code for successful CLI execution.
pub const EXIT_OK: u8 = 0;
/// Exit code for invalid CLI usage or invalid `njc.toml` configuration.
pub const EXIT_USAGE: u8 = 2;

/// NativeJS (`njc`) — Native JavaScript Compiler.
#[derive(Debug, Parser)]
#[command(name = "njc", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Compile a strict-mode JavaScript file into a native executable or intermediate artifact.
    Build(BuildArgs),
    /// Parse, semantically validate, and verify NativeJS IR without linking.
    Check(CheckArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum EmitArg {
    /// Standalone Linux x86-64 ELF executable (default).
    Exe,
    /// Verified NativeJS intermediate representation.
    Ir,
    /// Verified LLVM IR text.
    #[value(name = "llvm-ir")]
    LlvmIr,
    /// Relocatable ELF64 object file (`.o`).
    Obj,
}

impl From<EmitArg> for EmitKind {
    fn from(value: EmitArg) -> Self {
        match value {
            EmitArg::Exe => Self::Executable,
            EmitArg::Ir => Self::Ir,
            EmitArg::LlvmIr => Self::LlvmIr,
            EmitArg::Obj => Self::Object,
        }
    }
}

#[derive(Debug, Args)]
struct BuildArgs {
    /// Input JavaScript source file (overrides `project.entry` from `njc.toml`).
    input: Option<PathBuf>,
    /// Output path for the generated executable or artifact.
    #[arg(short = 'o', long = "output")]
    output: Option<PathBuf>,
    /// Compile with release LLVM optimizations (`default<O2>`).
    #[arg(long)]
    release: bool,
    /// Artifact kind to emit.
    #[arg(long, value_enum, default_value_t = EmitArg::Exe)]
    emit: EmitArg,
    /// Path to an `njc.toml` project configuration file.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Explicit path to `libnjc_runtime.a` (overrides `NJC_RUNTIME_ARCHIVE` and exe-sibling lookup).
    #[arg(long)]
    runtime_archive: Option<PathBuf>,
    /// Explicit path to the LLVM profiler runtime archive paired with `--runtime-archive`.
    #[arg(long)]
    profiler_archive: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct CheckArgs {
    /// Input JavaScript source file (overrides `project.entry` from `njc.toml`).
    input: Option<PathBuf>,
    /// Path to an `njc.toml` project configuration file.
    #[arg(long)]
    config: Option<PathBuf>,
}

/// Runs the CLI using the current process arguments, working directory, and stdio.
pub fn run_process() -> u8 {
    let cwd = resolve_cwd(std::env::current_dir());
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    run_with_io(std::env::args_os(), &cwd, &mut stdout, &mut stderr)
}

fn resolve_cwd(cwd: io::Result<PathBuf>) -> PathBuf {
    cwd.unwrap_or_else(|_| PathBuf::from("."))
}

/// Parses arguments and executes the requested command against explicit `cwd` and I/O streams.
pub fn run_with_io<I, T, W1, W2>(args: I, cwd: &Path, stdout: &mut W1, stderr: &mut W2) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
    W1: Write,
    W2: Write,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(err) => {
            if err.use_stderr() {
                let _ = write!(stderr, "{err}");
                return EXIT_USAGE;
            }
            let _ = write!(stdout, "{err}");
            return EXIT_OK;
        }
    };

    match cli.command {
        None => EXIT_OK,
        Some(Command::Build(args)) => run_build(args, cwd, stdout, stderr),
        Some(Command::Check(args)) => run_check(args, cwd, stderr),
    }
}

fn run_build<W1: Write, W2: Write>(
    args: BuildArgs,
    cwd: &Path,
    stdout: &mut W1,
    stderr: &mut W2,
) -> u8 {
    let loaded = match load_config(args.config.as_deref(), cwd) {
        Ok(loaded) => loaded,
        Err(err) => {
            let _ = writeln!(stderr, "error: {err}");
            return EXIT_USAGE;
        }
    };

    let runtime_archive = match resolve_runtime_override(
        args.runtime_archive.as_deref(),
        args.profiler_archive.as_deref(),
        cwd,
    ) {
        Ok(archive) => archive,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_USAGE;
        }
    };

    let input_path = match resolve_input_path(args.input.as_deref(), loaded.as_ref(), cwd) {
        Ok(path) => path,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_USAGE;
        }
    };

    let emit: EmitKind = args.emit.into();
    let opt_level = if args.release {
        OptLevel::Release
    } else if let Some(cfg) = &loaded {
        cfg.config.opt_level
    } else {
        OptLevel::Debug
    };

    let output_path = resolve_output_path(
        args.output.as_deref(),
        emit,
        &input_path,
        loaded.as_ref(),
        cwd,
    );

    let mut protected_paths = Vec::new();
    if let Some(cfg) = &loaded {
        protected_paths.push(cfg.config_path.clone());
    }

    let request = CompileRequest {
        input_path,
        output_path,
        protected_paths,
        opt_level,
        emit,
        runtime_archive,
    };

    match compile(&request) {
        Ok(output) => {
            if let Some(text) = output.text_output {
                let _ = write!(stdout, "{text}");
            }
            EXIT_OK
        }
        Err(err) => {
            let _ = writeln!(stderr, "{err}");
            err.exit_code()
        }
    }
}

fn run_check<W2: Write>(args: CheckArgs, cwd: &Path, stderr: &mut W2) -> u8 {
    let loaded = match load_config(args.config.as_deref(), cwd) {
        Ok(loaded) => loaded,
        Err(err) => {
            let _ = writeln!(stderr, "error: {err}");
            return EXIT_USAGE;
        }
    };

    let input_path = match resolve_input_path(args.input.as_deref(), loaded.as_ref(), cwd) {
        Ok(path) => path,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_USAGE;
        }
    };

    match check_source(&input_path) {
        Ok(()) => EXIT_OK,
        Err(err) => {
            let _ = writeln!(stderr, "{err}");
            err.exit_code()
        }
    }
}

fn resolve_runtime_override(
    runtime: Option<&Path>,
    profiler: Option<&Path>,
    cwd: &Path,
) -> Result<Option<RuntimeArchive>, &'static str> {
    match (runtime, profiler) {
        (Some(rt), Some(prof)) => Ok(Some(RuntimeArchive::instrumented(
            resolve_rel(cwd, rt),
            resolve_rel(cwd, prof),
        ))),
        (Some(rt), None) => Ok(Some(RuntimeArchive::new(resolve_rel(cwd, rt)))),
        (None, Some(_)) => Err("`--profiler-archive` requires `--runtime-archive`"),
        (None, None) => Ok(None),
    }
}

fn resolve_input_path(
    cli_input: Option<&Path>,
    loaded: Option<&LoadedConfig>,
    cwd: &Path,
) -> Result<PathBuf, &'static str> {
    if let Some(input) = cli_input {
        return Ok(resolve_rel(cwd, input));
    }
    if let Some(cfg) = loaded {
        return Ok(cfg.resolve_entry());
    }
    Err("missing input file (pass <INPUT> or provide `njc.toml`)")
}

fn resolve_output_path(
    cli_output: Option<&Path>,
    emit: EmitKind,
    input_path: &Path,
    loaded: Option<&LoadedConfig>,
    cwd: &Path,
) -> Option<PathBuf> {
    if let Some(out) = cli_output {
        return Some(resolve_rel(cwd, out));
    }
    match emit {
        EmitKind::Ir | EmitKind::LlvmIr => None,
        EmitKind::Executable => Some(match loaded {
            Some(cfg) => cfg.resolve_output(),
            None => default_output_from_input(cwd, input_path, None),
        }),
        EmitKind::Object => Some(match loaded {
            Some(cfg) => cfg.resolve_output().with_extension("o"),
            None => default_output_from_input(cwd, input_path, Some("o")),
        }),
    }
}

fn default_output_from_input(cwd: &Path, input_path: &Path, ext: Option<&str>) -> PathBuf {
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("a.out");
    let mut path = cwd.join(stem);
    if let Some(extension) = ext {
        path.set_extension(extension);
    }
    path
}

fn resolve_rel(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

#[cfg(test)]
#[path = "../tests/unit/cli.rs"]
mod tests;
