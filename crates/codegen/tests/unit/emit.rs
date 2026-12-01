use std::path::{Path, PathBuf};

use inkwell::context::Context;
use inkwell::module::Module;

use super::*;
use crate::{TargetConfig, create_target_machine};

fn valid_test_module<'a>(context: &'a Context, name: &str) -> Module<'a> {
    let module = context.create_module(name);
    let i32_type = context.i32_type();
    let fn_val = module.add_function("main", i32_type.fn_type(&[], false), None);
    let entry = context.append_basic_block(fn_val, "entry");
    let builder = context.create_builder();
    builder.position_at_end(entry);
    builder
        .build_return(Some(&i32_type.const_int(0, false)))
        .expect("build return");
    module
}

fn invalid_test_module<'a>(context: &'a Context, name: &str) -> Module<'a> {
    let module = context.create_module(name);
    let fn_val = module.add_function("broken", context.void_type().fn_type(&[], false), None);
    let _unterminated = context.append_basic_block(fn_val, "entry");
    module
}

#[test]
fn maps_llvm_string_to_object_emission_error() {
    let context = Context::create();
    let module = invalid_test_module(&context, "invalid_for_llvm_string");
    let llvm_err = module
        .verify()
        .expect_err("unterminated block produces LLVMString");
    let err = object_emission_error(llvm_err);
    assert!(matches!(
        err,
        CodegenError::ObjectEmission { ref message } if !message.is_empty()
    ));
}

#[test]
fn verify_optimize_and_pass_pipeline_cover_success_and_failure() {
    let cfg = TargetConfig::host_linux_x86_64(OptLevel::Debug).expect("host");
    let machine = create_target_machine(&cfg).expect("target machine");
    let context = Context::create();

    let bad = invalid_test_module(&context, "bad_mod");
    assert!(matches!(
        verify_module(&bad).expect_err("unterminated block fails"),
        CodegenError::ModuleVerification { .. }
    ));

    let good = valid_test_module(&context, "good_mod");
    configure_module(&good, &machine);
    verify_module(&good).expect("valid module verifies");
    optimize_module(&good, &machine, OptLevel::Debug).expect("debug opt");
    optimize_module(&good, &machine, OptLevel::Release).expect("release opt");

    let pass_err = run_pass_pipeline(&good, &machine, "nonexistent-pass-pipeline")
        .expect_err("invalid pass pipeline fails");
    assert!(matches!(
        pass_err,
        CodegenError::PassExecution { ref pipeline, .. }
            if pipeline == "nonexistent-pass-pipeline"
    ));
}

#[test]
fn emit_object_file_validates_paths_and_writes_elf_object() {
    let cfg = TargetConfig::host_linux_x86_64(OptLevel::Debug).expect("host");
    let machine = create_target_machine(&cfg).expect("target machine");
    let context = Context::create();
    let module = valid_test_module(&context, "emit_unit");

    let empty_err =
        emit_object_file(&module, &machine, Path::new("")).expect_err("empty path rejected");
    assert!(matches!(
        empty_err,
        CodegenError::InvalidOutputPath {
            reason: "output path must not be empty",
            ..
        }
    ));

    let dir_err = emit_object_file(&module, &machine, &std::env::temp_dir())
        .expect_err("directory path rejected");
    assert!(matches!(
        dir_err,
        CodegenError::InvalidOutputPath {
            reason: "output path is a directory",
            ..
        }
    ));

    let missing_parent = PathBuf::from("/nonexistent-njc-dir-for-unit-test/out.o");
    let write_err = emit_object_file(&module, &machine, &missing_parent)
        .expect_err("missing parent dir fails write");
    assert!(matches!(write_err, CodegenError::OutputWrite { .. }));

    let obj_path =
        std::env::temp_dir().join(format!("njc-codegen-emit-unit-{}.o", std::process::id()));
    compile_module_to_object(&module, &machine, OptLevel::Debug, &obj_path)
        .expect("compile_module_to_object succeeds");
    let bytes = std::fs::read(&obj_path).expect("read emitted object");
    assert!(bytes.starts_with(b"\x7fELF"), "emitted file must be ELF");
    let _ = std::fs::remove_file(&obj_path);
}
