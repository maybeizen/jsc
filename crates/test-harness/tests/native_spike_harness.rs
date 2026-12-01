//! Day 4 integration tests exercising Day 3 native LLVM experiments through
//! `njc_test_harness`.
//!
//! Verifies:
//! 1. Exit-42 `main` (`day3_exit_42.njc-fixture`), integer arithmetic
//!    (`day3_arithmetic.njc-fixture`), helper function invocation, and
//!    conditional branching (`day3_branching.njc-fixture`) across both
//!    `OptLevel::Debug` and `OptLevel::Release`.
//! 2. Isolated `TestWorkspace`, ELF64 object & executable inspection
//!    (`inspect_object_file`, `inspect_native_executable`), clean-environment
//!    execution (`run_executable`), and fixture verification (`parse_fixture_file`,
//!    `verify_outcome`).
//! 3. Concurrent multi-threaded compilation, linking, and execution across
//!    isolated `TestWorkspace` instances without interference.
//! 4. Failure-artifact preservation (`preserve_on_drop(true)`) with explicit
//!    cleanup after assertion.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use inkwell::IntPredicate;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::values::FunctionValue;
use njc_codegen::{
    LinkConfig, OptLevel, TargetConfig, compile_module_to_object, create_target_machine,
    link_executable,
};
use njc_test_harness::{
    ExecConfig, FixtureError, FixtureSpec, TestWorkspace, inspect_native_executable,
    inspect_object_file, parse_fixture_file, parse_fixture_str, run_executable, verify_outcome,
};

fn fixture_path(file_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(file_name)
}

fn add_noinline(context: &Context, func: FunctionValue<'_>) {
    let noinline_kind = Attribute::get_named_enum_kind_id("noinline");
    assert_ne!(
        noinline_kind, 0,
        "LLVM `noinline` enum attribute must exist"
    );
    let attr = context.create_enum_attribute(noinline_kind, 0);
    func.add_attribute(AttributeLoc::Function, attr);
}

fn build_exit_module(context: &Context, lhs_val: u64, rhs_val: u64) -> Module<'_> {
    let module = context.create_module("njc_harness_exit");
    let i32_type = context.i32_type();
    let main_fn = module.add_function(
        "main",
        i32_type.fn_type(&[], false),
        Some(Linkage::External),
    );
    let entry = context.append_basic_block(main_fn, "entry");
    let builder = context.create_builder();
    builder.position_at_end(entry);

    let lhs = i32_type.const_int(lhs_val, false);
    let rhs = i32_type.const_int(rhs_val, false);
    let result = builder
        .build_int_add(lhs, rhs, "result")
        .expect("build add");
    builder.build_return(Some(&result)).expect("build ret");
    module
}

fn build_arithmetic_module(context: &Context) -> Module<'_> {
    // ((10 * 7) - 14) / 2 + (17 % 5) = 28 + 2 = 30
    let module = context.create_module("njc_harness_arithmetic");
    let i32_type = context.i32_type();
    let main_fn = module.add_function(
        "main",
        i32_type.fn_type(&[], false),
        Some(Linkage::External),
    );
    let entry = context.append_basic_block(main_fn, "entry");
    let builder = context.create_builder();
    builder.position_at_end(entry);

    let prod = builder
        .build_int_mul(
            i32_type.const_int(10, false),
            i32_type.const_int(7, false),
            "prod",
        )
        .expect("mul");
    let diff = builder
        .build_int_sub(prod, i32_type.const_int(14, false), "diff")
        .expect("sub");
    let quot = builder
        .build_int_signed_div(diff, i32_type.const_int(2, false), "quot")
        .expect("sdiv");
    let rem = builder
        .build_int_signed_rem(
            i32_type.const_int(17, false),
            i32_type.const_int(5, false),
            "rem",
        )
        .expect("srem");
    let sum = builder.build_int_add(quot, rem, "sum").expect("add");
    builder.build_return(Some(&sum)).expect("ret");
    module
}

fn build_function_call_module(context: &Context) -> Module<'_> {
    // njc_spike_calc(a, b, c) = (a * b) + c; main() = njc_spike_calc(6, 7, 5) = 47
    let module = context.create_module("njc_harness_fn_call");
    let i32_type = context.i32_type();

    let calc_type = i32_type.fn_type(&[i32_type.into(), i32_type.into(), i32_type.into()], false);
    let calc_fn = module.add_function("njc_spike_calc", calc_type, Some(Linkage::External));
    add_noinline(context, calc_fn);

    let builder = context.create_builder();
    let calc_entry = context.append_basic_block(calc_fn, "entry");
    builder.position_at_end(calc_entry);
    let a = calc_fn.get_nth_param(0).expect("param 0").into_int_value();
    let b = calc_fn.get_nth_param(1).expect("param 1").into_int_value();
    let c = calc_fn.get_nth_param(2).expect("param 2").into_int_value();
    let prod = builder.build_int_mul(a, b, "prod").expect("mul");
    let sum = builder.build_int_add(prod, c, "sum").expect("add");
    builder.build_return(Some(&sum)).expect("ret");

    let main_fn = module.add_function(
        "main",
        i32_type.fn_type(&[], false),
        Some(Linkage::External),
    );
    let main_entry = context.append_basic_block(main_fn, "entry");
    builder.position_at_end(main_entry);
    let res = builder
        .build_call(
            calc_fn,
            &[
                i32_type.const_int(6, false).into(),
                i32_type.const_int(7, false).into(),
                i32_type.const_int(5, false).into(),
            ],
            "res",
        )
        .expect("call njc_spike_calc")
        .try_as_basic_value()
        .basic()
        .expect("returns i32")
        .into_int_value();
    builder.build_return(Some(&res)).expect("ret");
    module
}

fn build_branching_module(context: &Context) -> Module<'_> {
    // njc_spike_choose(x) = if x > 10 { x + 5 } else { 20 - x }
    // main() = njc_spike_choose(15) + njc_spike_choose(4) = 20 + 16 = 36
    let module = context.create_module("njc_harness_branching");
    let i32_type = context.i32_type();

    let choose_type = i32_type.fn_type(&[i32_type.into()], false);
    let choose_fn = module.add_function("njc_spike_choose", choose_type, Some(Linkage::External));
    add_noinline(context, choose_fn);

    let entry_bb = context.append_basic_block(choose_fn, "entry");
    let then_bb = context.append_basic_block(choose_fn, "then");
    let else_bb = context.append_basic_block(choose_fn, "else");
    let merge_bb = context.append_basic_block(choose_fn, "merge");

    let builder = context.create_builder();
    builder.position_at_end(entry_bb);
    let x = choose_fn
        .get_nth_param(0)
        .expect("param 0")
        .into_int_value();
    let cond = builder
        .build_int_compare(IntPredicate::SGT, x, i32_type.const_int(10, false), "cond")
        .expect("icmp sgt");
    builder
        .build_conditional_branch(cond, then_bb, else_bb)
        .expect("br i1");

    builder.position_at_end(then_bb);
    let then_val = builder
        .build_int_add(x, i32_type.const_int(5, false), "then_val")
        .expect("then add");
    builder
        .build_unconditional_branch(merge_bb)
        .expect("br merge");

    builder.position_at_end(else_bb);
    let else_val = builder
        .build_int_sub(i32_type.const_int(20, false), x, "else_val")
        .expect("else sub");
    builder
        .build_unconditional_branch(merge_bb)
        .expect("br merge");

    builder.position_at_end(merge_bb);
    let phi = builder.build_phi(i32_type, "result").expect("phi");
    phi.add_incoming(&[(&then_val, then_bb), (&else_val, else_bb)]);
    builder
        .build_return(Some(&phi.as_basic_value()))
        .expect("ret");

    let main_fn = module.add_function(
        "main",
        i32_type.fn_type(&[], false),
        Some(Linkage::External),
    );
    let main_entry = context.append_basic_block(main_fn, "entry");
    builder.position_at_end(main_entry);

    let r_true = builder
        .build_call(choose_fn, &[i32_type.const_int(15, false).into()], "r_true")
        .expect("call true branch")
        .try_as_basic_value()
        .basic()
        .expect("returns i32")
        .into_int_value();
    let r_false = builder
        .build_call(choose_fn, &[i32_type.const_int(4, false).into()], "r_false")
        .expect("call false branch")
        .try_as_basic_value()
        .basic()
        .expect("returns i32")
        .into_int_value();
    let combined = builder
        .build_int_add(r_true, r_false, "combined")
        .expect("combine");
    builder.build_return(Some(&combined)).expect("ret");
    module
}

fn run_fixture_experiment<F>(spec: &FixtureSpec, expected_symbols: &[&str], build_module: F)
where
    F: Fn(&Context) -> Module<'_>,
{
    assert!(
        !spec.opt_levels.is_empty(),
        "fixture `{}` must specify at least one optimization level",
        spec.name
    );

    for &opt_level in &spec.opt_levels {
        let context = Context::create();
        let module = build_module(&context);

        let target_config =
            TargetConfig::host_linux_x86_64(opt_level).expect("host Linux x86-64 TargetConfig");
        let target_machine =
            create_target_machine(&target_config).expect("create Linux x86-64 TargetMachine");

        let label = format!("{}_{opt_level:?}", spec.name);
        let ws = TestWorkspace::new(&label).expect("create isolated TestWorkspace");
        let obj_path = ws
            .try_artifact_path(&format!("{}.o", spec.name))
            .expect("fixture name must yield valid relative object path");
        let exe_path = ws
            .try_artifact_path(&spec.name)
            .expect("fixture name must yield valid relative executable path");

        compile_module_to_object(&module, &target_machine, opt_level, &obj_path)
            .expect("compile LLVM module to ELF64 object");
        let obj_readelf = inspect_object_file(&obj_path).expect("inspect ELF64 relocatable object");
        assert!(obj_readelf.contains("ELF64"));

        let link_config = LinkConfig::with_clang(vec![obj_path], exe_path.clone());
        link_executable(&link_config).expect("link ELF64 object into native executable");

        let report = inspect_native_executable(&exe_path, expected_symbols)
            .expect("inspect linked native ELF64 executable");
        assert!(report.file_output.contains("ELF 64-bit"));
        assert!(report.readelf_output.contains("X86-64"));
        assert!(
            report
                .needed_libraries
                .iter()
                .any(|lib| lib.starts_with("libc.so"))
        );

        let mut exec_cfg = ExecConfig::clean(&exe_path);
        exec_cfg.timeout = spec.timeout;
        let outcome = run_executable(&exec_cfg).expect("execute native binary in clean env");
        verify_outcome(spec, &outcome).expect("native outcome must match fixture spec");
    }
}

#[test]
fn day3_exit_42_fixture_debug_and_release() {
    let spec = parse_fixture_file(&fixture_path("day3_exit_42.njc-fixture"))
        .expect("parse exit_42 fixture");
    assert_eq!(spec.name, "day3_exit_42");
    assert_eq!(spec.opt_levels, vec![OptLevel::Debug, OptLevel::Release]);

    run_fixture_experiment(&spec, &["main"], |ctx| build_exit_module(ctx, 20, 22));
}

#[test]
fn day3_arithmetic_fixture_debug_and_release() {
    let spec = parse_fixture_file(&fixture_path("day3_arithmetic.njc-fixture"))
        .expect("parse arithmetic fixture");
    assert_eq!(spec.name, "day3_arithmetic");
    assert_eq!(spec.opt_levels, vec![OptLevel::Debug, OptLevel::Release]);

    run_fixture_experiment(&spec, &["main"], build_arithmetic_module);
}

#[test]
fn day3_function_call_debug_and_release() {
    let spec = parse_fixture_str(
        "name = day3_function_call\nexpected_exit = 47\nopt_level = both\ntimeout_ms = 5000\n",
    )
    .expect("parse inline function call fixture");

    run_fixture_experiment(
        &spec,
        &["main", "njc_spike_calc"],
        build_function_call_module,
    );
}

#[test]
fn day3_branching_fixture_debug_and_release() {
    let spec = parse_fixture_file(&fixture_path("day3_branching.njc-fixture"))
        .expect("parse branching fixture");
    assert_eq!(spec.name, "day3_branching");
    assert_eq!(spec.opt_levels, vec![OptLevel::Debug, OptLevel::Release]);

    run_fixture_experiment(&spec, &["main", "njc_spike_choose"], build_branching_module);
}

#[test]
fn concurrent_isolated_compile_link_execute() {
    let thread_count = 4u64;
    let mut handles = Vec::with_capacity(thread_count as usize);

    for idx in 0..thread_count {
        handles.push(thread::spawn(move || {
            let expected_exit = (10 + idx) as i32;
            let opt_level = if idx % 2 == 0 {
                OptLevel::Debug
            } else {
                OptLevel::Release
            };
            let spec = parse_fixture_str(&format!(
                "name = concurrent_worker_{idx}\nexpected_exit = {expected_exit}\nopt_level = {}\n",
                if matches!(opt_level, OptLevel::Debug) {
                    "debug"
                } else {
                    "release"
                }
            ))
            .expect("parse concurrent spec");

            run_fixture_experiment(&spec, &["main"], |ctx| build_exit_module(ctx, 10, idx));
        }));
    }

    for handle in handles {
        handle
            .join()
            .expect("concurrent worker thread must succeed");
    }
}

#[test]
fn failure_artifact_preservation_on_mismatch() {
    let wrong_spec =
        parse_fixture_str("name = expected_mismatch\nexpected_exit = 99\nopt_level = debug\n")
            .expect("parse mismatch spec");

    let preserved_dir: PathBuf;
    let preserved_obj: PathBuf;
    let preserved_exe: PathBuf;

    {
        let context = Context::create();
        let module = build_exit_module(&context, 20, 22);
        let target_config = TargetConfig::host_linux_x86_64(OptLevel::Debug)
            .expect("host Linux x86-64 TargetConfig");
        let target_machine = create_target_machine(&target_config).expect("create TargetMachine");

        let mut ws = TestWorkspace::new("preserve_failure_test").expect("create workspace");
        preserved_dir = ws.path().to_path_buf();
        preserved_obj = ws
            .try_artifact_path("mismatch.o")
            .expect("valid object path");
        preserved_exe = ws
            .try_artifact_path("mismatch")
            .expect("valid executable path");

        compile_module_to_object(&module, &target_machine, OptLevel::Debug, &preserved_obj)
            .expect("compile object");
        let link_cfg = LinkConfig::with_clang(vec![preserved_obj.clone()], preserved_exe.clone());
        link_executable(&link_cfg).expect("link executable");

        let outcome =
            run_executable(&ExecConfig::clean(&preserved_exe)).expect("run native binary");
        let err = verify_outcome(&wrong_spec, &outcome)
            .expect_err("exit code 42 must fail verification against expected_exit = 99");
        assert!(matches!(err, FixtureError::OutcomeMismatch { .. }));

        // On verification failure, preserve workspace artifacts for post-mortem inspection.
        ws.preserve_on_drop(true);
        assert!(ws.is_preserved());
    }

    // Verify artifacts survived TestWorkspace drop.
    assert!(
        preserved_dir.exists(),
        "preserved workspace directory must exist after drop"
    );
    assert!(
        preserved_obj.exists(),
        "preserved .o artifact must exist after drop"
    );
    assert!(
        preserved_exe.exists(),
        "preserved native executable must exist after drop"
    );

    // Clean up after verifying preservation so we leave no temp clutter behind.
    fs::remove_dir_all(&preserved_dir).expect("clean up preserved workspace");
    assert!(!preserved_dir.exists());
}
