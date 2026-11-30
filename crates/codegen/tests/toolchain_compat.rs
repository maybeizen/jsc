//! Toolchain compatibility spike (GOAL.md §4, week 1): proves the pinned
//! Inkwell release links against the system LLVM 23.1 and can verify a module
//! and initialise the x86-64 target. This is not a code-generation feature test.

use inkwell::OptimizationLevel;
use inkwell::context::Context;
use inkwell::targets::{InitializationConfig, Target, TargetMachine};

#[test]
fn pinned_inkwell_builds_and_verifies_a_module() {
    let context = Context::create();
    let module = context.create_module("compat");
    let i32_type = context.i32_type();
    let function = module.add_function("answer", i32_type.fn_type(&[], false), None);
    let builder = context.create_builder();
    builder.position_at_end(context.append_basic_block(function, "entry"));
    builder
        .build_return(Some(&i32_type.const_int(42, false)))
        .expect("build return");
    module.verify().expect("module verifies");
}

#[test]
fn pinned_inkwell_initialises_x86_64_target() {
    Target::initialize_x86(&InitializationConfig::default());
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).expect("target from triple");
    let machine = target.create_target_machine(
        &triple,
        "x86-64",
        "",
        OptimizationLevel::None,
        inkwell::targets::RelocMode::PIC,
        inkwell::targets::CodeModel::Default,
    );
    assert!(machine.is_some());
    assert!(triple.as_str().to_string_lossy().starts_with("x86_64"));
}
