use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::time::Duration;

use inkwell::context::Context;
use njc_codegen::{
    LinkConfig, OptLevel, TargetConfig, compile_module_to_object, create_target_machine,
    link_executable,
};

use super::*;
use crate::workspace::TestWorkspace;

const VALID_PROGRAM_HEADERS: &str = "  INTERP         0x000318\n      [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]\n";
const VALID_DYNAMIC: &str = " 0x0000000000000001 (NEEDED) Shared library: [libc.so.6]\n\
     0x000000006ffffffb (FLAGS_1) Flags: NOW PIE\n";

#[test]
fn inspection_tools_run_in_the_c_locale() {
    let output = run_tool("printenv", &["LC_ALL"]).expect("inspect child locale");
    assert_eq!(output.trim_end(), "C");
}

fn build_sample_object_and_executable(
    ws: &TestWorkspace,
) -> (std::path::PathBuf, std::path::PathBuf) {
    let context = Context::create();
    let module = context.create_module("harness_artifact_test");
    let i32_type = context.i32_type();
    let main_fn = module.add_function("main", i32_type.fn_type(&[], false), None);
    let entry = context.append_basic_block(main_fn, "entry");
    let builder = context.create_builder();
    builder.position_at_end(entry);
    builder
        .build_return(Some(&i32_type.const_int(0, false)))
        .expect("build return");

    let obj_path = ws.artifact_path("sample.o");
    let exe_path = ws.artifact_path("sample");
    let target_cfg = TargetConfig::host_linux_x86_64(OptLevel::Debug).expect("host target");
    let target_machine = create_target_machine(&target_cfg).expect("target machine");
    compile_module_to_object(&module, &target_machine, OptLevel::Debug, &obj_path)
        .expect("emit object");
    link_executable(&LinkConfig::with_clang(
        vec![obj_path.clone()],
        exe_path.clone(),
    ))
    .expect("link executable");
    (obj_path, exe_path)
}

#[test]
fn inspect_object_and_executable_end_to_end() {
    let ws = TestWorkspace::new("artifacts-e2e").expect("create workspace");
    let (obj_path, exe_path) = build_sample_object_and_executable(&ws);

    let obj_readelf = inspect_object_file(&obj_path).expect("inspect object");
    assert!(obj_readelf.contains("ELF64"));
    assert!(obj_readelf.contains("X86-64"));
    assert!(obj_readelf.contains("REL"));

    let report = inspect_native_executable(&exe_path, &["main"]).expect("inspect executable");
    assert!(report.file_output.contains("ELF 64-bit"));
    assert!(report.readelf_output.contains("ELF64"));
    assert!(report.nm_output.contains("T main"));
    assert!(!report.dynamic_output.is_empty());
    assert_eq!(report.interpreter, "/lib64/ld-linux-x86-64.so.2");
    assert!(
        report
            .needed_libraries
            .iter()
            .any(|lib| lib.starts_with("libc.so")),
        "expected libc in DT_NEEDED entries, got: {:?}",
        report.needed_libraries
    );

    let wrong_kind = inspect_object_file(&exe_path)
        .expect_err("executable should fail relocatable object check");
    assert!(matches!(wrong_kind, HarnessError::ArtifactViolation { .. }));

    let missing_sym = inspect_native_executable(&exe_path, &["no_such_symbol"])
        .expect_err("missing symbol should fail");
    assert!(matches!(
        missing_sym,
        HarnessError::ArtifactViolation { .. }
    ));

    let missing_obj = inspect_object_file(&ws.artifact_path("missing.o"))
        .expect_err("missing object file should fail");
    assert!(matches!(missing_obj, HarnessError::ToolFailed { .. }));
}

#[test]
fn path_arg_rejects_non_utf8_paths() {
    let non_utf8 = Path::new(OsStr::from_bytes(b"/tmp/njc-\xff-bad"));
    let obj_err = inspect_object_file(non_utf8).expect_err("non-UTF-8 object path must fail");
    assert!(matches!(obj_err, HarnessError::ArtifactViolation { .. }));

    let exe_err = inspect_native_executable(non_utf8, &["main"])
        .expect_err("non-UTF-8 executable path must fail");
    assert!(matches!(exe_err, HarnessError::ArtifactViolation { .. }));
}

#[test]
fn run_tool_and_check_tool_outcome_cover_success_exit_signal_and_spawn_error() {
    let spawn_err =
        run_tool("/nonexistent/njc-missing-tool", &[]).expect_err("missing tool must fail");
    assert!(matches!(spawn_err, HarnessError::SpawnFailed { .. }));

    let ok = check_tool_outcome(
        "tool",
        ExecOutcome {
            termination: Termination::Exited(0),
            stdout: "ok".to_string(),
            stderr: String::new(),
            duration: Duration::ZERO,
        },
    )
    .expect("exit 0 succeeds");
    assert_eq!(ok, "ok");

    let failed = check_tool_outcome(
        "tool",
        ExecOutcome {
            termination: Termination::Exited(2),
            stdout: String::new(),
            stderr: "bad".to_string(),
            duration: Duration::ZERO,
        },
    )
    .expect_err("non-zero exit fails");
    assert!(matches!(
        failed,
        HarnessError::ToolFailed {
            status_code: Some(2),
            ..
        }
    ));

    let signaled = check_tool_outcome(
        "tool",
        ExecOutcome {
            termination: Termination::Signaled(9),
            stdout: String::new(),
            stderr: String::new(),
            duration: Duration::ZERO,
        },
    )
    .expect_err("signaled exit fails");
    assert!(matches!(
        signaled,
        HarnessError::ToolFailed {
            status_code: None,
            ..
        }
    ));
}

#[test]
fn inspect_native_executable_with_runner_propagates_each_failure() {
    let valid_readelf = "Class: ELF64\nType: DYN (Position-Independent Executable file)\nMachine: Advanced Micro Devices X86-64\n";
    let valid_nm = "0000000000001120 T main\n";

    for (fail_tool, fail_flag) in [
        ("file", None),
        ("readelf", Some("-h")),
        ("nm", None),
        ("readelf", Some("-d")),
        ("readelf", Some("-lW")),
    ] {
        let err =
            inspect_native_executable_with_runner("/fake/exe", &["main"], &mut |tool, args| {
                let is_target = tool == fail_tool
                    && fail_flag.is_none_or(|flag| args.first().copied() == Some(flag));
                if is_target {
                    Err(HarnessError::ToolFailed {
                        program: tool.to_string(),
                        status_code: Some(1),
                        stderr: "failed".to_string(),
                    })
                } else {
                    Ok(match (tool, args.first().copied()) {
                        ("file", _) => "ELF 64-bit".to_string(),
                        ("readelf", Some("-h")) => valid_readelf.to_string(),
                        ("readelf", Some("-d")) => VALID_DYNAMIC.to_string(),
                        ("readelf", Some("-lW")) => VALID_PROGRAM_HEADERS.to_string(),
                        _ => valid_nm.to_string(),
                    })
                }
            })
            .expect_err("tool failure must propagate");
        assert!(matches!(err, HarnessError::ToolFailed { .. }));
    }

    let bad_readelf_err =
        inspect_native_executable_with_runner("/fake/exe", &["main"], &mut |tool, args| {
            Ok(match (tool, args.first().copied()) {
                ("readelf", Some("-h")) => "Class: ELF32\n".to_string(),
                ("readelf", Some("-d")) => VALID_DYNAMIC.to_string(),
                ("readelf", Some("-lW")) => VALID_PROGRAM_HEADERS.to_string(),
                ("nm", _) => valid_nm.to_string(),
                _ => "ELF 64-bit".to_string(),
            })
        })
        .expect_err("invalid readelf must fail");
    assert!(matches!(
        bad_readelf_err,
        HarnessError::ArtifactViolation { .. }
    ));

    for (override_flag, diagnostic) in [("-lW", "exactly one interpreter"), ("-d", "DF_1_PIE")] {
        let err =
            inspect_native_executable_with_runner("/fake/exe", &["main"], &mut |tool, args| {
                Ok(match (tool, args.first().copied()) {
                    ("readelf", Some(flag)) if flag == override_flag => String::new(),
                    ("readelf", Some("-h")) => valid_readelf.to_string(),
                    ("readelf", Some("-d")) => VALID_DYNAMIC.to_string(),
                    ("readelf", Some("-lW")) => VALID_PROGRAM_HEADERS.to_string(),
                    ("nm", _) => valid_nm.to_string(),
                    _ => "ELF 64-bit".to_string(),
                })
            })
            .expect_err("incomplete ELF evidence must fail");
        assert!(err.to_string().contains(diagnostic));
    }

    let bad_dynamic_err =
        inspect_native_executable_with_runner("/fake/exe", &["main"], &mut |tool, args| {
            Ok(match (tool, args.first().copied()) {
                ("readelf", Some("-h")) => valid_readelf.to_string(),
                ("readelf", Some("-d")) => format!(
                    "{VALID_DYNAMIC} 0x0000000000000001 (NEEDED) Shared library: [libLLVM-23.so]\n"
                ),
                ("readelf", Some("-lW")) => VALID_PROGRAM_HEADERS.to_string(),
                ("nm", _) => valid_nm.to_string(),
                _ => "ELF 64-bit".to_string(),
            })
        })
        .expect_err("forbidden DT_NEEDED dependency must fail");
    assert!(bad_dynamic_err.to_string().contains("libLLVM-23.so"));
}

#[test]
fn validate_object_readelf_checks_all_fields() {
    let valid =
        "Class: ELF64\nType: REL (Relocatable file)\nMachine: Advanced Micro Devices X86-64\n";
    assert!(validate_object_readelf(valid).is_ok());

    assert!(validate_object_readelf("Class: ELF32\nType: REL\nMachine: X86-64\n").is_err());
    assert!(validate_object_readelf("Class: ELF64\nType: REL\nMachine: AArch64\n").is_err());
    assert!(
        validate_object_readelf(
            "Class: ELF64\nType: DYN\nMachine: Advanced Micro Devices X86-64\n"
        )
        .is_err()
    );
}

#[test]
fn validate_executable_readelf_checks_all_fields() {
    let valid_dyn = "Class: ELF64\nType: DYN (Position-Independent Executable file)\nMachine: Advanced Micro Devices X86-64\n";
    let valid_exec =
        "Class: ELF64\nType: EXEC (Executable file)\nMachine: Advanced Micro Devices X86-64\n";
    assert!(validate_executable_readelf(valid_dyn).is_ok());
    assert!(validate_executable_readelf(valid_exec).is_err());

    assert!(validate_executable_readelf("Class: ELF32\nType: DYN\nMachine: X86-64\n").is_err());
    assert!(validate_executable_readelf("Class: ELF64\nType: DYN\nMachine: ARM\n").is_err());
    assert!(
        validate_executable_readelf(
            "Class: ELF64\nType: REL\nMachine: Advanced Micro Devices X86-64\n"
        )
        .is_err()
    );
}

#[test]
fn validate_program_interpreter_requires_one_approved_loader() {
    assert_eq!(
        validate_program_interpreter(VALID_PROGRAM_HEADERS).expect("approved interpreter"),
        "/lib64/ld-linux-x86-64.so.2"
    );
    for invalid in [
        "  LOAD\n".to_string(),
        "  [Requesting program interpreter: /lib/ld-musl-x86_64.so.1]\n".to_string(),
        "  [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2\n".to_string(),
        format!("{VALID_PROGRAM_HEADERS}{VALID_PROGRAM_HEADERS}"),
    ] {
        let err = validate_program_interpreter(&invalid).expect_err("interpreter must fail");
        assert!(err.to_string().contains("exactly one interpreter"));
    }
}

#[test]
fn validate_pie_flag_requires_exact_dynamic_flag() {
    assert!(validate_pie_flag(VALID_DYNAMIC).is_ok());
    for invalid in [
        "  0x000000006ffffffb (FLAGS_1) Flags: NOW\n",
        "  0x000000006ffffffb (FLAGS_1) Flags: PIE_OTHER\n",
        "  0x0000000000000001 (NEEDED)  Shared library: [PIE]\n",
    ] {
        let err = validate_pie_flag(invalid).expect_err("missing PIE flag must fail");
        assert!(err.to_string().contains("DF_1_PIE"));
    }
}

#[test]
fn validate_defined_text_symbols_requires_global_t() {
    let nm = "0000000000001120 T main\n0000000000001130 t helper\n                 U puts\n";
    assert!(validate_defined_text_symbols(nm, &["main"]).is_ok());
    assert!(validate_defined_text_symbols(nm, &["helper"]).is_err());
    assert!(validate_defined_text_symbols(nm, &["puts"]).is_err());
    assert!(validate_defined_text_symbols(nm, &["missing"]).is_err());
}

#[test]
fn validate_needed_dependencies_rejects_forbidden_engines() {
    let clean = "\
Dynamic section at offset 0x2df0 contains 24 entries:
  Tag        Type                         Name/Value
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
 0x0000000000000001 (NEEDED)             Shared library: [libm.so.6]
 0x0000000000000001 (NEEDED)             Shared library: missing_brackets
 0x0000000000000001 (NEEDED)             Shared library: [unclosed
 0x000000000000000c (INIT)               0x1000
";
    let libs = validate_needed_dependencies(clean).expect("clean DT_NEEDED must pass");
    assert_eq!(libs, vec!["libc.so.6", "libm.so.6"]);

    for bad in [
        " 0x0000000000000001 (NEEDED)             Shared library: [libLLVM-23.so]",
        " 0x0000000000000001 (NEEDED)             Shared library: [libnode.so.127]",
        " 0x0000000000000001 (NEEDED)             Shared library: [libv8.so]",
        " 0x0000000000000001 (NEEDED)             Shared library: [libJavaScriptCore.so]",
        " 0x0000000000000001 (NEEDED)             Shared library: [libquickjs.so]",
        " 0x0000000000000001 (NEEDED)             Shared library: [libspidermonkey.so]",
        " 0x0000000000000001 (NEEDED)             Shared library: [libmozjs-128.so]",
    ] {
        let err = validate_needed_dependencies(bad)
            .expect_err("forbidden DT_NEEDED library must be rejected");
        assert!(matches!(err, HarnessError::ArtifactViolation { .. }));
    }
}
