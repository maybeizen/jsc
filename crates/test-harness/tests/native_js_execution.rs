//! End-to-end NativeJS (`njc`) JavaScript-to-native ELF64 execution and
//! differential verification tests against pinned Node.js `v26.13.1`.
//!
//! Exercises the complete production pipeline (`njc-frontend` -> `njc-semantics`
//! -> `njc-lowering` -> `njc-codegen` -> system linker + `libnjc_runtime.a`) in
//! both `OptLevel::Debug` and `OptLevel::Release`, deletes all build/archive
//! inputs before execution, verifies ELF64 PIE artifact invariants, and runs
//! every standalone native executable in `EnvMode::Clean`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use inkwell::context::Context;
use njc_codegen::{
    LinkConfig, OptLevel, RuntimeArchive, TargetConfig, compile_module_to_object,
    create_target_machine, link_runtime_executable, lower_ir_to_module,
};
use njc_diagnostics::{SourceFile, SourceId};
use njc_frontend::parse_and_validate;
use njc_ir::{
    BinaryArithOp, BlockId, HostOp, Instruction, IrFunction, IrProgram, Terminator, ValueCategory,
    format_program,
};
use njc_lowering::lower_program;
use njc_runtime_abi::{
    RUNTIME_ABI_MARKER_SYMBOL, RUNTIME_CONSOLE_LOG_SYMBOL, RUNTIME_INIT_SYMBOL,
    RUNTIME_NUMBER_EXP_SYMBOL,
};
use njc_semantics::analyze;
use njc_test_harness::{
    artifacts::inspect_native_executable,
    oracle::{NodeOracle, NodeVersion},
    runner::{ExecConfig, Termination, run_executable},
    workspace::TestWorkspace,
};
use oxc_allocator::Allocator;

const TARGET: &str = "x86_64-unknown-linux-gnu";
const NIGHTLY: &str = include_str!("../../../scripts/coverage-nightly.pin");
const PROFILE_PATTERN: &str = "LLVM_PROFILE_FILE";
const PINNED_NODE_VERSION: NodeVersion = NodeVersion {
    major: 26,
    minor: 13,
    patch: 1,
};

const WEEK2_TARGET_SOURCE: &str = "\"use strict\";\nconsole.log(20 + 22);\n";

const DIFFERENTIAL_CASES: &[(&str, &str)] = &[
    ("week2_target_42", WEEK2_TARGET_SOURCE),
    (
        "precedence_and_rem",
        "\"use strict\";\nconsole.log((1 + 2) * (10 - 4) / 3 % 5);\n",
    ),
    (
        "ieee754_0_1_plus_0_2",
        "\"use strict\";\nconsole.log(0.1 + 0.2);\n",
    ),
    (
        "infinities_and_nan",
        "\"use strict\";\nconsole.log(1 / 0, (0 - 1) / 0, 0 / 0);\n",
    ),
    (
        "negative_zero",
        "\"use strict\";\nconsole.log((0 - 1) * 0);\n",
    ),
    (
        "exponentiation_edge_cases",
        "\"use strict\";\nconsole.log(2 ** 10, (0 / 0) ** 0, 1 ** (1 / 0), (0 - 1) ** (1 / 0));\n",
    ),
    (
        "scientific_notation_boundaries",
        "\"use strict\";\nconsole.log(1e20, 1e21, 1e-6, 1e-7);\n",
    ),
    (
        "zero_multi_arg_and_ordering",
        "\"use strict\";\nconsole.log();\nconsole.log(1, 2, 3);\n",
    ),
];

const DIRECT_IR_EXPECTED_STDOUT: &str =
    "0 2.2250738585072014e-308 5e-324 1.7976931348623157e+308 Infinity -Infinity NaN\n";

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout).expect("command stdout")
}

fn tool(program: &str) -> Command {
    let mut command = Command::new(program);
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    if cfg!(coverage_nightly) {
        command.env("RUSTUP_TOOLCHAIN", NIGHTLY.trim());
    }
    command
}

fn find_library(directory: &Path, prefix: &str) -> PathBuf {
    let libraries = fs::read_dir(directory)
        .expect("library directory")
        .map(|entry| entry.expect("library directory entry").path())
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
        "exact archive selection in {directory:?}: {libraries:?}"
    );
    libraries.into_iter().next().unwrap()
}

fn build_runtime_archive(workspace: &TestWorkspace, profile: &str) -> RuntimeArchive {
    let target_dir = workspace.artifact_path("cargo-runtime-target");
    let mut rustflags = "-C relocation-model=pic -C panic=unwind".to_owned();
    let instrumented = cfg!(coverage);
    if instrumented {
        rustflags.push_str(" -C instrument-coverage");
    }
    if cfg!(coverage_nightly) {
        rustflags.push_str(" -Z coverage-options=branch");
    }
    success(
        tool(env!("CARGO"))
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
            .expect("build isolated runtime archive"),
    );

    let runtime = target_dir
        .join(TARGET)
        .join(if profile == "dev" { "debug" } else { profile })
        .join("libnjc_runtime.a");

    if instrumented {
        let sysroot = success(tool("rustc").args(["--print", "sysroot"]).output().unwrap());
        let rust_target = Path::new(sysroot.trim()).join("lib/rustlib").join(TARGET);
        let profiler = find_library(&rust_target.join("lib"), "libprofiler_builtins-");
        RuntimeArchive::instrumented(runtime, profiler)
    } else {
        RuntimeArchive::new(runtime)
    }
}

fn compile_js_source_to_ir(name: &str, source_text: &str) -> IrProgram {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(SourceId::new(0), format!("{name}.js"), source_text);
    let parsed = parse_and_validate(&allocator, &source)
        .unwrap_or_else(|diags| panic!("frontend failed for {name}: {diags:?}"));
    let semantic =
        analyze(&parsed).unwrap_or_else(|diags| panic!("semantics failed for {name}: {diags:?}"));
    lower_program(&semantic).unwrap_or_else(|diags| panic!("lowering failed for {name}: {diags:?}"))
}

fn compile_ir_to_executable(
    build: &TestWorkspace,
    launch: &TestWorkspace,
    archive: &RuntimeArchive,
    opt: OptLevel,
    name: &str,
    program: &IrProgram,
) -> PathBuf {
    let context = Context::create();
    let target_config = TargetConfig::new(TARGET, opt).expect("approved target");
    let target_machine = create_target_machine(&target_config).expect("target machine");
    let module = lower_ir_to_module(&context, program, &target_config, &target_machine)
        .unwrap_or_else(|err| panic!("LLVM lowering failed for {name}: {err}"));

    let object_path = build.artifact_path(&format!("{name}.o"));
    compile_module_to_object(&module, &target_machine, opt, &object_path)
        .unwrap_or_else(|err| panic!("object emission failed for {name}: {err}"));

    let linked_path = build.artifact_path(&format!("{name}.linked"));
    let link_config = LinkConfig::with_clang(vec![object_path], linked_path.clone());
    link_runtime_executable(&link_config, archive)
        .unwrap_or_else(|err| panic!("native link failed for {name}: {err}"));

    let standalone_path = launch.artifact_path(name);
    fs::rename(&linked_path, &standalone_path).expect("move standalone executable");
    standalone_path
}

fn build_direct_ir_edge_case_program() -> IrProgram {
    let mut func = IrFunction::new("@main");
    let edge_values = [
        -0.0_f64,
        f64::MIN_POSITIVE,
        5e-324_f64,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    let mut args = Vec::with_capacity(edge_values.len());
    for value in edge_values {
        let id = func.alloc_value(ValueCategory::Number);
        func.push_inst(
            BlockId::ENTRY,
            Instruction::NumberConst {
                result: id,
                value,
                span: None,
            },
        );
        args.push(id);
    }
    func.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: None,
            op: HostOp::ConsoleLog,
            args,
            span: None,
        },
    );
    func.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );
    IrProgram::new(SourceId::new(0), func)
}

fn verify_artifact(exe_path: &Path, expected_symbols: &[&str]) {
    let report = inspect_native_executable(exe_path, expected_symbols).unwrap_or_else(|err| {
        panic!(
            "artifact inspection failed for {}: {err}",
            exe_path.display()
        )
    });
    assert_eq!(report.interpreter, "/lib64/ld-linux-x86-64.so.2");
    assert!(
        report.nm_output.contains(RUNTIME_ABI_MARKER_SYMBOL),
        "expected ABI marker symbol `{RUNTIME_ABI_MARKER_SYMBOL}` in nm output"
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

fn run_standalone(
    launch: &TestWorkspace,
    exe_path: &Path,
    tag: &str,
) -> (Termination, String, String) {
    let mut config = ExecConfig::clean(exe_path);
    config.cwd = Some(launch.path().to_owned());
    if cfg!(coverage) {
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
            maps.join(format!("native_js_execution-{pid:x}-{variant}-{name}")),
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

fn run_end_to_end_suite(profile: &str, opt: OptLevel) {
    let oracle = NodeOracle::system_default(Some(PINNED_NODE_VERSION));
    let actual_node = oracle
        .verify_version()
        .expect("pinned Node.js v26.13.1 oracle must be available");
    assert_eq!(actual_node, PINNED_NODE_VERSION);

    let build = TestWorkspace::new(&format!("native-js-build-{profile}")).unwrap();
    let launch = TestWorkspace::new(&format!("native-js-launch-{profile}")).unwrap();
    let archive = build_runtime_archive(&build, profile);

    let mut compiled_cases: Vec<(&str, &str, PathBuf)> =
        Vec::with_capacity(DIFFERENTIAL_CASES.len());

    for &(name, source) in DIFFERENTIAL_CASES {
        let ir_program = compile_js_source_to_ir(name, source);
        if name == "week2_target_42" {
            let formatted_ir = format_program(&ir_program);
            assert!(
                formatted_ir.contains("add.f64"),
                "Week 2 target IR must preserve `add.f64` without constant folding:\n{formatted_ir}"
            );
            assert!(
                ir_program.entry.blocks[0].instructions.iter().any(|inst| {
                    matches!(
                        inst,
                        Instruction::NumberBinary {
                            op: BinaryArithOp::Add,
                            ..
                        }
                    )
                }),
                "Week 2 target IR must contain a NumberBinary(Add) instruction"
            );
        }
        let exe_path = compile_ir_to_executable(&build, &launch, &archive, opt, name, &ir_program);
        compiled_cases.push((name, source, exe_path));
    }

    let direct_ir_program = build_direct_ir_edge_case_program();
    let direct_ir_exe = compile_ir_to_executable(
        &build,
        &launch,
        &archive,
        opt,
        "direct_ir_edge_cases",
        &direct_ir_program,
    );

    // Delete the entire build/archive workspace before inspecting or executing
    // any standalone native binary.
    let build_path = build.path().to_owned();
    drop(build);
    assert!(
        !build_path.exists(),
        "build directory and runtime archive must be deleted before execution"
    );

    for (name, source, exe_path) in &compiled_cases {
        if *name == "week2_target_42" {
            verify_artifact(
                exe_path,
                &["main", RUNTIME_INIT_SYMBOL, RUNTIME_CONSOLE_LOG_SYMBOL],
            );
        } else if *name == "exponentiation_edge_cases" {
            verify_artifact(
                exe_path,
                &[
                    "main",
                    RUNTIME_INIT_SYMBOL,
                    RUNTIME_CONSOLE_LOG_SYMBOL,
                    RUNTIME_NUMBER_EXP_SYMBOL,
                ],
            );
        }

        let (termination, stdout, stderr) = run_standalone(&launch, exe_path, name);
        assert_eq!(
            termination,
            Termination::Exited(0),
            "native execution failed for {name} ({profile}): stderr={stderr:?}"
        );
        assert!(
            stderr.is_empty(),
            "unexpected native stderr for {name} ({profile}): {stderr:?}"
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
            "native stdout diverged from Node.js {PINNED_NODE_VERSION} for {name} ({profile})"
        );

        if *name == "week2_target_42" {
            assert_eq!(stdout, "42\n");
        } else if *name == "negative_zero" {
            assert_eq!(stdout, "0\n");
        }
    }

    verify_artifact(
        &direct_ir_exe,
        &["main", RUNTIME_INIT_SYMBOL, RUNTIME_CONSOLE_LOG_SYMBOL],
    );
    let (ir_termination, ir_stdout, ir_stderr) =
        run_standalone(&launch, &direct_ir_exe, "direct_ir_edge_cases");
    assert_eq!(
        ir_termination,
        Termination::Exited(0),
        "direct IR native execution failed ({profile}): stderr={ir_stderr:?}"
    );
    assert!(
        ir_stderr.is_empty(),
        "unexpected direct IR native stderr ({profile}): {ir_stderr:?}"
    );
    assert_eq!(
        ir_stdout, DIRECT_IR_EXPECTED_STDOUT,
        "direct IR edge-case stdout mismatch ({profile})"
    );

    let mut coverage_exes: Vec<(&str, PathBuf)> = compiled_cases
        .into_iter()
        .map(|(name, _, path)| (name, path))
        .collect();
    coverage_exes.push(("direct_ir_edge_cases", direct_ir_exe));
    export_native_coverage(&launch, &coverage_exes, profile);
}

#[test]
fn debug_native_js_execution_and_differential_suite() {
    run_end_to_end_suite("dev", OptLevel::Debug);
}

#[test]
fn release_native_js_execution_and_differential_suite() {
    run_end_to_end_suite("release", OptLevel::Release);
}
