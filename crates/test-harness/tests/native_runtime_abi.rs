//! End-to-end x86-64 SysV ABI tests using real Rust archives and generated ELF.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use inkwell::context::Context;
use inkwell::memory_buffer::MemoryBuffer;
use njc_codegen::{
    CodegenError, LinkConfig, OptLevel, RuntimeArchive, TargetConfig, compile_module_to_object,
    create_target_machine, link_runtime_executable,
};
use njc_runtime_abi::{
    COMPLETION_FATAL_INTERNAL, COMPLETION_FATAL_UNSUPPORTED, COMPLETION_NORMAL, COMPLETION_THROW,
    JsValue, RUNTIME_ABI_MARKER_SYMBOL, RUNTIME_ABI_VERSION, RUNTIME_INIT_SYMBOL, TAG_BOOLEAN,
    TAG_EMPTY, TAG_NULL, TAG_NUMBER, TAG_UNDEFINED,
};
use njc_test_harness::{
    artifacts::inspect_native_executable,
    runner::{ExecConfig, Termination, run_executable},
    workspace::TestWorkspace,
};

const TARGET: &str = "x86_64-unknown-linux-gnu";
const NIGHTLY: &str = include_str!("../../../scripts/coverage-nightly.pin");
const PROFILE_PATTERN: &str = "LLVM_PROFILE_FILE";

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

struct ArchiveBuild {
    archive: RuntimeArchive,
    probe: PathBuf,
    llvm_tools: Option<PathBuf>,
}

fn build_archive(workspace: &TestWorkspace, profile: &str) -> ArchiveBuild {
    let target_dir = workspace.artifact_path("Cargo target with spaces");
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
    let directory = target_dir
        .join(TARGET)
        .join(if profile == "dev" { "debug" } else { profile });
    let runtime = directory.join("libnjc_runtime.a");
    let runtime_dependencies = cargo_build_output(&directory, "njc-runtime");
    let abi_dependencies = cargo_build_output(&directory, "njc-runtime-abi");
    let rlib = find_library(&runtime_dependencies, "libnjc_runtime-");
    let abi = find_library(&abi_dependencies, "libnjc_runtime_abi-");
    let probe = workspace.artifact_path("ABI probe.o");
    success(
        tool("rustc")
            .args([
                "--edition=2024",
                "--crate-type=lib",
                "--emit=obj",
                "--target",
                TARGET,
                "-Cpanic=unwind",
                "-Crelocation-model=pic",
                "-Ccodegen-units=1",
            ])
            .args(if profile == "dev" {
                ["-Copt-level=0"]
            } else {
                ["-Copt-level=3"]
            })
            .arg("--extern")
            .arg(path_flag("njc_runtime=", &metadata_path(rlib)))
            .arg("--extern")
            .arg(path_flag("njc_runtime_abi=", &metadata_path(abi)))
            .arg("-L")
            .arg(path_flag("dependency=", &abi_dependencies))
            .arg("-L")
            .arg(path_flag("dependency=", &runtime_dependencies))
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime_abi_probe.rs"))
            .arg("-o")
            .arg(&probe)
            .output()
            .expect("build test-only ABI probe object"),
    );

    let (archive, llvm_tools) = if instrumented {
        let sysroot = success(tool("rustc").args(["--print", "sysroot"]).output().unwrap());
        let rust_target = Path::new(sysroot.trim()).join("lib/rustlib").join(TARGET);
        let profiler = find_library(&rust_target.join("lib"), "libprofiler_builtins-");
        (
            RuntimeArchive::instrumented(runtime, profiler),
            Some(rust_target.join("bin")),
        )
    } else {
        (RuntimeArchive::new(runtime), None)
    };
    ArchiveBuild {
        archive,
        probe,
        llvm_tools,
    }
}

fn path_flag(prefix: &str, path: &Path) -> OsString {
    let mut flag = OsString::from(prefix);
    flag.push(path);
    flag
}

fn metadata_path(rlib: PathBuf) -> PathBuf {
    let metadata = rlib.with_extension("rmeta");
    if metadata.exists() { metadata } else { rlib }
}

fn cargo_build_output(profile: &Path, package: &str) -> PathBuf {
    let package_build = profile.join("build").join(package);
    let outputs = fs::read_dir(package_build)
        .expect("Cargo package build directory")
        .map(|entry| entry.unwrap().path().join("out"))
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    assert_eq!(
        outputs.len(),
        1,
        "fresh Cargo target has one build output per package"
    );
    outputs.into_iter().next().unwrap()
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

fn native_module() -> String {
    let mut ir = format!(
        r#"
%Value = type {{ i64, i64 }}
declare i32 @{RUNTIME_INIT_SYMBOL}(i32)
declare i64 @njc_probe_scalar(ptr, i64, double)
declare %Value @njc_probe_pair(ptr, %Value, %Value, i32)
declare i32 @njc_probe_status(ptr, %Value, %Value, ptr, i32)
declare i32 @njc_probe_panic()
define internal i32 @checked(i32 %status) {{
  %known = icmp ule i32 %status, {COMPLETION_FATAL_INTERNAL}
  %result = select i1 %known, i32 %status, i32 {COMPLETION_FATAL_INTERNAL}
  ret i32 %result
}}
define i32 @main(i32 %argc, ptr %argv) {{
  %mismatch = icmp eq i32 %argc, 2
  %version = select i1 %mismatch, i32 {}, i32 {RUNTIME_ABI_VERSION}
  %init = call i32 @{RUNTIME_INIT_SYMBOL}(i32 %version)
  %good = icmp eq i32 %init, {COMPLETION_NORMAL}
  br i1 %good, label %dispatch, label %exit
exit:
  %init_status = call i32 @checked(i32 %init)
  ret i32 %init_status
dispatch:
  switch i32 %argc, label %verify [i32 3, label %panic i32 4, label %invalid]
panic:
  %panic_status = call i32 @njc_probe_panic()
  %fatal = call i32 @checked(i32 %panic_status)
  ret i32 %fatal
invalid:
  %bad_status = call i32 @njc_probe_status(ptr null, %Value zeroinitializer, %Value zeroinitializer, ptr null, i32 99)
  %mapped = call i32 @checked(i32 %bad_status)
  ret i32 %mapped
verify:
  %out = alloca %Value, align 8
  %scalar = call i64 @njc_probe_scalar(ptr null, i64 123, double 2.500000e+00)
  %scalar_ok = icmp eq i64 %scalar, {}
"#,
        RUNTIME_ABI_VERSION + 1,
        123_u64 ^ 2.5_f64.to_bits()
    );

    let samples = [
        JsValue {
            tag: TAG_UNDEFINED,
            payload: 0,
        },
        JsValue {
            tag: TAG_NULL,
            payload: 0,
        },
        JsValue {
            tag: TAG_EMPTY,
            payload: 0,
        },
        JsValue {
            tag: TAG_BOOLEAN,
            payload: 0,
        },
        JsValue {
            tag: TAG_BOOLEAN,
            payload: 1,
        },
        JsValue {
            tag: TAG_NUMBER,
            payload: 0,
        },
        JsValue {
            tag: TAG_NUMBER,
            payload: (-0.0_f64).to_bits(),
        },
        JsValue {
            tag: TAG_NUMBER,
            payload: 2.5_f64.to_bits(),
        },
        JsValue {
            tag: TAG_NUMBER,
            payload: f64::INFINITY.to_bits(),
        },
        JsValue {
            tag: TAG_NUMBER,
            payload: f64::NEG_INFINITY.to_bits(),
        },
        JsValue {
            tag: TAG_NUMBER,
            payload: 0x7ff8_1234_5678_9abc,
        },
        JsValue {
            tag: TAG_NUMBER,
            payload: 0xfff0_0000_0000_0012,
        },
        JsValue {
            tag: 127,
            payload: 0xabcdef,
        },
    ];
    let mut previous = "%scalar_ok".to_owned();
    for (index, value) in samples.into_iter().enumerate() {
        let JsValue { tag, payload } = value;
        let select = index % 2;
        let target = format!("%Value {{ i64 {tag}, i64 {payload} }}");
        let other = "%Value { i64 255, i64 2147483651 }";
        let (left, right) = if select == 0 {
            (target.as_str(), other)
        } else {
            (other, target.as_str())
        };
        writeln!(
            ir,
            "  %pair{index} = call %Value @njc_probe_pair(ptr %out, {left}, {right}, i32 {select})"
        )
        .unwrap();
        writeln!(ir, "  %tag{index} = extractvalue %Value %pair{index}, 0").unwrap();
        writeln!(
            ir,
            "  %payload{index} = extractvalue %Value %pair{index}, 1"
        )
        .unwrap();
        writeln!(ir, "  %tag_ok{index} = icmp eq i64 %tag{index}, {tag}").unwrap();
        writeln!(
            ir,
            "  %bits_ok{index} = icmp eq i64 %payload{index}, {payload}"
        )
        .unwrap();
        writeln!(
            ir,
            "  %pair_ok{index} = and i1 %tag_ok{index}, %bits_ok{index}"
        )
        .unwrap();
        writeln!(ir, "  %all{index} = and i1 {previous}, %pair_ok{index}").unwrap();
        previous = format!("%all{index}");
    }

    for (status, expected_tag, expected_payload) in [
        (COMPLETION_NORMAL, TAG_BOOLEAN, 1),
        (COMPLETION_THROW, TAG_NUMBER, 0x7ff8_1234_5678_9abc_u64),
        (COMPLETION_FATAL_UNSUPPORTED, TAG_EMPTY, 0),
        (COMPLETION_FATAL_INTERNAL, TAG_EMPTY, 0),
    ] {
        writeln!(
            ir,
            "  store %Value {{ i64 {TAG_EMPTY}, i64 0 }}, ptr %out, align 8"
        )
        .unwrap();
        writeln!(ir, "  %status{status} = call i32 @njc_probe_status(ptr %out, %Value {{ i64 {TAG_BOOLEAN}, i64 1 }}, %Value {{ i64 {TAG_NUMBER}, i64 9221140253039434428 }}, ptr %out, i32 {status})").unwrap();
        writeln!(
            ir,
            "  %checked{status} = call i32 @checked(i32 %status{status})"
        )
        .unwrap();
        writeln!(
            ir,
            "  %status_ok{status} = icmp eq i32 %checked{status}, {status}"
        )
        .unwrap();
        writeln!(ir, "  %value{status} = load %Value, ptr %out, align 8").unwrap();
        writeln!(
            ir,
            "  %out_tag{status} = extractvalue %Value %value{status}, 0"
        )
        .unwrap();
        writeln!(
            ir,
            "  %out_payload{status} = extractvalue %Value %value{status}, 1"
        )
        .unwrap();
        writeln!(
            ir,
            "  %out_tag_ok{status} = icmp eq i64 %out_tag{status}, {expected_tag}"
        )
        .unwrap();
        writeln!(
            ir,
            "  %out_payload_ok{status} = icmp eq i64 %out_payload{status}, {expected_payload}"
        )
        .unwrap();
        writeln!(
            ir,
            "  %out_ok{status} = and i1 %out_tag_ok{status}, %out_payload_ok{status}"
        )
        .unwrap();
        writeln!(
            ir,
            "  %complete{status} = and i1 %status_ok{status}, %out_ok{status}"
        )
        .unwrap();
        writeln!(
            ir,
            "  %passed{status} = and i1 {previous}, %complete{status}"
        )
        .unwrap();
        previous = format!("%passed{status}");
    }
    writeln!(
        ir,
        "  %code = select i1 {previous}, i32 0, i32 77\n  ret i32 %code\n}}"
    )
    .unwrap();
    ir
}

fn emit(workspace: &TestWorkspace, opt: OptLevel, ir: &str) -> PathBuf {
    let context = Context::create();
    let buffer = MemoryBuffer::create_from_memory_range_copy(ir.as_bytes(), "day8");
    let module = context
        .create_module_from_ir(buffer)
        .expect("parse test LLVM IR");
    let config = TargetConfig::new(TARGET, opt).expect("approved target");
    let machine = create_target_machine(&config).expect("target machine");
    let object = workspace.artifact_path("generated object.o");
    compile_module_to_object(&module, &machine, opt, &object).expect("emit native object");
    object
}

fn archive_failures(workspace: &TestWorkspace, config: &LinkConfig) {
    let missing = workspace.artifact_path("missing archive.a");
    let invalid = workspace
        .write_file("invalid archive.a", b"not an archive")
        .unwrap();
    let wrong = workspace.artifact_path("archive without ABI marker.a");
    success(
        Command::new("ar")
            .arg("rcs")
            .arg(&wrong)
            .arg(&config.object_paths[1])
            .output()
            .unwrap(),
    );
    for path in [missing, invalid] {
        fs::write(&config.output_path, "stale executable").unwrap();
        let error =
            link_runtime_executable(config, &RuntimeArchive::new(path.clone())).unwrap_err();
        assert!(
            matches!(error, CodegenError::InvalidRuntimeArchive { path: ref archive, .. } if archive == &path)
        );
        assert!(error.to_string().contains(path.to_str().unwrap()));
        assert!(std::error::Error::source(&error).is_some());
        assert!(!config.output_path.exists());
    }
    fs::write(&config.output_path, "stale executable").unwrap();
    let error = link_runtime_executable(config, &RuntimeArchive::new(wrong)).unwrap_err();
    assert!(
        matches!(error, CodegenError::LinkerFailed { ref stderr, .. } if stderr.contains(RUNTIME_ABI_MARKER_SYMBOL)),
        "{error}"
    );
    assert!(!config.output_path.exists());

    let source = workspace
        .write_file(
            "wrong architecture.c",
            format!("const unsigned char {RUNTIME_ABI_MARKER_SYMBOL} = 0;\n").as_bytes(),
        )
        .unwrap();
    let other_object = workspace.artifact_path("wrong architecture.o");
    let other_archive = workspace.artifact_path("wrong architecture.a");
    success(
        Command::new("clang")
            .args(["--target=aarch64-unknown-linux-gnu", "-c"])
            .arg(source)
            .arg("-o")
            .arg(&other_object)
            .output()
            .unwrap(),
    );
    success(
        Command::new("ar")
            .arg("rcs")
            .arg(&other_archive)
            .arg(other_object)
            .output()
            .unwrap(),
    );
    let error = link_runtime_executable(config, &RuntimeArchive::new(other_archive)).unwrap_err();
    assert!(
        matches!(error, CodegenError::LinkerFailed { ref stderr, .. } if stderr.contains("wrong architecture.a")),
        "{error}"
    );
    assert!(!config.output_path.exists());
}

fn verify_profiles(
    tools: &Path,
    executable: &Path,
    profiles: &TestWorkspace,
    coverage_pattern: &str,
    index: u32,
) {
    let raw = fs::read_dir(profiles.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "profraw"))
        .collect::<Vec<_>>();
    assert_eq!(raw.len(), 4, "four distinct process profiles");
    let merged = profiles.artifact_path("runtime.profdata");
    success(
        Command::new(tools.join("llvm-profdata"))
            .args(["merge", "-sparse"])
            .args(&raw)
            .arg("-o")
            .arg(&merged)
            .output()
            .unwrap(),
    );
    let counts = success(
        Command::new(tools.join("llvm-profdata"))
            .args(["show", "--all-functions", "--counts"])
            .arg(&merged)
            .output()
            .unwrap(),
    );
    let start = counts
        .find("  njc_rt_init:")
        .expect("native startup is attributed to runtime source");
    assert!(
        counts[start..]
            .lines()
            .take(6)
            .any(|line| line.contains("Function count: 4"))
    );
    let export = success(
        Command::new(tools.join("llvm-cov"))
            .arg("export")
            .arg(executable)
            .arg(path_flag("-instr-profile=", &merged))
            .arg("--summary-only")
            .output()
            .unwrap(),
    );
    assert!(export.contains("/crates/runtime/src/lib.rs"));
    let destination = Path::new(coverage_pattern).parent().unwrap();
    let maps = destination.join("debug/njc-native-coverage");
    fs::create_dir_all(&maps).unwrap();
    fs::copy(
        executable,
        maps.join(format!(
            "native_runtime_abi-{:x}{index:x}",
            std::process::id()
        )),
    )
    .unwrap();
    for profile in raw {
        fs::copy(&profile, destination.join(profile.file_name().unwrap())).unwrap();
    }
}

fn run_variant(profile: &str, opt: OptLevel, index: u32) {
    let build = TestWorkspace::new("runtime-abi-build").unwrap();
    let ArchiveBuild {
        archive,
        probe,
        llvm_tools,
    } = build_archive(&build, profile);
    let object = emit(&build, opt, &native_module());
    let exe = build.artifact_path("linked ABI program");
    let config = LinkConfig::with_clang(vec![object, probe], exe.clone());
    archive_failures(&build, &config);
    link_runtime_executable(&config, &archive).expect("link Rust runtime");
    let first_link = fs::read(&exe).unwrap();
    link_runtime_executable(&config, &archive).expect("repeat native link");
    assert_eq!(
        fs::read(&exe).unwrap(),
        first_link,
        "same inputs produce identical ELF bytes"
    );
    let report =
        inspect_native_executable(&exe, &[RUNTIME_INIT_SYMBOL, "njc_probe_pair", "main"]).unwrap();
    assert!(report.nm_output.contains(RUNTIME_ABI_MARKER_SYMBOL));
    assert!(
        report
            .needed_libraries
            .iter()
            .any(|name| name == "libc.so.6")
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
        "{:?}",
        report.needed_libraries
    );
    let launch = TestWorkspace::new("standalone-runtime-abi").unwrap();
    let program = launch.artifact_path("standalone");
    fs::rename(&exe, &program).unwrap();
    let build_path = build.path().to_owned();
    drop(build);
    assert!(
        !build_path.exists(),
        "compiler inputs and archive are removed before launch"
    );
    let mut config = ExecConfig::clean(&program);
    config.cwd = Some(launch.path().to_owned());
    if llvm_tools.is_some() {
        config.extra_env.push((
            PROFILE_PATTERN.to_owned(),
            launch
                .artifact_path("runtime-%p-%m.profraw")
                .to_string_lossy()
                .into_owned(),
        ));
    }
    for (args, code, diagnostic) in [
        (0, 0, None),
        (1, 3, Some("NativeJS runtime ABI mismatch")),
        (2, 3, Some("NativeJS runtime panic")),
        (3, 3, None),
    ] {
        config.args = vec!["unused".to_owned(); args];
        let result = run_executable(&config).unwrap();
        assert_eq!(result.termination, Termination::Exited(code), "{result:?}");
        assert!(result.stdout.is_empty());
        if let Some(diagnostic) = diagnostic {
            assert!(result.stderr.contains(diagnostic), "{result:?}");
        } else {
            assert!(result.stderr.is_empty(), "{result:?}");
        }
    }
    if let Some(tools) = llvm_tools {
        let coverage_pattern =
            std::env::var(PROFILE_PATTERN).expect("cargo-llvm-cov profile pattern");
        verify_profiles(&tools, &program, &launch, &coverage_pattern, index);
    }
}

#[test]
fn debug_runtime_archive_and_native_abi() {
    run_variant("dev", OptLevel::Debug, 0);
}

#[test]
fn release_runtime_archive_and_native_abi() {
    run_variant("release", OptLevel::Release, 1);
}
