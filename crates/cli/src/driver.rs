//! Production compiler orchestration pipeline for NativeJS (`njc`).
//!
//! Coordinates source loading, frontend parsing and strict-subset validation,
//! semantic analysis, IR lowering and verification, LLVM IR generation and
//! optimization, ELF object emission, runtime archive discovery, native linking,
//! and failure-safe artifact publication without depending on CLI argument
//! parsing.

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use inkwell::context::Context;
use njc_codegen::{
    CodegenError, LinkConfig, OptLevel, RuntimeArchive, TargetConfig, compile_module_to_object,
    create_target_machine, link_runtime_executable, lower_ir_to_module, optimize_module,
};
use njc_diagnostics::{
    Diagnostic, DiagnosticCategory, SourceInputError, SourceMap, render_diagnostics,
};
use njc_frontend::parse_and_validate;
use njc_ir::{IrProgram, format_program};
use njc_lowering::lower_program;
use njc_semantics::analyze;
use oxc_allocator::Allocator;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Artifact kind produced by [`compile`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EmitKind {
    /// Standalone native Linux x86-64 ELF64 PIE executable.
    Executable,
    /// Human-readable NativeJS language IR text.
    Ir,
    /// Human-readable LLVM IR text.
    LlvmIr,
    /// Relocatable Linux x86-64 ELF64 object file (`.o`).
    Object,
}

/// Ordered compilation stages reported to progress observers during a build or check.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CompileStage {
    /// Reading and parsing strict-mode JavaScript with Oxc.
    Parsing,
    /// Validating week-2 semantics and host bindings.
    Analyzing,
    /// Lowering the semantic model into verified NativeJS IR.
    LoweringIr,
    /// Lowering verified NativeJS IR into a verified LLVM module.
    LoweringLlvm,
    /// Running LLVM target emission to a native ELF64 object file.
    EmittingObject,
    /// Linking the native object file with the static NativeJS runtime archive.
    Linking,
}

/// Complete compilation request passed to [`compile`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileRequest {
    /// Path to the input JavaScript source file.
    pub input_path: PathBuf,
    /// Destination path for the emitted artifact.
    ///
    /// Required for [`EmitKind::Executable`] and [`EmitKind::Object`]; optional
    /// for [`EmitKind::Ir`] and [`EmitKind::LlvmIr`] (when `None`, text is
    /// returned in [`CompileOutput::text_output`]).
    pub output_path: Option<PathBuf>,
    /// Additional filesystem paths (such as a loaded `njc.toml`) that must
    /// never be overwritten or deleted by compilation output.
    pub protected_paths: Vec<PathBuf>,
    /// Optimization profile applied during LLVM code generation.
    pub opt_level: OptLevel,
    /// Kind of artifact to emit.
    pub emit: EmitKind,
    /// Optional explicit runtime static archive override for executable links.
    pub runtime_archive: Option<RuntimeArchive>,
}

/// Successful result of [`compile`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileOutput {
    /// Filesystem path written by the compiler, if an output file was produced.
    pub output_path: Option<PathBuf>,
    /// In-memory text output for [`EmitKind::Ir`] or [`EmitKind::LlvmIr`] when
    /// no [`CompileRequest::output_path`] was specified.
    pub text_output: Option<String>,
}

/// Structured error returned by the compiler driver.
#[derive(Debug)]
pub enum DriverError {
    /// Reading or UTF-8 decoding the input source file failed.
    SourceInput(SourceInputError),
    /// Frontend, semantic, or IR-lowering diagnostics were reported.
    Diagnostics {
        /// Structured compiler diagnostics.
        diagnostics: Vec<Diagnostic>,
        /// Deterministic, color-free rendered diagnostic output.
        rendered: String,
    },
    /// Output path was missing, empty, a directory, or collided with a protected path.
    InvalidOutputPath {
        /// The rejected output path (empty if none was supplied).
        path: PathBuf,
        /// Short explanation of why the output path was rejected.
        reason: &'static str,
    },
    /// No `libnjc_runtime.a` static archive could be located for linking.
    RuntimeArchiveNotFound {
        /// Filesystem locations checked during discovery.
        searched: Vec<PathBuf>,
    },
    /// LLVM target setup, lowering, optimization, object emission, or linking failed.
    Codegen(CodegenError),
    /// Filesystem I/O failed while staging or publishing build artifacts.
    Io {
        /// Path associated with the failed I/O operation.
        path: PathBuf,
        /// Human-readable I/O error message.
        message: String,
    },
}

impl DriverError {
    /// Maps this driver error to the CLI process exit code.
    ///
    /// Returns `3` for internal compiler errors ([`DiagnosticCategory::InternalError`],
    /// [`CodegenError::IrVerification`], or [`CodegenError::ModuleVerification`]),
    /// and `1` for all other compilation, discovery, or I/O failures.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Diagnostics { diagnostics, .. }
                if diagnostics
                    .iter()
                    .any(|diag| diag.category == DiagnosticCategory::InternalError) =>
            {
                3
            }
            Self::Codegen(
                CodegenError::IrVerification { .. } | CodegenError::ModuleVerification { .. },
            ) => 3,
            _ => 1,
        }
    }
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceInput(err) => write!(f, "{err}"),
            Self::Diagnostics { rendered, .. } => f.write_str(rendered),
            Self::InvalidOutputPath { path, reason } => {
                write!(f, "invalid output path `{}`: {reason}", path.display())
            }
            Self::RuntimeArchiveNotFound { searched } => {
                if searched.is_empty() {
                    write!(
                        f,
                        "runtime archive `libnjc_runtime.a` not found (set `NJC_RUNTIME_ARCHIVE` or pass `--runtime-archive`)"
                    )
                } else {
                    let paths = searched
                        .iter()
                        .map(|path| format!("`{}`", path.display()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    write!(
                        f,
                        "runtime archive `libnjc_runtime.a` not found (searched: {paths}; set `NJC_RUNTIME_ARCHIVE` or pass `--runtime-archive`)"
                    )
                }
            }
            Self::Codegen(err) => write!(f, "{err}"),
            Self::Io { path, message } => {
                write!(f, "I/O error for `{}`: {message}", path.display())
            }
        }
    }
}

impl Error for DriverError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SourceInput(err) => Some(err),
            Self::Codegen(err) => Some(err),
            Self::Diagnostics { .. }
            | Self::InvalidOutputPath { .. }
            | Self::RuntimeArchiveNotFound { .. }
            | Self::Io { .. } => None,
        }
    }
}

/// Resolves the `libnjc_runtime.a` archive using explicit inputs without
/// reading process environment variables.
///
/// Resolution priority:
/// 1. `explicit`, if provided.
/// 2. `env_archive` (paired with `env_profiler` when present and non-empty).
/// 3. `libnjc_runtime.a` adjacent to `exe_path`, when it exists as a file.
///
/// # Errors
///
/// Returns [`DriverError::RuntimeArchiveNotFound`] if no runtime archive can be
/// resolved.
pub fn discover_runtime_archive(
    explicit: Option<&RuntimeArchive>,
    env_archive: Option<PathBuf>,
    env_profiler: Option<PathBuf>,
    exe_path: Option<&Path>,
) -> Result<RuntimeArchive, DriverError> {
    if let Some(archive) = explicit {
        return Ok(archive.clone());
    }

    if let Some(path) = env_archive
        && !path.as_os_str().is_empty()
    {
        let archive = match env_profiler {
            Some(profiler) if !profiler.as_os_str().is_empty() => {
                RuntimeArchive::instrumented(path, profiler)
            }
            _ => RuntimeArchive::new(path),
        };
        return Ok(archive);
    }

    let mut searched = Vec::new();
    if let Some(parent) = exe_path.and_then(Path::parent) {
        let candidate = parent.join("libnjc_runtime.a");
        if candidate.is_file() {
            return Ok(RuntimeArchive::new(candidate));
        }
        searched.push(candidate);
    }

    Err(DriverError::RuntimeArchiveNotFound { searched })
}

/// Resolves the `libnjc_runtime.a` archive from an optional explicit override,
/// `NJC_RUNTIME_ARCHIVE` / `NJC_PROFILER_ARCHIVE` environment variables, or the
/// directory containing the running executable.
///
/// # Errors
///
/// Returns [`DriverError::RuntimeArchiveNotFound`] if no runtime archive can be
/// located.
pub fn discover_runtime_archive_from_env(
    explicit: Option<&RuntimeArchive>,
) -> Result<RuntimeArchive, DriverError> {
    let env_archive = std::env::var_os("NJC_RUNTIME_ARCHIVE").map(PathBuf::from);
    let env_profiler = std::env::var_os("NJC_PROFILER_ARCHIVE").map(PathBuf::from);
    let exe_path = std::env::current_exe().ok();
    discover_runtime_archive(explicit, env_archive, env_profiler, exe_path.as_deref())
}

/// Validates a JavaScript source file through source loading, frontend parsing
/// and strict-subset checking, semantic analysis, and verified IR lowering.
///
/// # Errors
///
/// Returns [`DriverError::SourceInput`] on I/O or UTF-8 failure, or
/// [`DriverError::Diagnostics`] if any compiler phase reports diagnostics.
pub fn check_source(input_path: &Path) -> Result<(), DriverError> {
    check_source_with_observer(input_path, &mut |_| {})
}

/// Validates a JavaScript source file while reporting each [`CompileStage`] to `on_stage`.
///
/// # Errors
///
/// Returns [`DriverError::SourceInput`] on I/O or UTF-8 failure, or
/// [`DriverError::Diagnostics`] if any compiler phase reports diagnostics.
pub fn check_source_with_observer(
    input_path: &Path,
    on_stage: &mut dyn FnMut(CompileStage),
) -> Result<(), DriverError> {
    compile_to_ir(input_path, on_stage).map(|_| ())
}

/// Compiles a JavaScript source file according to `request` using failure-safe
/// artifact staging and publication.
///
/// Output paths are validated before compilation so input files, protected
/// configuration files, and directories are never overwritten or deleted. On
/// any compilation or publication failure after output-path validation, any
/// pre-existing stale file at `request.output_path` is removed.
///
/// # Errors
///
/// Returns [`DriverError`] on invalid output paths, source-input failure,
/// compiler diagnostics, runtime-archive discovery failure, LLVM/linker errors,
/// or filesystem I/O errors.
pub fn compile(request: &CompileRequest) -> Result<CompileOutput, DriverError> {
    compile_with_observer(request, &mut |_| {})
}

/// Compiles a JavaScript source file according to `request` while reporting
/// each [`CompileStage`] to `on_stage`.
///
/// # Errors
///
/// Returns the same [`DriverError`] variants as [`compile`].
pub fn compile_with_observer(
    request: &CompileRequest,
    on_stage: &mut dyn FnMut(CompileStage),
) -> Result<CompileOutput, DriverError> {
    let output_path = validate_output_path(request)?;
    compile_validated(request, output_path, on_stage).inspect_err(|_| {
        if let Some(path) = output_path {
            let _ = fs::remove_file(path);
        }
    })
}

fn compile_validated(
    request: &CompileRequest,
    output_path: Option<&Path>,
    on_stage: &mut dyn FnMut(CompileStage),
) -> Result<CompileOutput, DriverError> {
    let ir = compile_to_ir(&request.input_path, on_stage)?;

    match request.emit {
        EmitKind::Ir => publish_text_output(output_path, format_program(&ir)),
        EmitKind::LlvmIr => emit_llvm_ir_text(&ir, request.opt_level, on_stage)
            .and_then(|llvm_ir| publish_text_output(output_path, llvm_ir)),
        EmitKind::Object => {
            let destination = output_path.expect("validated output path for object emission");
            emit_object_artifact(&ir, request.opt_level, destination, on_stage)
        }
        EmitKind::Executable => {
            let destination = output_path.expect("validated output path for executable emission");
            emit_executable_artifact(
                &ir,
                request.opt_level,
                request.runtime_archive.as_ref(),
                destination,
                on_stage,
            )
        }
    }
}

fn compile_to_ir(
    input_path: &Path,
    on_stage: &mut dyn FnMut(CompileStage),
) -> Result<IrProgram, DriverError> {
    on_stage(CompileStage::Parsing);
    let mut sources = SourceMap::new();
    let source_id = sources
        .read_path(input_path)
        .map_err(DriverError::SourceInput)?;
    let source = sources
        .get(source_id)
        .expect("source file was just inserted into SourceMap");

    let map_diags = |diagnostics: Vec<Diagnostic>| {
        let rendered = render_diagnostics(&diagnostics, &sources);
        DriverError::Diagnostics {
            diagnostics,
            rendered,
        }
    };

    let semantic = {
        let allocator = Allocator::default();
        let parsed = parse_and_validate(&allocator, source).map_err(map_diags)?;
        on_stage(CompileStage::Analyzing);
        analyze(&parsed).map_err(map_diags)?
    };

    on_stage(CompileStage::LoweringIr);
    lower_program(&semantic).map_err(map_diags)
}

fn emit_llvm_ir_text(
    ir: &IrProgram,
    opt_level: OptLevel,
    on_stage: &mut dyn FnMut(CompileStage),
) -> Result<String, DriverError> {
    on_stage(CompileStage::LoweringLlvm);
    let context = Context::create();
    TargetConfig::host_linux_x86_64(opt_level)
        .and_then(|target_config| {
            create_target_machine(&target_config).and_then(|target_machine| {
                lower_ir_to_module(&context, ir, &target_config, &target_machine).and_then(
                    |module| {
                        optimize_module(&module, &target_machine, opt_level)
                            .map(|()| module.print_to_string().to_string())
                    },
                )
            })
        })
        .map_err(DriverError::Codegen)
}

fn emit_temp_object(
    ir: &IrProgram,
    opt_level: OptLevel,
    temp_dir: &TempBuildDir,
    on_stage: &mut dyn FnMut(CompileStage),
) -> Result<PathBuf, DriverError> {
    on_stage(CompileStage::LoweringLlvm);
    let context = Context::create();
    let obj_path = temp_dir.path().join("module.o");
    TargetConfig::host_linux_x86_64(opt_level)
        .and_then(|target_config| {
            create_target_machine(&target_config).and_then(|target_machine| {
                lower_ir_to_module(&context, ir, &target_config, &target_machine).and_then(
                    |module| {
                        on_stage(CompileStage::EmittingObject);
                        compile_module_to_object(&module, &target_machine, opt_level, &obj_path)
                            .map(|()| obj_path)
                    },
                )
            })
        })
        .map_err(DriverError::Codegen)
}

fn emit_object_artifact(
    ir: &IrProgram,
    opt_level: OptLevel,
    destination: &Path,
    on_stage: &mut dyn FnMut(CompileStage),
) -> Result<CompileOutput, DriverError> {
    TempBuildDir::new().and_then(|temp_dir| {
        emit_temp_object(ir, opt_level, &temp_dir, on_stage)
            .and_then(|obj_path| publish_file(&obj_path, destination))
            .map(|()| CompileOutput {
                output_path: Some(destination.to_path_buf()),
                text_output: None,
            })
    })
}

fn emit_executable_artifact(
    ir: &IrProgram,
    opt_level: OptLevel,
    explicit_runtime: Option<&RuntimeArchive>,
    destination: &Path,
    on_stage: &mut dyn FnMut(CompileStage),
) -> Result<CompileOutput, DriverError> {
    discover_runtime_archive_from_env(explicit_runtime).and_then(|runtime| {
        TempBuildDir::new().and_then(|temp_dir| {
            emit_temp_object(ir, opt_level, &temp_dir, on_stage).and_then(|obj_path| {
                prepare_staging_file(destination).and_then(|staging| {
                    on_stage(CompileStage::Linking);
                    let link_config =
                        LinkConfig::with_clang(vec![obj_path], staging.path().to_path_buf());
                    link_runtime_executable(&link_config, &runtime)
                        .map_err(DriverError::Codegen)
                        .and_then(|()| staging.commit(destination))
                        .map(|()| CompileOutput {
                            output_path: Some(destination.to_path_buf()),
                            text_output: None,
                        })
                })
            })
        })
    })
}

fn publish_text_output(
    output_path: Option<&Path>,
    text: String,
) -> Result<CompileOutput, DriverError> {
    if let Some(destination) = output_path {
        publish_bytes(destination, text.as_bytes()).map(|()| CompileOutput {
            output_path: Some(destination.to_path_buf()),
            text_output: None,
        })
    } else {
        Ok(CompileOutput {
            output_path: None,
            text_output: Some(text),
        })
    }
}

fn validate_output_path(request: &CompileRequest) -> Result<Option<&Path>, DriverError> {
    let Some(output) = request.output_path.as_deref() else {
        return match request.emit {
            EmitKind::Executable | EmitKind::Object => Err(DriverError::InvalidOutputPath {
                path: PathBuf::new(),
                reason: "output path is required for object and executable emission",
            }),
            EmitKind::Ir | EmitKind::LlvmIr => Ok(None),
        };
    };

    if output.as_os_str().is_empty() {
        return Err(DriverError::InvalidOutputPath {
            path: output.to_path_buf(),
            reason: "output path must not be empty",
        });
    }

    if output.is_dir() {
        return Err(DriverError::InvalidOutputPath {
            path: output.to_path_buf(),
            reason: "output path is a directory",
        });
    }

    let cwd = std::env::current_dir().ok();
    let normalized_output = normalize_path_with_cwd(output, cwd.as_deref());
    let collides_with_input =
        normalized_output == normalize_path_with_cwd(&request.input_path, cwd.as_deref());
    let collides_with_protected = request
        .protected_paths
        .iter()
        .any(|protected| normalized_output == normalize_path_with_cwd(protected, cwd.as_deref()));

    if collides_with_input || collides_with_protected {
        return Err(DriverError::InvalidOutputPath {
            path: output.to_path_buf(),
            reason: "output path must not overwrite input or protected files",
        });
    }

    Ok(Some(output))
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn normalize_path_with_cwd(path: &Path, cwd: Option<&Path>) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    match (path.is_relative(), cwd) {
        (true, Some(base)) => lexical_normalize(&base.join(path)),
        _ => lexical_normalize(path),
    }
}

fn parent_dir_for_staging(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

fn next_unique_suffix() -> String {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}-{seq}", std::process::id())
}

fn io_error(path: &Path, err: io::Error) -> DriverError {
    DriverError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    }
}

struct TempBuildDir {
    path: PathBuf,
}

impl TempBuildDir {
    fn create_in(base: &Path) -> Result<Self, DriverError> {
        let path = base.join(format!("njc-build-{}", next_unique_suffix()));
        fs::create_dir_all(&path).map_err(|err| io_error(&path, err))?;
        Ok(Self { path })
    }

    fn new() -> Result<Self, DriverError> {
        Self::create_in(&std::env::temp_dir())
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempBuildDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct StagingFile {
    path: PathBuf,
    committed: bool,
}

impl StagingFile {
    fn new_in(parent: &Path) -> Self {
        let path = parent.join(format!(".njc-stage-{}", next_unique_suffix()));
        Self {
            path,
            committed: false,
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn commit(mut self, destination: &Path) -> Result<(), DriverError> {
        fs::rename(&self.path, destination).map_err(|err| io_error(destination, err))?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for StagingFile {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn prepare_staging_file(destination: &Path) -> Result<StagingFile, DriverError> {
    let parent = parent_dir_for_staging(destination);
    fs::create_dir_all(parent).map_err(|err| io_error(parent, err))?;
    Ok(StagingFile::new_in(parent))
}

fn write_file_bytes(path: &Path, bytes: &[u8]) -> Result<(), DriverError> {
    fs::write(path, bytes).map_err(|err| io_error(path, err))
}

fn publish_bytes(destination: &Path, bytes: &[u8]) -> Result<(), DriverError> {
    prepare_staging_file(destination).and_then(|staging| {
        write_file_bytes(staging.path(), bytes).and_then(|()| staging.commit(destination))
    })
}

fn publish_file(source: &Path, destination: &Path) -> Result<(), DriverError> {
    prepare_staging_file(destination).and_then(|staging| {
        fs::copy(source, staging.path())
            .map_err(|err| io_error(staging.path(), err))
            .and_then(|_| staging.commit(destination))
    })
}

#[cfg(test)]
#[path = "../tests/unit/driver.rs"]
mod tests;
