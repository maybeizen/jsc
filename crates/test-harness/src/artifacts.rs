//! ELF object and native executable artifact verification (`GOAL.md` §11, ADR 0003).

use std::path::Path;

use crate::error::HarnessError;
use crate::runner::{ExecConfig, ExecOutcome, Termination, run_executable};

const FORBIDDEN_LINK_SUBSTRINGS: &[&str] = &[
    "llvm",
    "node",
    "v8",
    "javascriptcore",
    "quickjs",
    "spidermonkey",
    "mozjs",
];

/// Captured inspection outputs for a verified native ELF64 x86-64 executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactReport {
    /// Standard output from `file <exe>`.
    pub file_output: String,
    /// Standard output from `readelf -h <exe>`.
    pub readelf_output: String,
    /// Standard output from `nm -n --defined-only <exe>`.
    pub nm_output: String,
    /// Standard output from `readelf -d <exe>`.
    pub dynamic_output: String,
    /// Shared library SONAMEs parsed from `DT_NEEDED` entries in `readelf -d`.
    pub needed_libraries: Vec<String>,
}

/// Inspects a compiled ELF relocatable object file via `readelf -h` and verifies
/// that it is an `ELF64`, `X86-64`, `REL` object.
///
/// # Errors
///
/// - [`HarnessError::SpawnFailed`] or [`HarnessError::ToolFailed`] if `readelf` fails.
/// - [`HarnessError::ArtifactViolation`] if any ELF64 x86-64 relocatable invariant fails.
pub fn inspect_object_file(obj_path: &Path) -> Result<String, HarnessError> {
    let path_str = path_arg(obj_path)?;
    let readelf_output = run_tool("readelf", &["-h", path_str])?;
    validate_object_readelf(&readelf_output)?;
    Ok(readelf_output)
}

/// Inspects a linked native executable via `file`, `readelf -h`,
/// `nm -n --defined-only`, and static `readelf -d` (without invoking the
/// dynamic loader), verifying:
///
/// - `ELF64`, `X86-64`, and `DYN` or `EXEC` ELF type.
/// - Every symbol in `expected_symbols` is present as a defined text (`T`) symbol.
/// - Zero `DT_NEEDED` linkage against LLVM or any JavaScript engine library
///   (`llvm`, `node`, `v8`, `javascriptcore`, `quickjs`, `spidermonkey`, `mozjs`).
///
/// # Errors
///
/// - [`HarnessError::SpawnFailed`] or [`HarnessError::ToolFailed`] if an inspection
///   tool fails.
/// - [`HarnessError::ArtifactViolation`] if any native ELF, symbol, or dependency
///   invariant is violated.
pub fn inspect_native_executable(
    exe_path: &Path,
    expected_symbols: &[&str],
) -> Result<ArtifactReport, HarnessError> {
    let path_str = path_arg(exe_path)?;
    inspect_native_executable_with_runner(path_str, expected_symbols, &mut run_tool)
}

type ToolRunner<'a> = &'a mut dyn FnMut(&str, &[&str]) -> Result<String, HarnessError>;

fn inspect_native_executable_with_runner(
    path_str: &str,
    expected_symbols: &[&str],
    tool_runner: ToolRunner<'_>,
) -> Result<ArtifactReport, HarnessError> {
    let file_output = tool_runner("file", &[path_str])?;
    let readelf_output = tool_runner("readelf", &["-h", path_str])?;
    let nm_output = tool_runner("nm", &["-n", "--defined-only", path_str])?;
    let dynamic_output = tool_runner("readelf", &["-d", path_str])?;

    validate_executable_readelf(&readelf_output)?;
    validate_defined_text_symbols(&nm_output, expected_symbols)?;
    let needed_libraries = validate_needed_dependencies(&dynamic_output)?;

    Ok(ArtifactReport {
        file_output,
        readelf_output,
        nm_output,
        dynamic_output,
        needed_libraries,
    })
}

fn path_arg(path: &Path) -> Result<&str, HarnessError> {
    path.to_str()
        .ok_or_else(|| HarnessError::ArtifactViolation {
            message: format!("artifact path `{}` is not valid UTF-8", path.display()),
        })
}

fn run_tool(program: &str, args: &[&str]) -> Result<String, HarnessError> {
    let mut config = ExecConfig::inherit(program);
    config.args = args.iter().map(|arg| (*arg).to_string()).collect();
    let outcome = run_executable(&config)?;
    check_tool_outcome(program, outcome)
}

fn check_tool_outcome(program: &str, outcome: ExecOutcome) -> Result<String, HarnessError> {
    match outcome.termination {
        Termination::Exited(0) => Ok(outcome.stdout),
        Termination::Exited(code) => Err(HarnessError::ToolFailed {
            program: program.to_string(),
            status_code: Some(code),
            stderr: outcome.stderr,
        }),
        Termination::Signaled(_) => Err(HarnessError::ToolFailed {
            program: program.to_string(),
            status_code: None,
            stderr: outcome.stderr,
        }),
    }
}

fn validate_object_readelf(readelf_output: &str) -> Result<(), HarnessError> {
    if !readelf_output.contains("ELF64") {
        return Err(HarnessError::ArtifactViolation {
            message: "object file is not ELF64".to_string(),
        });
    }
    if !readelf_output.contains("X86-64") {
        return Err(HarnessError::ArtifactViolation {
            message: "object file is not X86-64".to_string(),
        });
    }
    if !has_elf_type(readelf_output, &["REL"]) {
        return Err(HarnessError::ArtifactViolation {
            message: "object file ELF type is not REL (relocatable)".to_string(),
        });
    }
    Ok(())
}

fn validate_executable_readelf(readelf_output: &str) -> Result<(), HarnessError> {
    if !readelf_output.contains("ELF64") {
        return Err(HarnessError::ArtifactViolation {
            message: "executable is not ELF64".to_string(),
        });
    }
    if !readelf_output.contains("X86-64") {
        return Err(HarnessError::ArtifactViolation {
            message: "executable is not X86-64".to_string(),
        });
    }
    if !has_elf_type(readelf_output, &["DYN", "EXEC"]) {
        return Err(HarnessError::ArtifactViolation {
            message: "executable ELF type is neither DYN nor EXEC".to_string(),
        });
    }
    Ok(())
}

fn has_elf_type(readelf_output: &str, allowed_types: &[&str]) -> bool {
    readelf_output.lines().any(|line| {
        let trimmed = line.trim();
        trimmed.strip_prefix("Type:").is_some_and(|rest| {
            let token = rest.split_whitespace().next();
            token.is_some_and(|kind| allowed_types.contains(&kind))
        })
    })
}

fn validate_defined_text_symbols(
    nm_output: &str,
    expected_symbols: &[&str],
) -> Result<(), HarnessError> {
    for expected in expected_symbols {
        let found = nm_output.lines().any(|line| {
            let mut parts = line.split_whitespace();
            let _addr = parts.next();
            let sym_type = parts.next();
            let name = parts.next();
            sym_type == Some("T") && name == Some(*expected)
        });
        if !found {
            return Err(HarnessError::ArtifactViolation {
                message: format!(
                    "expected defined text symbol `T {expected}` not found in nm output"
                ),
            });
        }
    }
    Ok(())
}

fn parse_needed_libraries(dynamic_output: &str) -> Vec<String> {
    dynamic_output
        .lines()
        .filter_map(|line| {
            let rest = line.split_once("(NEEDED)")?.1;
            let start = rest.find('[')? + 1;
            let end = rest[start..].find(']')?;
            Some(rest[start..start + end].to_string())
        })
        .collect()
}

fn validate_needed_dependencies(dynamic_output: &str) -> Result<Vec<String>, HarnessError> {
    let needed = parse_needed_libraries(dynamic_output);
    for soname in &needed {
        let lower = soname.to_ascii_lowercase();
        for forbidden in FORBIDDEN_LINK_SUBSTRINGS {
            if lower.contains(forbidden) {
                return Err(HarnessError::ArtifactViolation {
                    message: format!(
                        "executable links forbidden runtime/engine dependency `{soname}` matching `{forbidden}`"
                    ),
                });
            }
        }
    }
    Ok(needed)
}

#[cfg(test)]
mod tests {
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
        let valid_dynamic =
            " 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]\n";

        for (fail_tool, fail_flag) in [
            ("file", None),
            ("readelf", Some("-h")),
            ("nm", None),
            ("readelf", Some("-d")),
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
                    ("readelf", Some("-d")) => valid_dynamic.to_string(),
                    ("nm", _) => valid_nm.to_string(),
                    _ => "ELF 64-bit".to_string(),
                })
            })
            .expect_err("invalid readelf must fail");
        assert!(matches!(
            bad_readelf_err,
            HarnessError::ArtifactViolation { .. }
        ));

        let bad_dynamic_err =
            inspect_native_executable_with_runner("/fake/exe", &["main"], &mut |tool, args| {
                Ok(match (tool, args.first().copied()) {
                    ("readelf", Some("-h")) => valid_readelf.to_string(),
                    ("readelf", Some("-d")) => {
                        " 0x0000000000000001 (NEEDED)             Shared library: [libLLVM-23.so]\n"
                            .to_string()
                    }
                    ("nm", _) => valid_nm.to_string(),
                    _ => "ELF 64-bit".to_string(),
                })
            })
            .expect_err("forbidden DT_NEEDED dependency must fail");
        assert!(matches!(
            bad_dynamic_err,
            HarnessError::ArtifactViolation { .. }
        ));
    }

    #[test]
    fn validate_object_readelf_checks_all_fields() {
        let valid =
            "Class: ELF64\nType: REL (Relocatable file)\nMachine: Advanced Micro Devices X86-64\n";
        assert!(validate_object_readelf(valid).is_ok());

        assert!(validate_object_readelf("Class: ELF32\nType: REL\nMachine: X86-64\n").is_err());
        assert!(validate_object_readelf("Class: ELF64\nType: REL\nMachine: AArch64\n").is_err());
        assert!(validate_object_readelf("Class: ELF64\nType: DYN\nMachine: X86-64\n").is_err());
    }

    #[test]
    fn validate_executable_readelf_checks_all_fields() {
        let valid_dyn = "Class: ELF64\nType: DYN (Position-Independent Executable file)\nMachine: Advanced Micro Devices X86-64\n";
        let valid_exec =
            "Class: ELF64\nType: EXEC (Executable file)\nMachine: Advanced Micro Devices X86-64\n";
        assert!(validate_executable_readelf(valid_dyn).is_ok());
        assert!(validate_executable_readelf(valid_exec).is_ok());

        assert!(validate_executable_readelf("Class: ELF32\nType: DYN\nMachine: X86-64\n").is_err());
        assert!(validate_executable_readelf("Class: ELF64\nType: DYN\nMachine: ARM\n").is_err());
        assert!(validate_executable_readelf("Class: ELF64\nType: REL\nMachine: X86-64\n").is_err());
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
}
