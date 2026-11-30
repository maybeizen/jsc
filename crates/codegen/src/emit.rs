//! LLVM module verification, New Pass Manager optimization, and ELF object emission.

use std::path::Path;

use inkwell::module::Module;
use inkwell::passes::PassBuilderOptions;
use inkwell::support::LLVMString;
use inkwell::targets::{FileType, TargetMachine};

use crate::{CodegenError, OptLevel, configure_module};

/// Verifies an LLVM [`Module`], returning [`CodegenError::ModuleVerification`] on failure.
pub fn verify_module(module: &Module<'_>) -> Result<(), CodegenError> {
    module
        .verify()
        .map_err(|err| CodegenError::ModuleVerification {
            message: err.to_string(),
        })
}

/// Runs an LLVM New Pass Manager pipeline on `module` with per-pass verification enabled.
pub fn run_pass_pipeline(
    module: &Module<'_>,
    target_machine: &TargetMachine,
    pipeline: &str,
) -> Result<(), CodegenError> {
    let pass_options = PassBuilderOptions::create();
    pass_options.set_verify_each(true);
    module
        .run_passes(pipeline, target_machine, pass_options)
        .map_err(|err| CodegenError::PassExecution {
            pipeline: pipeline.to_owned(),
            message: err.to_string(),
        })
}

/// Optimizes `module` according to `opt_level`.
///
/// [`OptLevel::Debug`] leaves the module unmodified. [`OptLevel::Release`] runs
/// LLVM's `"default<O2>"` pipeline and re-verifies the resulting module.
pub fn optimize_module(
    module: &Module<'_>,
    target_machine: &TargetMachine,
    opt_level: OptLevel,
) -> Result<(), CodegenError> {
    match opt_level {
        OptLevel::Debug => Ok(()),
        OptLevel::Release => run_pass_pipeline(module, target_machine, "default<O2>")
            .and_then(|()| verify_module(module)),
    }
}

fn object_emission_error(err: LLVMString) -> CodegenError {
    CodegenError::ObjectEmission {
        message: err.to_string(),
    }
}

/// Emits an ELF64 relocatable object file for `module` into an in-memory byte vector.
pub fn emit_object_bytes(
    module: &Module<'_>,
    target_machine: &TargetMachine,
) -> Result<Vec<u8>, CodegenError> {
    target_machine
        .write_to_memory_buffer(module, FileType::Object)
        .map(|buffer| buffer.as_slice().to_vec())
        .map_err(object_emission_error)
}

/// Emits an ELF64 relocatable object file for `module` and writes it to `output_path`.
pub fn emit_object_file(
    module: &Module<'_>,
    target_machine: &TargetMachine,
    output_path: &Path,
) -> Result<(), CodegenError> {
    if output_path.as_os_str().is_empty() {
        return Err(CodegenError::InvalidOutputPath {
            path: output_path.to_path_buf(),
            reason: "output path must not be empty",
        });
    }
    if output_path.is_dir() {
        return Err(CodegenError::InvalidOutputPath {
            path: output_path.to_path_buf(),
            reason: "output path is a directory",
        });
    }
    emit_object_bytes(module, target_machine).and_then(|bytes| {
        std::fs::write(output_path, bytes).map_err(|source| CodegenError::OutputWrite {
            path: output_path.to_path_buf(),
            source,
        })
    })
}

/// Configures, verifies, optimizes, and emits `module` to an ELF64 object file at `output_path`.
pub fn compile_module_to_object(
    module: &Module<'_>,
    target_machine: &TargetMachine,
    opt_level: OptLevel,
    output_path: &Path,
) -> Result<(), CodegenError> {
    configure_module(module, target_machine);
    verify_module(module)
        .and_then(|()| optimize_module(module, target_machine, opt_level))
        .and_then(|()| emit_object_file(module, target_machine, output_path))
}

#[cfg(test)]
mod tests {
    use inkwell::context::Context;

    use super::object_emission_error;
    use crate::CodegenError;

    #[test]
    fn maps_llvm_string_to_object_emission_error() {
        let context = Context::create();
        let module = context.create_module("invalid_for_llvm_string");
        let fn_val = module.add_function("broken", context.void_type().fn_type(&[], false), None);
        let _unterminated = context.append_basic_block(fn_val, "entry");
        let llvm_err = module
            .verify()
            .expect_err("unterminated block produces LLVMString");
        let err = object_emission_error(llvm_err);
        assert!(matches!(
            err,
            CodegenError::ObjectEmission { ref message } if !message.is_empty()
        ));
    }
}
