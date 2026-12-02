use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use njc_codegen::{CodegenError, OptLevel, RuntimeArchive};
use njc_diagnostics::{
    CODE_INTERNAL_ERROR, CODE_SYNTAX_ERROR, Diagnostic, DiagnosticCategory, SourceInputError,
};

use super::*;

const TARGET: &str = "x86_64-unknown-linux-gnu";
const NIGHTLY: &str = include_str!("../../../../scripts/coverage-nightly.pin");

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TestTempDir {
    path: PathBuf,
}

impl TestTempDir {
    fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "njc-driver-unit-{label}-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, rel: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&full, contents).expect("write test fixture");
        full
    }
}

impl Drop for TestTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn assert_success(output: Output) -> String {
    assert!(
        output.status.success(),
        "command failed ({:?})\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout).expect("UTF-8 command stdout")
}

fn find_rlib(directory: &Path, prefix: &str) -> PathBuf {
    let matches = fs::read_dir(directory)
        .expect("read rustlib directory")
        .map(|entry| entry.expect("rustlib dir entry").path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(prefix))
                && path.extension().is_some_and(|ext| ext == "rlib")
        })
        .collect::<Vec<_>>();
    assert_eq!(matches.len(), 1, "expected one {prefix}*.rlib: {matches:?}");
    matches.into_iter().next().expect("single profiler rlib")
}

fn test_runtime_archive() -> &'static RuntimeArchive {
    static ARCHIVE: OnceLock<(PathBuf, RuntimeArchive)> = OnceLock::new();
    let (_, archive) = ARCHIVE.get_or_init(|| {
        let target_dir = std::env::temp_dir().join(format!(
            "njc-driver-unit-runtime-{}",
            if cfg!(coverage) { "cov" } else { "std" }
        ));
        let mut rustflags = "-C relocation-model=pic -C panic=unwind".to_owned();
        let instrumented = cfg!(coverage);
        if instrumented {
            rustflags.push_str(" -C instrument-coverage");
        }
        if cfg!(coverage_nightly) {
            rustflags.push_str(" -Z coverage-options=branch");
        }

        let mut cargo_cmd = Command::new(env!("CARGO"));
        cargo_cmd.current_dir(env!("CARGO_MANIFEST_DIR"));
        if cfg!(coverage_nightly) {
            cargo_cmd.env("RUSTUP_TOOLCHAIN", NIGHTLY.trim());
        }
        assert_success(
            cargo_cmd
                .args([
                    "build",
                    "--locked",
                    "-p",
                    "njc-runtime",
                    "--target",
                    TARGET,
                    "--profile",
                    "dev",
                ])
                .arg("--target-dir")
                .arg(&target_dir)
                .env_remove("RUSTC_WRAPPER")
                .env_remove("RUSTC_WORKSPACE_WRAPPER")
                .env_remove("CARGO_ENCODED_RUSTFLAGS")
                .env("RUSTFLAGS", rustflags)
                .output()
                .expect("build njc-runtime archive for unit tests"),
        );

        let runtime_path = target_dir.join(TARGET).join("debug/libnjc_runtime.a");
        let archive = if instrumented {
            let mut rustc_cmd = Command::new("rustc");
            if cfg!(coverage_nightly) {
                rustc_cmd.env("RUSTUP_TOOLCHAIN", NIGHTLY.trim());
            }
            let sysroot = assert_success(
                rustc_cmd
                    .args(["--print", "sysroot"])
                    .output()
                    .expect("query rustc sysroot"),
            );
            let rust_lib_dir = Path::new(sysroot.trim())
                .join("lib/rustlib")
                .join(TARGET)
                .join("lib");
            let profiler = find_rlib(&rust_lib_dir, "libprofiler_builtins-");
            RuntimeArchive::instrumented(runtime_path, profiler)
        } else {
            RuntimeArchive::new(runtime_path)
        };
        (target_dir, archive)
    });
    archive
}

fn base_request(input_path: PathBuf, emit: EmitKind) -> CompileRequest {
    CompileRequest {
        input_path,
        output_path: None,
        protected_paths: Vec::new(),
        opt_level: OptLevel::Debug,
        emit,
        runtime_archive: None,
    }
}

#[test]
fn check_source_accepts_valid_script_and_reports_phase_errors() {
    let dir = TestTempDir::new("check");

    let valid = dir.write("valid.js", "\"use strict\";\nconsole.log(20 + 22);\n");
    check_source(&valid).expect("valid strict JS script passes check_source");

    let syntax = dir.write("syntax.js", "\"use strict\";\nconsole.log(1 + );\n");
    let err = check_source(&syntax).expect_err("syntax error must fail");
    assert_eq!(err.exit_code(), 1);
    assert!(matches!(err, DriverError::Diagnostics { .. }));
    assert!(err.to_string().contains("NJC-0100"));

    let sloppy = dir.write("sloppy.js", "console.log(20 + 22);\n");
    let err = check_source(&sloppy).expect_err("missing use strict must fail");
    assert_eq!(err.exit_code(), 1);
    assert!(err.to_string().contains("NJC-0200"));

    let semantic = dir.write("semantic.js", "\"use strict\";\nconsole.log(1) + 2;\n");
    let err = check_source(&semantic).expect_err("semantic error must fail");
    assert_eq!(err.exit_code(), 1);
    assert!(matches!(err, DriverError::Diagnostics { .. }));
    assert!(err.to_string().contains("NJC-0300"));
    assert!(err.to_string().contains("non-Number coercion"));

    let missing = dir.path().join("does-not-exist.js");
    let err = check_source(&missing).expect_err("missing file must fail");
    assert_eq!(err.exit_code(), 1);
    assert!(matches!(
        err,
        DriverError::SourceInput(SourceInputError::Io { .. })
    ));

    let bad_utf8 = dir.write("bad.js", [0xff, 0xfe, 0xfd]);
    let err = check_source(&bad_utf8).expect_err("invalid UTF-8 must fail");
    assert_eq!(err.exit_code(), 1);
    assert!(matches!(
        err,
        DriverError::SourceInput(SourceInputError::InvalidUtf8 { .. })
    ));
}

#[test]
fn discover_runtime_archive_follows_resolution_priority() {
    let dir = TestTempDir::new("discover");
    let sibling_archive = dir.write("bin/libnjc_runtime.a", b"!<arch>\n");
    let fake_exe = dir.path().join("bin/njc");
    let explicit = RuntimeArchive::new(PathBuf::from("/explicit/libnjc_runtime.a"));

    // 1. Explicit wins over env and exe sibling.
    let resolved = discover_runtime_archive(
        Some(&explicit),
        Some(PathBuf::from("/env/libnjc_runtime.a")),
        Some(PathBuf::from("/env/libprofiler.rlib")),
        Some(&fake_exe),
    )
    .expect("explicit archive resolves");
    assert_eq!(resolved, explicit);

    // 2a. Env archive without profiler (and with empty profiler).
    let env_plain = discover_runtime_archive(
        None,
        Some(PathBuf::from("/env/libnjc_runtime.a")),
        None,
        Some(&fake_exe),
    )
    .expect("env archive without profiler resolves");
    assert_eq!(
        env_plain,
        RuntimeArchive::new(PathBuf::from("/env/libnjc_runtime.a"))
    );

    let env_empty_prof = discover_runtime_archive(
        None,
        Some(PathBuf::from("/env/libnjc_runtime.a")),
        Some(PathBuf::new()),
        Some(&fake_exe),
    )
    .expect("env archive with empty profiler resolves as plain");
    assert_eq!(
        env_empty_prof,
        RuntimeArchive::new(PathBuf::from("/env/libnjc_runtime.a"))
    );

    // 2b. Env archive with profiler.
    let env_inst = discover_runtime_archive(
        None,
        Some(PathBuf::from("/env/libnjc_runtime.a")),
        Some(PathBuf::from("/env/libprofiler.rlib")),
        Some(&fake_exe),
    )
    .expect("env archive with profiler resolves");
    assert_eq!(
        env_inst,
        RuntimeArchive::instrumented(
            PathBuf::from("/env/libnjc_runtime.a"),
            PathBuf::from("/env/libprofiler.rlib"),
        )
    );

    // 3. Empty env archive falls through to exe sibling.
    let sibling = discover_runtime_archive(None, Some(PathBuf::new()), None, Some(&fake_exe))
        .expect("exe sibling resolves");
    assert_eq!(sibling, RuntimeArchive::new(sibling_archive));

    // 4a. Missing sibling reports searched candidate.
    let missing_exe = dir.path().join("empty_bin/njc");
    let err = discover_runtime_archive(None, None, None, Some(&missing_exe))
        .expect_err("missing sibling must fail");
    assert!(matches!(
        err,
        DriverError::RuntimeArchiveNotFound { ref searched }
            if searched == &[dir.path().join("empty_bin/libnjc_runtime.a")]
    ));

    // 4b. No exe_path or root exe_path (no parent) reports empty searched list.
    let err_none =
        discover_runtime_archive(None, None, None, None).expect_err("no exe path must fail");
    assert!(matches!(
        err_none,
        DriverError::RuntimeArchiveNotFound { ref searched } if searched.is_empty()
    ));

    let err_root = discover_runtime_archive(None, None, None, Some(Path::new("/")))
        .expect_err("root exe path has no parent");
    assert!(matches!(
        err_root,
        DriverError::RuntimeArchiveNotFound { ref searched } if searched.is_empty()
    ));

    // Convenience env wrapper works with explicit override and exercises env lookup when None.
    assert_eq!(
        discover_runtime_archive_from_env(Some(&explicit)).expect("explicit via env wrapper"),
        explicit
    );
    let _ = discover_runtime_archive_from_env(None);
}

#[test]
fn compile_emits_ir_and_llvm_ir_to_stdout_and_files() {
    let dir = TestTempDir::new("text-emit");
    let input = dir.write("main.js", "\"use strict\";\nconsole.log(20 + 22);\n");

    // EmitKind::Ir -> stdout
    let ir_stdout = compile(&base_request(input.clone(), EmitKind::Ir)).expect("emit IR stdout");
    assert_eq!(ir_stdout.output_path, None);
    let ir_text = ir_stdout.text_output.expect("IR text returned");
    assert!(ir_text.contains("fn @main()"));
    assert!(ir_text.contains("add"));

    // EmitKind::Ir -> nested file (including atomic replacement of an existing non-protected file)
    let ir_path = dir.write("nested/out.ir", "stale ir contents");
    let mut ir_file_req = base_request(input.clone(), EmitKind::Ir);
    ir_file_req.output_path = Some(ir_path.clone());
    let ir_file_out = compile(&ir_file_req).expect("emit IR file");
    assert_eq!(
        ir_file_out,
        CompileOutput {
            output_path: Some(ir_path.clone()),
            text_output: None,
        }
    );
    assert_eq!(fs::read_to_string(&ir_path).expect("read IR file"), ir_text);

    // EmitKind::LlvmIr (Debug -> stdout, Release -> file)
    let llvm_debug =
        compile(&base_request(input.clone(), EmitKind::LlvmIr)).expect("emit LLVM IR Debug");
    let debug_text = llvm_debug.text_output.expect("LLVM IR Debug text");
    assert!(debug_text.contains("define i32 @main()"));
    assert!(debug_text.contains("@njc_rt_init"));
    assert!(debug_text.contains("@njc_rt_console_log"));

    let llvm_path = dir.path().join("build/out.ll");
    let mut llvm_release_req = base_request(input, EmitKind::LlvmIr);
    llvm_release_req.opt_level = OptLevel::Release;
    llvm_release_req.output_path = Some(llvm_path.clone());
    let llvm_release_out = compile(&llvm_release_req).expect("emit LLVM IR Release");
    assert_eq!(llvm_release_out.output_path, Some(llvm_path.clone()));
    assert_eq!(llvm_release_out.text_output, None);
    let release_text = fs::read_to_string(&llvm_path).expect("read LLVM IR file");
    assert!(release_text.contains("define"));
    assert!(release_text.contains("@main"));
}

#[test]
fn compile_emits_elf_object_and_standalone_executables() {
    let dir = TestTempDir::new("native-emit");
    let input = dir.write("main.js", "\"use strict\";\nconsole.log(20 + 22);\n");

    // EmitKind::Object (Debug & Release)
    for (name, opt_level) in [
        ("debug.o", OptLevel::Debug),
        ("release.o", OptLevel::Release),
    ] {
        let obj_path = dir.path().join("obj").join(name);
        let mut req = base_request(input.clone(), EmitKind::Object);
        req.opt_level = opt_level;
        req.output_path = Some(obj_path.clone());
        let out = compile(&req).expect("emit ELF object");
        assert_eq!(
            out,
            CompileOutput {
                output_path: Some(obj_path.clone()),
                text_output: None,
            }
        );
        let bytes = fs::read(&obj_path).expect("read object file");
        assert!(bytes.starts_with(b"\x7fELF"), "object must be ELF");
    }

    // EmitKind::Executable (Debug & Release)
    let runtime = test_runtime_archive().clone();
    for (name, opt_level) in [
        ("app_debug", OptLevel::Debug),
        ("app_release", OptLevel::Release),
    ] {
        let exe_path = dir.path().join("bin").join(name);
        let mut req = base_request(input.clone(), EmitKind::Executable);
        req.opt_level = opt_level;
        req.output_path = Some(exe_path.clone());
        req.runtime_archive = Some(runtime.clone());
        let out = compile(&req).expect("emit native executable");
        assert_eq!(
            out,
            CompileOutput {
                output_path: Some(exe_path.clone()),
                text_output: None,
            }
        );

        let mut run_cmd = Command::new(&exe_path);
        if cfg!(coverage) {
            run_cmd.env("LLVM_PROFILE_FILE", "/dev/null");
        }
        let run_out = run_cmd.output().expect("execute compiled native binary");
        assert!(run_out.status.success(), "native binary must exit 0");
        assert_eq!(String::from_utf8_lossy(&run_out.stdout), "42\n");
    }
}

#[test]
fn compile_validates_output_paths_and_protects_source_and_config() {
    let dir = TestTempDir::new("validate");
    let input = dir.write("main.js", "\"use strict\";\nconsole.log(1);\n");
    let config = dir.write("njc.toml", "[project]\nname = \"demo\"\n");

    // Missing output_path for Object and Executable
    for emit in [EmitKind::Object, EmitKind::Executable] {
        let err =
            compile(&base_request(input.clone(), emit)).expect_err("missing output_path must fail");
        assert!(matches!(
            err,
            DriverError::InvalidOutputPath {
                reason: "output path is required for object and executable emission",
                ..
            }
        ));
    }

    // Empty output_path
    let mut empty_req = base_request(input.clone(), EmitKind::Ir);
    empty_req.output_path = Some(PathBuf::new());
    let err = compile(&empty_req).expect_err("empty output_path must fail");
    assert!(matches!(
        err,
        DriverError::InvalidOutputPath {
            reason: "output path must not be empty",
            ..
        }
    ));

    // Directory output_path (must not delete directory)
    let out_dir = dir.path().join("existing_dir");
    fs::create_dir_all(&out_dir).expect("create existing_dir");
    let mut dir_req = base_request(input.clone(), EmitKind::Object);
    dir_req.output_path = Some(out_dir.clone());
    let err = compile(&dir_req).expect_err("directory output_path must fail");
    assert!(matches!(
        err,
        DriverError::InvalidOutputPath {
            reason: "output path is a directory",
            ..
        }
    ));
    assert!(out_dir.is_dir(), "directory must remain intact");

    // Collision with input_path (must not delete input)
    let mut input_collision = base_request(input.clone(), EmitKind::Executable);
    input_collision.output_path = Some(dir.path().join("./main.js"));
    let err = compile(&input_collision).expect_err("collision with input_path must fail");
    assert!(matches!(
        err,
        DriverError::InvalidOutputPath {
            reason: "output path must not overwrite input or protected files",
            ..
        }
    ));
    assert!(input.is_file(), "input_path must never be deleted");

    // Collision via symlink pointing to input_path (must not overwrite or delete input)
    let symlink_path = dir.path().join("alias_to_main.js");
    std::os::unix::fs::symlink(&input, &symlink_path).expect("create symlink to input");
    let mut symlink_collision = base_request(input.clone(), EmitKind::Executable);
    symlink_collision.output_path = Some(symlink_path);
    let err = compile(&symlink_collision).expect_err("symlink collision with input must fail");
    assert!(matches!(
        err,
        DriverError::InvalidOutputPath {
            reason: "output path must not overwrite input or protected files",
            ..
        }
    ));
    assert!(
        input.is_file(),
        "input_path must remain intact after symlink collision"
    );

    // Collision with protected_paths (njc.toml)
    let mut config_collision = base_request(input.clone(), EmitKind::Executable);
    config_collision.output_path = Some(config.clone());
    config_collision.protected_paths = vec![config.clone()];
    let err = compile(&config_collision).expect_err("collision with protected path must fail");
    assert!(matches!(
        err,
        DriverError::InvalidOutputPath {
            reason: "output path must not overwrite input or protected files",
            ..
        }
    ));
    assert!(config.is_file(), "protected config must never be deleted");

    // CompileRequest / CompileOutput / EmitKind derives
    let cloned = config_collision.clone();
    assert_eq!(config_collision, cloned);
    assert!(format!("{config_collision:?}").contains("Executable"));
}

#[test]
fn compile_removes_stale_output_on_failure_and_cleans_staging() {
    let dir = TestTempDir::new("stale");
    let bad_js = dir.write("bad.js", "\"use strict\";\nconsole.log(1 + );\n");
    let good_js = dir.write("good.js", "\"use strict\";\nconsole.log(20 + 22);\n");

    // 1. Stale output removed when compilation fails on diagnostics
    let stale_ir = dir.write("stale.ir", "old content");
    let mut fail_file_req = base_request(bad_js.clone(), EmitKind::Ir);
    fail_file_req.output_path = Some(stale_ir.clone());
    assert!(compile(&fail_file_req).is_err());
    assert!(
        !stale_ir.exists(),
        "stale output must be removed on failure"
    );

    // 2. Failure with output_path == None (stdout mode)
    assert!(compile(&base_request(bad_js, EmitKind::Ir)).is_err());

    // 3. Stale executable removed when linking fails with invalid runtime archive
    let bad_archive = dir.write("not_an_archive.a", b"corrupt");
    let stale_exe = dir.write("bin/stale_app", b"old binary");
    let mut bad_link_req = base_request(good_js, EmitKind::Executable);
    bad_link_req.output_path = Some(stale_exe.clone());
    bad_link_req.runtime_archive = Some(RuntimeArchive::new(bad_archive));
    let err = compile(&bad_link_req).expect_err("corrupt runtime archive must fail link");
    assert!(matches!(
        err,
        DriverError::Codegen(CodegenError::InvalidRuntimeArchive { .. })
    ));
    assert!(!stale_exe.exists(), "stale executable must be removed");

    // Ensure no leftover staging files remain in bin/
    let remaining: Vec<_> = fs::read_dir(dir.path().join("bin"))
        .expect("read bin dir")
        .map(|entry| entry.expect("dir entry").file_name())
        .collect();
    assert!(
        remaining.is_empty(),
        "staging files must be cleaned up on failure: {remaining:?}"
    );
}

#[test]
fn driver_error_display_source_and_exit_codes() {
    let source_err = DriverError::SourceInput(SourceInputError::InvalidUtf8 {
        path: PathBuf::from("bad.js"),
    });
    assert_eq!(source_err.exit_code(), 1);
    assert!(source_err.source().is_some());
    assert!(source_err.to_string().contains("not valid UTF-8"));

    let syntax_diag = DriverError::Diagnostics {
        diagnostics: vec![Diagnostic::error(
            CODE_SYNTAX_ERROR,
            DiagnosticCategory::SyntaxError,
            "unexpected token",
        )],
        rendered: "error[NJC-0100]: unexpected token".to_owned(),
    };
    assert_eq!(syntax_diag.exit_code(), 1);
    assert!(syntax_diag.source().is_none());
    assert_eq!(syntax_diag.to_string(), "error[NJC-0100]: unexpected token");

    let ice_diag = DriverError::Diagnostics {
        diagnostics: vec![Diagnostic::error(
            CODE_INTERNAL_ERROR,
            DiagnosticCategory::InternalError,
            "verifier failed",
        )],
        rendered: "error[NJC-0900]: verifier failed".to_owned(),
    };
    assert_eq!(ice_diag.exit_code(), 3);
    assert!(ice_diag.source().is_none());

    let invalid_out = DriverError::InvalidOutputPath {
        path: PathBuf::from("out"),
        reason: "bad path",
    };
    assert_eq!(invalid_out.exit_code(), 1);
    assert!(invalid_out.source().is_none());
    assert!(
        invalid_out
            .to_string()
            .contains("invalid output path `out`: bad path")
    );

    let missing_rt_empty = DriverError::RuntimeArchiveNotFound {
        searched: Vec::new(),
    };
    assert_eq!(missing_rt_empty.exit_code(), 1);
    assert!(missing_rt_empty.source().is_none());
    assert!(missing_rt_empty.to_string().contains("NJC_RUNTIME_ARCHIVE"));
    assert!(!missing_rt_empty.to_string().contains("searched:"));

    let missing_rt_searched = DriverError::RuntimeArchiveNotFound {
        searched: vec![PathBuf::from("/a/libnjc_runtime.a")],
    };
    assert_eq!(missing_rt_searched.exit_code(), 1);
    assert!(
        missing_rt_searched
            .to_string()
            .contains("searched: `/a/libnjc_runtime.a`")
    );

    let ir_verify_err = DriverError::Codegen(CodegenError::IrVerification {
        details: "missing terminator".to_owned(),
    });
    assert_eq!(ir_verify_err.exit_code(), 3);
    assert!(ir_verify_err.source().is_some());
    assert!(ir_verify_err.to_string().contains("missing terminator"));

    let mod_verify_err = DriverError::Codegen(CodegenError::ModuleVerification {
        message: "broken module".to_owned(),
    });
    assert_eq!(mod_verify_err.exit_code(), 3);
    assert!(mod_verify_err.source().is_some());

    let other_codegen_err = DriverError::Codegen(CodegenError::EmptyObjectList);
    assert_eq!(other_codegen_err.exit_code(), 1);
    assert!(other_codegen_err.source().is_some());

    let io_err = DriverError::Io {
        path: PathBuf::from("artifact.o"),
        message: "permission denied".to_owned(),
    };
    assert_eq!(io_err.exit_code(), 1);
    assert!(io_err.source().is_none());
    assert!(
        io_err
            .to_string()
            .contains("I/O error for `artifact.o`: permission denied")
    );
}

#[test]
fn path_normalization_and_staging_helpers_cover_error_and_edge_cases() {
    let dir = TestTempDir::new("helpers");

    // normalize_path_with_cwd: relative with cwd, relative without cwd, absolute with . and ..
    let rel_with_cwd = normalize_path_with_cwd(
        Path::new("sub/./../out.js"),
        Some(Path::new("/nonexistent/base")),
    );
    assert_eq!(rel_with_cwd, PathBuf::from("/nonexistent/base/out.js"));

    let rel_no_cwd = normalize_path_with_cwd(Path::new("./a/b/../c.js"), None);
    assert_eq!(rel_no_cwd, PathBuf::from("a/c.js"));

    let abs_norm = normalize_path_with_cwd(
        Path::new("/nonexistent/x/../y.js"),
        Some(Path::new("/ignored")),
    );
    assert_eq!(abs_norm, PathBuf::from("/nonexistent/y.js"));

    // parent_dir_for_staging: nested path vs bare filename vs root
    assert_eq!(
        parent_dir_for_staging(Path::new("build/app")),
        Path::new("build")
    );
    assert_eq!(parent_dir_for_staging(Path::new("app")), Path::new("."));
    assert_eq!(parent_dir_for_staging(Path::new("/")), Path::new("."));

    // TempBuildDir: creation error when base is a regular file, and Drop removes created dir
    let blocker = dir.write("blocker", b"file");
    let err = TempBuildDir::create_in(&blocker)
        .err()
        .expect("file base must fail");
    assert!(matches!(err, DriverError::Io { .. }));

    let created_temp_path = {
        let temp = TempBuildDir::create_in(dir.path()).expect("create temp build dir");
        assert!(temp.path().is_dir());
        temp.path().to_path_buf()
    };
    assert!(
        !created_temp_path.exists(),
        "TempBuildDir must delete on drop"
    );

    // StagingFile: commit failure removes staging file on drop
    let staging = StagingFile::new_in(dir.path());
    let staging_path = staging.path().to_path_buf();
    fs::write(&staging_path, b"payload").expect("write staging file");
    let missing_dest = dir.path().join("no_such_parent/final.out");
    let commit_err = staging
        .commit(&missing_dest)
        .expect_err("rename into missing parent must fail");
    assert!(matches!(commit_err, DriverError::Io { .. }));
    assert!(
        !staging_path.exists(),
        "uncommitted staging file must be removed on drop"
    );

    // prepare_staging_file / write_file_bytes / publish_bytes / publish_file error paths
    let bad_dest = blocker.join("child.out");
    assert!(matches!(
        prepare_staging_file(&bad_dest)
            .err()
            .expect("file parent must fail"),
        DriverError::Io { .. }
    ));
    assert!(matches!(
        write_file_bytes(&bad_dest, b"x").expect_err("write under file must fail"),
        DriverError::Io { .. }
    ));
    assert!(matches!(
        publish_bytes(&bad_dest, b"x").expect_err("publish_bytes under file must fail"),
        DriverError::Io { .. }
    ));
    assert!(matches!(
        publish_file(&dir.path().join("missing.o"), &dir.path().join("out.o"))
            .expect_err("publish_file missing source must fail"),
        DriverError::Io { .. }
    ));
}
