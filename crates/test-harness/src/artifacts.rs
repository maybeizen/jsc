//! ELF object and native executable artifact verification (`GOAL.md` §11, ADR 0003).

use std::path::Path;
use std::time::Duration;

use njc_codegen::linker::LINUX_X86_64_INTERPRETER;

use crate::error::HarnessError;
use crate::runner::{ExecConfig, ExecOutcome, Termination, run_executable};

const INSPECTION_TIMEOUT: Duration = Duration::from_secs(20);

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
    /// Program interpreter verified by `readelf -lW <exe>`.
    pub interpreter: String,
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

/// Statically inspects a linked native executable with `file`, `readelf`, and `nm`.
///
/// - ELF64 x86-64 with ELF type `DYN` and the `DF_1_PIE` flag.
/// - The glibc program interpreter `/lib64/ld-linux-x86-64.so.2`.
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
    let program_headers = tool_runner("readelf", &["-lW", path_str])?;

    validate_executable_readelf(&readelf_output)?;
    let interpreter = validate_program_interpreter(&program_headers)?;
    validate_pie_flag(&dynamic_output)?;
    validate_defined_text_symbols(&nm_output, expected_symbols)?;
    let needed_libraries = validate_needed_dependencies(&dynamic_output)?;

    Ok(ArtifactReport {
        file_output,
        readelf_output,
        nm_output,
        dynamic_output,
        interpreter,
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
    config.extra_env.push(("LC_ALL".to_owned(), "C".to_owned()));
    config.timeout = INSPECTION_TIMEOUT;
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
    if elf_header_value(readelf_output, "Class:") != Some("ELF64") {
        return Err(HarnessError::ArtifactViolation {
            message: "object file is not ELF64".to_string(),
        });
    }
    if elf_header_value(readelf_output, "Machine:") != Some("Advanced Micro Devices X86-64") {
        return Err(HarnessError::ArtifactViolation {
            message: "object file is not X86-64".to_string(),
        });
    }
    if !has_elf_type(readelf_output, "REL") {
        return Err(HarnessError::ArtifactViolation {
            message: "object file ELF type is not REL (relocatable)".to_string(),
        });
    }
    Ok(())
}

fn validate_executable_readelf(readelf_output: &str) -> Result<(), HarnessError> {
    if elf_header_value(readelf_output, "Class:") != Some("ELF64") {
        return Err(HarnessError::ArtifactViolation {
            message: "executable is not ELF64".to_string(),
        });
    }
    if elf_header_value(readelf_output, "Machine:") != Some("Advanced Micro Devices X86-64") {
        return Err(HarnessError::ArtifactViolation {
            message: "executable is not X86-64".to_string(),
        });
    }
    if !has_elf_type(readelf_output, "DYN") {
        return Err(HarnessError::ArtifactViolation {
            message: "executable ELF type is not DYN".to_string(),
        });
    }
    Ok(())
}

fn elf_header_value<'a>(readelf_output: &'a str, field: &str) -> Option<&'a str> {
    readelf_output
        .lines()
        .find_map(|line| line.trim_start().strip_prefix(field).map(str::trim))
}

fn has_elf_type(readelf_output: &str, expected: &str) -> bool {
    elf_header_value(readelf_output, "Type:").and_then(|value| value.split_whitespace().next())
        == Some(expected)
}

fn validate_program_interpreter(program_headers: &str) -> Result<String, HarnessError> {
    let entries = program_headers
        .lines()
        .filter_map(|line| line.trim().strip_prefix("[Requesting program interpreter:"));
    let expected = format!(" {LINUX_X86_64_INTERPRETER}]");
    if !entries.eq([expected.as_str()]) {
        return Err(HarnessError::ArtifactViolation {
            message: format!(
                "executable must request exactly one interpreter: {LINUX_X86_64_INTERPRETER}"
            ),
        });
    }
    Ok(LINUX_X86_64_INTERPRETER.to_owned())
}

fn validate_pie_flag(dynamic_output: &str) -> Result<(), HarnessError> {
    let has_pie_flag = dynamic_output
        .lines()
        .filter_map(|line| line.split_once("(FLAGS_1)"))
        .any(|(_, flags)| flags.split_whitespace().any(|flag| flag == "PIE"));
    if !has_pie_flag {
        return Err(HarnessError::ArtifactViolation {
            message: "executable lacks the DF_1_PIE flag".to_string(),
        });
    }
    Ok(())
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
#[path = "../tests/unit/artifacts.rs"]
mod tests;
