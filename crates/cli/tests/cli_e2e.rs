//! Independent end-to-end public CLI (`njc`) verification tests for Week 2, Day 12.
//!
//! Every compilation in this suite invokes the real compiled `njc` binary via
//! `std::process::Command` (never calling compiler crate internals directly),
//! verifies ELF64 x86-64 PIE artifact invariants via `njc-test-harness`, runs
//! generated native executables in `EnvMode::Clean`, and performs byte-for-byte
//! differential verification against pinned Node.js `v26.13.1`.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Barrier, OnceLock};
use std::thread;

use njc_test_harness::{
    artifacts::inspect_native_executable,
    oracle::{NodeOracle, NodeVersion},
    runner::{ExecConfig, Termination, run_executable},
    workspace::TestWorkspace,
};

const TARGET: &str = "x86_64-unknown-linux-gnu";
const NIGHTLY: &str = include_str!("../../../scripts/coverage-nightly.pin");
const PROFILE_PATTERN: &str = "LLVM_PROFILE_FILE";
const PINNED_NODE_VERSION: NodeVersion = NodeVersion {
    major: 26,
    minor: 13,
    patch: 1,
};

const RUNTIME_ABI_MARKER_SYMBOL: &str = "njc_rt_abi_v1";
const RUNTIME_INIT_SYMBOL: &str = "njc_rt_init";
const RUNTIME_CONSOLE_LOG_SYMBOL: &str = "njc_rt_console_log";
const RUNTIME_NUMBER_EXP_SYMBOL: &str = "njc_rt_number_exp";

const PRIMARY_SOURCE: &str = "\"use strict\";\nconsole.log(20 + 22);\n";

const DIFFERENTIAL_CASES: &[(&str, &str, bool)] = &[
    (
        "arith_precedence",
        "\"use strict\";\nconsole.log((1 + 2) * (10 - 4) / 3 % 5);\n",
        false,
    ),
    (
        "ieee754_add",
        "\"use strict\";\nconsole.log(0.1 + 0.2);\n",
        false,
    ),
    (
        "infinities_and_nan",
        "\"use strict\";\nconsole.log(1 / 0, (0 - 1) / 0, 0 / 0);\n",
        false,
    ),
    (
        "exponentiation_edges",
        "\"use strict\";\nconsole.log(2 ** 10, 1 ** (1 / 0), (0 / 0) ** 0, (0 - 1) ** (1 / 0));\n",
        true,
    ),
    (
        "multi_statement_console_log",
        "\"use strict\";\nconsole.log();\nconsole.log(1, 2, 3);\n",
        false,
    ),
    (
        "neg_zero_and_sci_bounds",
        "\"use strict\";\nconsole.log((0 - 1) * 0, 1e20, 1e21, 1e-6, 1e-7);\n",
        false,
    ),
];

struct BuiltRuntimeArchive {
    _workspace: TestWorkspace,
    archive_path: PathBuf,
    profiler_path: Option<PathBuf>,
}

static DEV_RUNTIME_ARCHIVE: OnceLock<BuiltRuntimeArchive> = OnceLock::new();
static RELEASE_RUNTIME_ARCHIVE: OnceLock<BuiltRuntimeArchive> = OnceLock::new();

fn success_stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "command failed with {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout).expect("command stdout must be valid UTF-8")
}

fn cargo_or_rustc_tool(program: &str) -> Command {
    let mut command = Command::new(program);
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    if cfg!(coverage_nightly) {
        command.env("RUSTUP_TOOLCHAIN", NIGHTLY.trim());
    }
    command
}

fn find_profiler_library(directory: &Path, prefix: &str) -> PathBuf {
    let libraries = fs::read_dir(directory)
        .expect("read rustlib directory")
        .map(|entry| entry.expect("rustlib directory entry").path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(prefix)
                && path.extension().is_some_and(|ext| ext == "rlib")
        })
        .collect::<Vec<_>>();
    assert_eq!(
        libraries.len(),
        1,
        "expected exactly one `{prefix}*.rlib` in {directory:?}, found: {libraries:?}"
    );
    libraries.into_iter().next().unwrap()
}

fn build_isolated_runtime_archive(profile: &str) -> BuiltRuntimeArchive {
    let workspace =
        TestWorkspace::new(&format!("cli-e2e-runtime-{profile}")).expect("runtime temp workspace");
    let target_dir = workspace.artifact_path("cargo-runtime-target");

    let mut rustflags = "-C relocation-model=pic -C panic=unwind".to_owned();
    let instrumented = cfg!(coverage);
    if instrumented {
        rustflags.push_str(" -C instrument-coverage");
    }
    if cfg!(coverage_nightly) {
        rustflags.push_str(" -Z coverage-options=branch");
    }

    success_stdout(
        cargo_or_rustc_tool(env!("CARGO"))
            .args([
                "build",
                "--locked",
                "-p",
                "njc-runtime",
                "--target",
                TARGET,
                "--profile",
                profile,
            ])
            .arg("--target-dir")
            .arg(&target_dir)
            .env_remove("RUSTC_WRAPPER")
            .env_remove("RUSTC_WORKSPACE_WRAPPER")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env("RUSTFLAGS", rustflags)
            .output()
            .expect("build isolated libnjc_runtime.a"),
    );

    let archive_path = target_dir
        .join(TARGET)
        .join(if profile == "dev" { "debug" } else { profile })
        .join("libnjc_runtime.a");
    assert!(
        archive_path.is_file(),
        "expected built runtime archive at {}",
        archive_path.display()
    );

    let profiler_path = if instrumented {
        let sysroot = success_stdout(
            cargo_or_rustc_tool("rustc")
                .args(["--print", "sysroot"])
                .output()
                .expect("query rustc sysroot"),
        );
        let lib_dir = Path::new(sysroot.trim())
            .join("lib/rustlib")
            .join(TARGET)
            .join("lib");
        Some(find_profiler_library(&lib_dir, "libprofiler_builtins-"))
    } else {
        None
    };

    BuiltRuntimeArchive {
        _workspace: workspace,
        archive_path,
        profiler_path,
    }
}

fn runtime_archive(release: bool) -> &'static BuiltRuntimeArchive {
    if release {
        RELEASE_RUNTIME_ARCHIVE.get_or_init(|| build_isolated_runtime_archive("release"))
    } else {
        DEV_RUNTIME_ARCHIVE.get_or_init(|| build_isolated_runtime_archive("dev"))
    }
}

fn njc_command(cwd: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_njc"));
    cmd.current_dir(cwd)
        .env_remove("NJC_RUNTIME_ARCHIVE")
        .env_remove("NJC_PROFILER_ARCHIVE");
    cmd
}

fn add_runtime_flags(cmd: &mut Command, archive: &Path, profiler: Option<&Path>) {
    cmd.arg("--runtime-archive").arg(archive);
    if let Some(prof) = profiler {
        cmd.arg("--profiler-archive").arg(prof);
    }
}

fn add_runtime_env(cmd: &mut Command, archive: &Path, profiler: Option<&Path>) {
    cmd.env("NJC_RUNTIME_ARCHIVE", archive);
    if let Some(prof) = profiler {
        cmd.env("NJC_PROFILER_ARCHIVE", prof);
    }
}

fn copy_archive_into_workspace(
    ws: &TestWorkspace,
    runtime: &BuiltRuntimeArchive,
) -> (PathBuf, Option<PathBuf>) {
    let local_archive = ws.artifact_path("runtime/libnjc_runtime.a");
    fs::create_dir_all(local_archive.parent().unwrap()).expect("create local runtime dir");
    fs::copy(&runtime.archive_path, &local_archive).expect("copy runtime archive into workspace");

    let local_profiler = runtime.profiler_path.as_ref().map(|prof| {
        let dest = ws.artifact_path("runtime/libprofiler_builtins.rlib");
        fs::copy(prof, &dest).expect("copy profiler archive into workspace");
        dest
    });

    (local_archive, local_profiler)
}

fn verify_elf_artifact(exe_path: &Path, expected_symbols: &[&str]) {
    let report = inspect_native_executable(exe_path, expected_symbols).unwrap_or_else(|err| {
        panic!(
            "ELF artifact inspection failed for {}: {err}",
            exe_path.display()
        )
    });
    assert_eq!(report.interpreter, "/lib64/ld-linux-x86-64.so.2");
    assert!(
        report.nm_output.contains(RUNTIME_ABI_MARKER_SYMBOL),
        "expected static ABI marker symbol `{RUNTIME_ABI_MARKER_SYMBOL}` in nm output for {}",
        exe_path.display()
    );
    assert!(
        report
            .needed_libraries
            .iter()
            .any(|name| name == "libc.so.6"),
        "expected libc.so.6 in DT_NEEDED: {:?}",
        report.needed_libraries
    );
    assert!(
        report.needed_libraries.iter().all(|name| matches!(
            name.as_str(),
            "libc.so.6"
                | "libgcc_s.so.1"
                | "libm.so.6"
                | "libpthread.so.0"
                | "libdl.so.2"
                | "librt.so.1"
                | "libutil.so.1"
                | "ld-linux-x86-64.so.2"
        )),
        "unexpected DT_NEEDED libraries: {:?}",
        report.needed_libraries
    );
}

fn run_clean_executable(
    launch: &TestWorkspace,
    exe_path: &Path,
    tag: &str,
) -> (Termination, String, String) {
    let mut config = ExecConfig::clean(exe_path);
    config.cwd = Some(launch.path().to_owned());
    if cfg!(coverage) && std::env::var_os(PROFILE_PATTERN).is_some() {
        config.extra_env.push((
            PROFILE_PATTERN.to_owned(),
            launch
                .artifact_path(&format!("{tag}-%p-%m.profraw"))
                .to_string_lossy()
                .into_owned(),
        ));
    }
    let outcome = run_executable(&config)
        .unwrap_or_else(|err| panic!("failed to execute {}: {err}", exe_path.display()));
    (outcome.termination, outcome.stdout, outcome.stderr)
}

fn export_native_coverage(launch: &TestWorkspace, executables: &[(&str, PathBuf)], variant: &str) {
    if !cfg!(coverage) {
        return;
    }
    let Ok(coverage_pattern) = std::env::var(PROFILE_PATTERN) else {
        return;
    };
    let Some(destination) = Path::new(&coverage_pattern).parent() else {
        return;
    };
    let maps = destination.join("debug/njc-native-coverage");
    fs::create_dir_all(&maps).expect("create njc-native-coverage dir");
    let pid = std::process::id();
    for (name, exe_path) in executables {
        fs::copy(
            exe_path,
            maps.join(format!("cli_e2e-{pid:x}-{variant}-{name}")),
        )
        .expect("copy instrumented native executable");
    }
    for entry in fs::read_dir(launch.path()).expect("read launch workspace") {
        let path = entry.expect("launch workspace entry").path();
        if path.extension().is_some_and(|ext| ext == "profraw") {
            fs::copy(&path, destination.join(path.file_name().unwrap()))
                .expect("copy native profraw");
        }
    }
}

fn assert_build_succeeded(output: &Output, label: &str) {
    assert_eq!(
        output.status.code(),
        Some(0),
        "njc build failed for {label}: status={:?}\nstdout={}\nstderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(
        output.stdout.is_empty(),
        "unexpected njc build stdout for {label}: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    for expected in [
        "Parsing ",
        "Analyzing ",
        "Lowering NativeJS IR",
        "Codegen LLVM IR",
        "Emitting native object file",
        "Linking ",
        "Finished ",
    ] {
        assert!(
            stderr.contains(expected),
            "expected `{expected}` in njc build stderr for {label}, got:\n{stderr}"
        );
    }
}

#[derive(Clone, Copy)]
enum PrimaryMode {
    ExplicitDebug,
    ExplicitRelease,
    ConfigDebug,
    ConfigReleaseOpt2,
    ConfigReleaseFlagOverride,
}

impl PrimaryMode {
    fn tag(self) -> &'static str {
        match self {
            Self::ExplicitDebug => "explicit-debug",
            Self::ExplicitRelease => "explicit-release",
            Self::ConfigDebug => "config-debug",
            Self::ConfigReleaseOpt2 => "config-opt2",
            Self::ConfigReleaseFlagOverride => "config-release-flag",
        }
    }

    fn is_release(self) -> bool {
        matches!(
            self,
            Self::ExplicitRelease | Self::ConfigReleaseOpt2 | Self::ConfigReleaseFlagOverride
        )
    }
}

#[test]
fn primary_cli_acceptance_explicit_and_config_debug_and_release() {
    let modes = [
        PrimaryMode::ExplicitDebug,
        PrimaryMode::ExplicitRelease,
        PrimaryMode::ConfigDebug,
        PrimaryMode::ConfigReleaseOpt2,
        PrimaryMode::ConfigReleaseFlagOverride,
    ];

    for mode in modes {
        let tag = mode.tag();
        let build_ws = TestWorkspace::new(&format!("cli-e2e-primary-build-{tag}")).unwrap();
        let launch_ws = TestWorkspace::new(&format!("cli-e2e-primary-launch-{tag}")).unwrap();

        build_ws
            .write_file("main.js", PRIMARY_SOURCE.as_bytes())
            .expect("write main.js");

        let runtime = runtime_archive(mode.is_release());
        let (local_archive, local_profiler) = copy_archive_into_workspace(&build_ws, runtime);

        let mut cmd = njc_command(build_ws.path());
        match mode {
            PrimaryMode::ExplicitDebug => {
                cmd.args(["build", "main.js", "-o", "out/main"]);
                add_runtime_flags(&mut cmd, &local_archive, local_profiler.as_deref());
            }
            PrimaryMode::ExplicitRelease => {
                cmd.args(["build", "main.js", "-o", "out/main", "--release"]);
                add_runtime_flags(&mut cmd, &local_archive, local_profiler.as_deref());
            }
            PrimaryMode::ConfigDebug => {
                build_ws
                    .write_file(
                        "njc.toml",
                        b"[project]\nname = \"primary\"\nentry = \"main.js\"\n\n[build]\noutput-dir = \"out\"\noutput-name = \"main\"\noptimization = \"0\"\n",
                    )
                    .expect("write njc.toml");
                cmd.arg("build");
                add_runtime_env(&mut cmd, &local_archive, local_profiler.as_deref());
            }
            PrimaryMode::ConfigReleaseOpt2 => {
                build_ws
                    .write_file(
                        "njc.toml",
                        b"[project]\nname = \"primary\"\nentry = \"main.js\"\n\n[build]\noutput-dir = \"out\"\noutput-name = \"main\"\noptimization = \"2\"\n",
                    )
                    .expect("write njc.toml");
                cmd.arg("build");
                add_runtime_env(&mut cmd, &local_archive, local_profiler.as_deref());
            }
            PrimaryMode::ConfigReleaseFlagOverride => {
                build_ws
                    .write_file(
                        "njc.toml",
                        b"[project]\nname = \"primary\"\nentry = \"main.js\"\n\n[build]\noutput-dir = \"out\"\noutput-name = \"main\"\noptimization = \"0\"\n",
                    )
                    .expect("write njc.toml");
                cmd.args(["build", "--release"]);
                add_runtime_flags(&mut cmd, &local_archive, local_profiler.as_deref());
            }
        }

        let output = cmd.output().expect("spawn njc build");
        assert_build_succeeded(&output, tag);

        let built_binary = build_ws.artifact_path("out/main");
        assert!(
            built_binary.is_file(),
            "expected built executable at {}",
            built_binary.display()
        );

        let standalone_binary = launch_ws.artifact_path("main");
        fs::hard_link(&built_binary, &standalone_binary)
            .expect("link standalone executable into clean launch directory");

        // Delete the source, config, runtime archive copy, and build directory before inspection and launch.
        let deleted_build_dir = build_ws.path().to_owned();
        drop(build_ws);
        assert!(
            !deleted_build_dir.exists(),
            "build/source/config directory must be deleted before execution"
        );

        verify_elf_artifact(
            &standalone_binary,
            &["main", RUNTIME_INIT_SYMBOL, RUNTIME_CONSOLE_LOG_SYMBOL],
        );

        let (termination, stdout, stderr) =
            run_clean_executable(&launch_ws, &standalone_binary, tag);
        assert_eq!(
            termination,
            Termination::Exited(0),
            "standalone execution failed for {tag}: stderr={stderr:?}"
        );
        assert!(stderr.is_empty(), "unexpected stderr for {tag}: {stderr:?}");
        assert_eq!(stdout, "42\n", "unexpected stdout for {tag}");

        export_native_coverage(&launch_ws, &[("main", standalone_binary)], tag);
    }
}

fn run_differential_cli_suite(release: bool) {
    let variant = if release { "release" } else { "debug" };
    let oracle = NodeOracle::system_default(Some(PINNED_NODE_VERSION));
    let actual_node = oracle
        .verify_version()
        .expect("pinned Node.js v26.13.1 oracle must be available");
    assert_eq!(actual_node, PINNED_NODE_VERSION);

    let build_ws = TestWorkspace::new(&format!("cli-e2e-diff-build-{variant}")).unwrap();
    let launch_ws = TestWorkspace::new(&format!("cli-e2e-diff-launch-{variant}")).unwrap();
    let runtime = runtime_archive(release);

    let mut built_cases: Vec<(&str, &str, bool, PathBuf)> =
        Vec::with_capacity(DIFFERENTIAL_CASES.len());

    for &(name, source, uses_exp) in DIFFERENTIAL_CASES {
        let src_rel = format!("src/{name}.js");
        let out_rel = format!("out/{name}");
        build_ws
            .write_file(&src_rel, source.as_bytes())
            .expect("write differential fixture");

        let mut cmd = njc_command(build_ws.path());
        cmd.args(["build", &src_rel, "-o", &out_rel]);
        if release {
            cmd.arg("--release");
        }
        add_runtime_flags(
            &mut cmd,
            &runtime.archive_path,
            runtime.profiler_path.as_deref(),
        );

        let output = cmd.output().expect("spawn njc build for differential case");
        assert_build_succeeded(&output, &format!("{variant}-{name}"));

        let built_path = build_ws.artifact_path(&out_rel);
        let standalone_path = launch_ws.artifact_path(name);
        fs::hard_link(&built_path, &standalone_path)
            .expect("link differential binary to launch dir");
        built_cases.push((name, source, uses_exp, standalone_path));
    }

    let build_dir = build_ws.path().to_owned();
    drop(build_ws);
    assert!(
        !build_dir.exists(),
        "differential build workspace must be removed before execution"
    );

    let mut coverage_exes: Vec<(&str, PathBuf)> = Vec::with_capacity(built_cases.len());

    for (name, source, uses_exp, exe_path) in built_cases {
        if uses_exp {
            verify_elf_artifact(
                &exe_path,
                &[
                    "main",
                    RUNTIME_INIT_SYMBOL,
                    RUNTIME_CONSOLE_LOG_SYMBOL,
                    RUNTIME_NUMBER_EXP_SYMBOL,
                ],
            );
        } else {
            verify_elf_artifact(
                &exe_path,
                &["main", RUNTIME_INIT_SYMBOL, RUNTIME_CONSOLE_LOG_SYMBOL],
            );
        }

        let (termination, stdout, stderr) =
            run_clean_executable(&launch_ws, &exe_path, &format!("{variant}-{name}"));
        assert_eq!(
            termination,
            Termination::Exited(0),
            "native binary failed for {name} ({variant}): stderr={stderr:?}"
        );
        assert!(
            stderr.is_empty(),
            "unexpected native stderr for {name} ({variant}): {stderr:?}"
        );

        let oracle_result = oracle
            .run_strict_script(source)
            .unwrap_or_else(|err| panic!("Node oracle failed for {name}: {err}"));
        assert_eq!(
            oracle_result.termination,
            Termination::Exited(0),
            "Node oracle exited non-zero for {name}: stderr={:?}",
            oracle_result.stderr
        );
        assert!(
            oracle_result.stderr.is_empty(),
            "unexpected Node oracle stderr for {name}: {:?}",
            oracle_result.stderr
        );
        assert_eq!(
            stdout, oracle_result.stdout,
            "CLI native stdout diverged from Node.js {PINNED_NODE_VERSION} for {name} ({variant})"
        );

        coverage_exes.push((name, exe_path));
    }

    export_native_coverage(&launch_ws, &coverage_exes, &format!("diff-{variant}"));
}

#[test]
fn differential_cli_programs_match_node_oracle_debug_and_release() {
    run_differential_cli_suite(false);
    run_differential_cli_suite(true);
}

#[test]
fn invalid_and_unsupported_inputs_rejected_and_stale_output_removed() {
    let ws = TestWorkspace::new("cli-e2e-errors").unwrap();
    let runtime = runtime_archive(false);

    // 1. Malformed JS -> exit 1, NJC-0100, no output created.
    ws.write_file("malformed.js", b"let = ;\n").unwrap();
    let malformed_out = ws.artifact_path("out/malformed");
    let mut cmd = njc_command(ws.path());
    cmd.args(["build", "malformed.js", "-o", "out/malformed"]);
    add_runtime_flags(
        &mut cmd,
        &runtime.archive_path,
        runtime.profiler_path.as_deref(),
    );
    let res = cmd.output().expect("spawn njc build malformed");
    assert_eq!(res.status.code(), Some(1));
    assert!(res.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(
        stderr.contains("NJC-0100"),
        "expected NJC-0100 for malformed JS, got:\n{stderr}"
    );
    assert!(
        !malformed_out.exists(),
        "output must not be created on parse error"
    );

    // 2. Missing "use strict"; -> exit 1, NJC-0200, no output created.
    ws.write_file("non_strict.js", b"console.log(42);\n")
        .unwrap();
    let non_strict_out = ws.artifact_path("out/non_strict");
    let mut cmd = njc_command(ws.path());
    cmd.args(["build", "non_strict.js", "-o", "out/non_strict"]);
    add_runtime_flags(
        &mut cmd,
        &runtime.archive_path,
        runtime.profiler_path.as_deref(),
    );
    let res = cmd.output().expect("spawn njc build non-strict");
    assert_eq!(res.status.code(), Some(1));
    assert!(res.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(
        stderr.contains("NJC-0200"),
        "expected NJC-0200 for missing strict directive, got:\n{stderr}"
    );
    assert!(
        !non_strict_out.exists(),
        "output must not be created on strict-mode error"
    );

    // 3. Unsupported JS -> exit 1, NJC-0300, no output created.
    ws.write_file("unsupported.js", b"\"use strict\"; let x = 1;\n")
        .unwrap();
    let unsupported_out = ws.artifact_path("out/unsupported");
    let mut cmd = njc_command(ws.path());
    cmd.args(["build", "unsupported.js", "-o", "out/unsupported"]);
    add_runtime_flags(
        &mut cmd,
        &runtime.archive_path,
        runtime.profiler_path.as_deref(),
    );
    let res = cmd.output().expect("spawn njc build unsupported");
    assert_eq!(res.status.code(), Some(1));
    assert!(res.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(
        stderr.contains("NJC-0300"),
        "expected NJC-0300 for unsupported JS, got:\n{stderr}"
    );
    assert!(
        !unsupported_out.exists(),
        "output must not be created on unsupported syntax error"
    );

    // 4. Missing source file -> exit 1, no output created.
    let missing_out = ws.artifact_path("out/missing");
    let mut cmd = njc_command(ws.path());
    cmd.args(["build", "missing.js", "-o", "out/missing"]);
    add_runtime_flags(
        &mut cmd,
        &runtime.archive_path,
        runtime.profiler_path.as_deref(),
    );
    let res = cmd.output().expect("spawn njc build missing source");
    assert_eq!(res.status.code(), Some(1));
    assert!(res.stdout.is_empty());
    assert!(
        !res.stderr.is_empty(),
        "expected diagnostic on stderr for missing source file"
    );
    assert!(
        !missing_out.exists(),
        "output must not be created for missing source file"
    );

    // 5. Invalid njc.toml -> exit 2.
    let bad_cfg_ws = TestWorkspace::new("cli-e2e-bad-config").unwrap();
    bad_cfg_ws.write_file("njc.toml", b"[unknown]\n").unwrap();
    let mut cmd = njc_command(bad_cfg_ws.path());
    cmd.arg("build");
    add_runtime_flags(
        &mut cmd,
        &runtime.archive_path,
        runtime.profiler_path.as_deref(),
    );
    let res = cmd.output().expect("spawn njc build invalid njc.toml");
    assert_eq!(res.status.code(), Some(2));
    assert!(res.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(
        stderr.contains("unknown"),
        "expected unknown section error for invalid njc.toml, got:\n{stderr}"
    );

    // 6. Failed rebuild after previous successful build removes stale output binary
    //    while preserving unrelated files and source files (GOAL.md §6).
    let rebuild_ws = TestWorkspace::new("cli-e2e-stale-rebuild").unwrap();
    let launch_ws = TestWorkspace::new("cli-e2e-stale-launch").unwrap();
    let src_path = rebuild_ws
        .write_file("main.js", PRIMARY_SOURCE.as_bytes())
        .unwrap();
    let keep_path = rebuild_ws
        .write_file("out/keep.txt", b"preserve unrelated artifact\n")
        .unwrap();

    let mut cmd = njc_command(rebuild_ws.path());
    cmd.args(["build", "main.js", "-o", "out/main"]);
    add_runtime_flags(
        &mut cmd,
        &runtime.archive_path,
        runtime.profiler_path.as_deref(),
    );
    let first_build = cmd.output().expect("initial successful njc build");
    assert_build_succeeded(&first_build, "initial-rebuild");

    let stale_out = rebuild_ws.artifact_path("out/main");
    assert!(stale_out.is_file(), "initial build must create out/main");
    let copied_initial = launch_ws.artifact_path("initial-main");
    fs::hard_link(&stale_out, &copied_initial).unwrap();
    let (term, stdout, stderr) = run_clean_executable(&launch_ws, &copied_initial, "initial-main");
    assert_eq!(term, Termination::Exited(0));
    assert_eq!(stdout, "42\n");
    assert!(stderr.is_empty());
    export_native_coverage(&launch_ws, &[("initial-main", copied_initial)], "stale");

    // Break the source file and rebuild to the same output path.
    let broken_source = "\"use strict\";\nlet x = 1;\n";
    fs::write(&src_path, broken_source).expect("overwrite main.js with unsupported syntax");

    let mut cmd = njc_command(rebuild_ws.path());
    cmd.args(["build", "main.js", "-o", "out/main"]);
    add_runtime_flags(
        &mut cmd,
        &runtime.archive_path,
        runtime.profiler_path.as_deref(),
    );
    let failed_rebuild = cmd.output().expect("failed njc rebuild");
    assert_eq!(failed_rebuild.status.code(), Some(1));
    assert!(failed_rebuild.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&failed_rebuild.stderr).contains("NJC-0300"),
        "expected NJC-0300 on failed rebuild, got:\n{}",
        String::from_utf8_lossy(&failed_rebuild.stderr)
    );

    assert!(
        !stale_out.exists(),
        "stale output binary must be removed after failed rebuild"
    );
    assert_eq!(
        fs::read_to_string(&src_path).expect("source file must remain intact"),
        broken_source
    );
    assert_eq!(
        fs::read_to_string(&keep_path).expect("unrelated file must remain intact"),
        "preserve unrelated artifact\n"
    );

    let remaining_out_entries: Vec<String> = fs::read_dir(rebuild_ws.artifact_path("out"))
        .expect("read out directory")
        .map(|entry| {
            entry
                .expect("out dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        remaining_out_entries,
        vec!["keep.txt".to_owned()],
        "no stale binary or temporary staging files should remain in out/"
    );
}

#[test]
fn concurrent_builds_and_paths_with_spaces_succeed_independently() {
    let build_ws = Arc::new(TestWorkspace::new("cli-e2e-concurrent-spaces").unwrap());
    let launch_ws = TestWorkspace::new("cli-e2e-concurrent-launch").unwrap();
    let runtime = runtime_archive(false);

    let cases = [
        (
            "job1",
            "dir with spaces 1/my app.js",
            "dir with spaces 1/out dir/my bin",
            "\"use strict\";\nconsole.log(10);\n",
            "10\n",
        ),
        (
            "job2",
            "dir with spaces 2/my app.js",
            "dir with spaces 2/out dir/my bin",
            "\"use strict\";\nconsole.log(20);\n",
            "20\n",
        ),
        (
            "job3",
            "dir with spaces 3/my app.js",
            "dir with spaces 3/out dir/my bin",
            "\"use strict\";\nconsole.log(30);\n",
            "30\n",
        ),
    ];

    for &(_, src_rel, _, source, _) in &cases {
        build_ws
            .write_file(src_rel, source.as_bytes())
            .expect("write spaced JS source");
    }

    let barrier = Arc::new(Barrier::new(cases.len()));
    let mut handles = Vec::with_capacity(cases.len());

    for &(tag, src_rel, out_rel, _, expected_stdout) in &cases {
        let ws = Arc::clone(&build_ws);
        let start_gate = Arc::clone(&barrier);
        let archive_path = runtime.archive_path.clone();
        let profiler_path = runtime.profiler_path.clone();

        handles.push(thread::spawn(move || {
            start_gate.wait();
            let mut cmd = njc_command(ws.path());
            cmd.args(["build", src_rel, "-o", out_rel]);
            add_runtime_flags(&mut cmd, &archive_path, profiler_path.as_deref());
            let output = cmd.output().expect("spawn concurrent njc build");
            assert_build_succeeded(&output, tag);
            let built_path = ws.artifact_path(out_rel);
            assert!(
                built_path.is_file(),
                "expected built binary at {}",
                built_path.display()
            );
            (tag, built_path, expected_stdout)
        }));
    }

    let mut launched: Vec<(&str, PathBuf, &str)> = Vec::with_capacity(cases.len());
    for handle in handles {
        let (tag, built_path, expected_stdout) =
            handle.join().expect("concurrent build thread panicked");
        let standalone = launch_ws.artifact_path(&format!("launch dir/{tag} bin"));
        fs::create_dir_all(standalone.parent().unwrap()).expect("create spaced launch dir");
        fs::hard_link(&built_path, &standalone).expect("link spaced binary to launch dir");
        launched.push((tag, standalone, expected_stdout));
    }

    let build_dir = build_ws.path().to_owned();
    drop(build_ws);
    assert!(
        !build_dir.exists(),
        "concurrent build workspace must be deleted before execution"
    );

    let mut coverage_exes: Vec<(&str, PathBuf)> = Vec::with_capacity(launched.len());
    for (tag, exe_path, expected_stdout) in launched {
        verify_elf_artifact(
            &exe_path,
            &["main", RUNTIME_INIT_SYMBOL, RUNTIME_CONSOLE_LOG_SYMBOL],
        );
        let (termination, stdout, stderr) = run_clean_executable(&launch_ws, &exe_path, tag);
        assert_eq!(
            termination,
            Termination::Exited(0),
            "concurrent spaced executable {tag} failed: stderr={stderr:?}"
        );
        assert!(stderr.is_empty(), "unexpected stderr for {tag}: {stderr:?}");
        assert_eq!(
            stdout, expected_stdout,
            "unexpected stdout for concurrent spaced executable {tag}"
        );
        coverage_exes.push((tag, exe_path));
    }

    export_native_coverage(&launch_ws, &coverage_exes, "concurrent");
}
