//! Day 3 native compilation spike & full codegen/linker verification suite.
//!
//! Exercises the `njc_codegen` public API across Debug (`OptimizationLevel::None`)
//! and Release (`default<O2>`) profiles, verifying:
//! 1. Initial exit-42 program (`add i32 20, 22`) with `file`, `readelf` (`-h`,
//!    `-lW`, `-d`), `nm`, `objdump`, and clean-environment (`env_clear`) execution.
//! 2. Integer arithmetic (`add`, `sub`, `mul`, `sdiv`, `srem`) equivalence across
//!    Debug and Release.
//! 3. Helper function definition & invocation (`External` linkage + `noinline`)
//!    with native symbol and disassembly verification.
//! 4. Conditional branching (`icmp sgt` + `br i1` + `phi`) exercising both true
//!    and false paths across Debug and Release.
//! 5. Reproducible ELF64 relocatable object byte emission.
//! 6. Exhaustive failure-path, error-diagnostic (`Display`, `Error::source`),
//!    and stale-output removal coverage across all `njc_codegen` error variants.

use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::values::FunctionValue;
use inkwell::{IntPredicate, OptimizationLevel};
use njc_codegen::linker::LINUX_X86_64_INTERPRETER;
use njc_codegen::{
    CodegenError, LinkConfig, OptLevel, TargetConfig, compile_module_to_object, configure_module,
    create_target_machine, emit_object_bytes, emit_object_file, init_x86_target_once,
    link_executable, optimize_module, run_pass_pipeline, validate_linux_x86_64_triple,
    verify_module,
};

static TEMP_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

/// RAII temporary directory under `std::env::temp_dir()` removed on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir_name = format!("njc_spike_{label}_{}_{seq}", std::process::id());
        let path = std::env::temp_dir().join(dir_name);
        fs::create_dir_all(&path).expect("create temp directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_tool(program: &str, args: &[&str]) -> String {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap_or_else(|err| panic!("failed to invoke `{program}`: {err}"));
    assert!(
        output.status.success(),
        "`{program} {}` failed (status={:?})\nstdout:\n{}\nstderr:\n{}",
        args.join(" "),
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    String::from_utf8(output.stdout).expect("tool stdout is valid UTF-8")
}

fn has_defined_text_symbol(nm_output: &str, symbol: &str) -> bool {
    nm_output.lines().any(|line| {
        let mut parts = line.split_whitespace();
        let _addr = parts.next();
        let kind = parts.next();
        let name = parts.next();
        kind == Some("T") && name == Some(symbol)
    })
}

fn parse_dt_needed(readelf_d_output: &str) -> Vec<&str> {
    readelf_d_output
        .lines()
        .filter_map(|line| {
            if !line.contains("(NEEDED)") {
                return None;
            }
            let start = line.find('[')? + 1;
            let end = line[start..].find(']')? + start;
            Some(&line[start..end])
        })
        .collect()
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

fn compile_and_link(
    module: &Module<'_>,
    opt_level: OptLevel,
    label: &str,
) -> (TempDir, PathBuf, PathBuf) {
    let target_config =
        TargetConfig::host_linux_x86_64(opt_level).expect("host Linux x86-64 TargetConfig");
    let target_machine =
        create_target_machine(&target_config).expect("create Linux x86-64 TargetMachine");

    let temp_dir = TempDir::new(label);
    let obj_path = temp_dir.path().join(format!("{label}.o"));
    let exe_path = temp_dir.path().join(label);

    compile_module_to_object(module, &target_machine, opt_level, &obj_path)
        .expect("compile LLVM module to ELF64 object");

    let link_config = LinkConfig::with_clang(vec![obj_path.clone()], exe_path.clone());
    link_executable(&link_config).expect("link ELF64 object into native executable");

    (temp_dir, obj_path, exe_path)
}

fn assert_elf_object_and_executable(obj_path: &Path, exe_path: &Path, expected_symbols: &[&str]) {
    let obj_str = obj_path.to_str().expect("UTF-8 obj path");
    let exe_str = exe_path.to_str().expect("UTF-8 exe path");

    // 1. `file` inspection for relocatable object and executable.
    let obj_file = run_tool("file", &[obj_str]);
    assert!(
        obj_file.contains("ELF 64-bit")
            && obj_file.contains("relocatable")
            && obj_file.contains("x86-64"),
        "unexpected `file` output for object:\n{obj_file}"
    );

    let exe_file = run_tool("file", &[exe_str]);
    let exe_file_lower = exe_file.to_ascii_lowercase();
    assert!(
        exe_file.contains("ELF 64-bit")
            && exe_file.contains("x86-64")
            && exe_file_lower.contains("executable"),
        "unexpected `file` output for executable:\n{exe_file}"
    );

    // 2. `readelf -h` header inspection.
    let obj_readelf = run_tool("readelf", &["-h", obj_str]);
    assert!(
        obj_readelf.contains("ELF64")
            && obj_readelf.contains("X86-64")
            && obj_readelf.contains("REL"),
        "unexpected `readelf -h` for object:\n{obj_readelf}"
    );

    let exe_readelf = run_tool("readelf", &["-h", exe_str]);
    assert!(
        exe_readelf.contains("ELF64")
            && exe_readelf.contains("X86-64")
            && exe_readelf
                .lines()
                .any(|line| line.split_whitespace().take(2).eq(["Type:", "DYN"])),
        "unexpected `readelf -h` for executable:\n{exe_readelf}"
    );
    let program_headers = run_tool("readelf", &["-lW", exe_str]);
    assert!(program_headers.contains(&format!(
        "[Requesting program interpreter: {LINUX_X86_64_INTERPRETER}]"
    )));

    // 3. `nm -n --defined-only` native text symbols.
    let nm_output = run_tool("nm", &["-n", "--defined-only", exe_str]);
    for symbol in expected_symbols {
        assert!(
            has_defined_text_symbol(&nm_output, symbol),
            "expected defined text symbol `T {symbol}` in `nm` output:\n{nm_output}"
        );
    }

    // 4. `objdump -d` disassembly contains each native function label.
    let objdump_output = run_tool("objdump", &["-d", exe_str]);
    for symbol in expected_symbols {
        let label = format!("<{symbol}>:");
        assert!(
            objdump_output.contains(&label),
            "expected `{label}` in `objdump -d` output"
        );
    }

    // 5. Static `readelf -d` (DT_NEEDED) confirms zero LLVM or JavaScript engine dynamic dependencies.
    let dynamic_output = run_tool("readelf", &["-d", exe_str]);
    let needed_libs = parse_dt_needed(&dynamic_output);
    assert!(
        !needed_libs.is_empty(),
        "expected at least one DT_NEEDED shared library in `readelf -d` output:\n{dynamic_output}"
    );
    for soname in needed_libs {
        let soname_lower = soname.to_ascii_lowercase();
        for forbidden in [
            "llvm",
            "node",
            "v8",
            "javascriptcore",
            "quickjs",
            "spidermonkey",
            "mozjs",
        ] {
            assert!(
                !soname_lower.contains(forbidden),
                "unexpected `{forbidden}` DT_NEEDED dependency `{soname}` in `readelf -d` output:\n{dynamic_output}"
            );
        }
    }
}

fn run_isolated_executable(exe_path: &Path) -> i32 {
    let output = Command::new(exe_path)
        .env_clear()
        .output()
        .expect("execute standalone native executable in empty environment");
    output
        .status
        .code()
        .expect("native executable exited with status code (not signal)")
}

fn build_exit_42_module(context: &Context) -> Module<'_> {
    let module = context.create_module("njc_spike_exit_42");
    let i32_type = context.i32_type();
    let main_fn = module.add_function(
        "main",
        i32_type.fn_type(&[], false),
        Some(Linkage::External),
    );
    let entry = context.append_basic_block(main_fn, "entry");
    let builder = context.create_builder();
    builder.position_at_end(entry);

    let lhs = i32_type.const_int(20, false);
    let rhs = i32_type.const_int(22, false);
    let result = builder
        .build_int_add(lhs, rhs, "result")
        .expect("build add");
    builder.build_return(Some(&result)).expect("build ret");
    module
}

#[test]
fn exit_42_program_debug_and_release() {
    for (label, opt_level) in [
        ("exit42_debug", OptLevel::Debug),
        ("exit42_release", OptLevel::Release),
    ] {
        let context = Context::create();
        let module = build_exit_42_module(&context);
        let (_tmp, obj_path, exe_path) = compile_and_link(&module, opt_level, label);

        assert_elf_object_and_executable(&obj_path, &exe_path, &["main"]);
        let exit_code = run_isolated_executable(&exe_path);
        assert_eq!(exit_code, 42, "expected exit status 42 for {label}");
    }
}

#[test]
fn arithmetic_experiment_debug_and_release() {
    // Compute ((10 * 7) - 14) / 2 + (17 % 5) = (70 - 14) / 2 + 2 = 28 + 2 = 30.
    let run_profile = |label: &str, opt_level: OptLevel| -> i32 {
        let context = Context::create();
        let module = context.create_module("njc_spike_arithmetic");
        let i32_type = context.i32_type();
        let main_fn = module.add_function(
            "main",
            i32_type.fn_type(&[], false),
            Some(Linkage::External),
        );
        let entry = context.append_basic_block(main_fn, "entry");
        let builder = context.create_builder();
        builder.position_at_end(entry);

        let c10 = i32_type.const_int(10, false);
        let c7 = i32_type.const_int(7, false);
        let c14 = i32_type.const_int(14, false);
        let c2 = i32_type.const_int(2, false);
        let c17 = i32_type.const_int(17, false);
        let c5 = i32_type.const_int(5, false);

        let prod = builder.build_int_mul(c10, c7, "prod").expect("mul");
        let diff = builder.build_int_sub(prod, c14, "diff").expect("sub");
        let quot = builder
            .build_int_signed_div(diff, c2, "quot")
            .expect("sdiv");
        let rem = builder.build_int_signed_rem(c17, c5, "rem").expect("srem");
        let sum = builder.build_int_add(quot, rem, "sum").expect("add");
        builder.build_return(Some(&sum)).expect("ret");

        let (_tmp, obj_path, exe_path) = compile_and_link(&module, opt_level, label);
        assert_elf_object_and_executable(&obj_path, &exe_path, &["main"]);
        run_isolated_executable(&exe_path)
    };

    let debug_exit = run_profile("arith_debug", OptLevel::Debug);
    let release_exit = run_profile("arith_release", OptLevel::Release);
    assert_eq!(debug_exit, 30);
    assert_eq!(release_exit, 30);
    assert_eq!(debug_exit, release_exit);
}

#[test]
fn function_definition_and_invocation_debug_and_release() {
    // Helper `njc_spike_calc(a, b, c) = (a * b) + c`; `main()` calls `njc_spike_calc(6, 7, 5) = 47`.
    let run_profile = |label: &str, opt_level: OptLevel| -> i32 {
        let context = Context::create();
        let module = context.create_module("njc_spike_fn_call");
        let i32_type = context.i32_type();

        let calc_type =
            i32_type.fn_type(&[i32_type.into(), i32_type.into(), i32_type.into()], false);
        let calc_fn = module.add_function("njc_spike_calc", calc_type, Some(Linkage::External));
        add_noinline(&context, calc_fn);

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

        let (_tmp, obj_path, exe_path) = compile_and_link(&module, opt_level, label);
        assert_elf_object_and_executable(&obj_path, &exe_path, &["main", "njc_spike_calc"]);
        run_isolated_executable(&exe_path)
    };

    let debug_exit = run_profile("call_debug", OptLevel::Debug);
    let release_exit = run_profile("call_release", OptLevel::Release);
    assert_eq!(debug_exit, 47);
    assert_eq!(release_exit, 47);
    assert_eq!(debug_exit, release_exit);
}

#[test]
fn conditional_branching_debug_and_release() {
    // Helper `njc_spike_choose(x)`:
    //   if x > 10 { x + 5 } else { 20 - x }
    // `main()` calls `njc_spike_choose(15) + njc_spike_choose(4)` = 20 + 16 = 36.
    let run_profile = |label: &str, opt_level: OptLevel| -> i32 {
        let context = Context::create();
        let module = context.create_module("njc_spike_branch");
        let i32_type = context.i32_type();

        let choose_type = i32_type.fn_type(&[i32_type.into()], false);
        let choose_fn =
            module.add_function("njc_spike_choose", choose_type, Some(Linkage::External));
        add_noinline(&context, choose_fn);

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
            .expect("combine branch results");
        builder.build_return(Some(&combined)).expect("ret");

        let (_tmp, obj_path, exe_path) = compile_and_link(&module, opt_level, label);
        assert_elf_object_and_executable(&obj_path, &exe_path, &["main", "njc_spike_choose"]);
        run_isolated_executable(&exe_path)
    };

    let debug_exit = run_profile("branch_debug", OptLevel::Debug);
    let release_exit = run_profile("branch_release", OptLevel::Release);
    assert_eq!(debug_exit, 36);
    assert_eq!(release_exit, 36);
    assert_eq!(debug_exit, release_exit);
}

#[test]
fn reproducible_object_emission() {
    for opt_level in [OptLevel::Debug, OptLevel::Release] {
        let target_config = TargetConfig::host_linux_x86_64(opt_level).expect("host target");
        let target_machine = create_target_machine(&target_config).expect("target machine");

        let emit_once = || -> Vec<u8> {
            let context = Context::create();
            let module = build_exit_42_module(&context);
            configure_module(&module, &target_machine);
            verify_module(&module).expect("verify module");
            optimize_module(&module, &target_machine, opt_level).expect("optimize module");
            emit_object_bytes(&module, &target_machine).expect("emit object bytes")
        };

        let first = emit_once();
        let second = emit_once();
        assert!(
            first.starts_with(b"\x7fELF"),
            "emitted object bytes must start with ELF magic"
        );
        assert_eq!(
            first, second,
            "identical LLVM modules must emit byte-for-byte identical ELF64 objects ({opt_level:?})"
        );
    }
}

#[test]
fn target_config_and_validation_paths() {
    init_x86_target_once();
    init_x86_target_once();

    assert_eq!(OptLevel::Debug.llvm_level(), OptimizationLevel::None);
    assert_eq!(OptLevel::Release.llvm_level(), OptimizationLevel::Default);

    // Valid Linux x86-64 triples succeed.
    validate_linux_x86_64_triple("x86_64-pc-linux-gnu").expect("valid triple");
    let cfg = TargetConfig::new("x86_64-unknown-linux-gnu", OptLevel::Debug)
        .expect("TargetConfig::new valid triple");
    assert_eq!(cfg.triple, "x86_64-unknown-linux-gnu");
    assert_eq!(cfg.cpu, "x86-64");
    assert_eq!(cfg.features, "");
    assert_eq!(cfg.opt_level, OptLevel::Debug);

    // Unsupported architectures and OSes fail with UnsupportedTargetTriple.
    let wasm_err = validate_linux_x86_64_triple("wasm32-unknown-unknown")
        .expect_err("wasm32 triple must be rejected");
    assert!(matches!(
        wasm_err,
        CodegenError::UnsupportedTargetTriple { ref triple } if triple == "wasm32-unknown-unknown"
    ));

    let darwin_err = validate_linux_x86_64_triple("x86_64-apple-darwin")
        .expect_err("macOS triple must be rejected");
    assert!(matches!(
        darwin_err,
        CodegenError::UnsupportedTargetTriple { ref triple } if triple == "x86_64-apple-darwin"
    ));

    let aarch_err = TargetConfig::new("aarch64-unknown-linux-gnu", OptLevel::Debug)
        .expect_err("aarch64 triple must be rejected");
    assert!(matches!(
        aarch_err,
        CodegenError::UnsupportedTargetTriple { ref triple } if triple == "aarch64-unknown-linux-gnu"
    ));

    // Bypassing TargetConfig::new with an unsupported triple still fails validation.
    let bypassed_cfg = TargetConfig {
        triple: "aarch64-unknown-linux-gnu".to_string(),
        cpu: "generic".to_string(),
        features: String::new(),
        opt_level: OptLevel::Debug,
    };
    let bypassed_err = create_target_machine(&bypassed_cfg)
        .expect_err("create_target_machine must reject non-Linux x86-64 triples");
    assert!(matches!(
        bypassed_err,
        CodegenError::UnsupportedTargetTriple { ref triple }
            if triple == "aarch64-unknown-linux-gnu"
    ));

    // A lookalike architecture must be rejected before creating an LLVM target.
    let bad_cfg = TargetConfig {
        triple: "x86_64bogus-unknown-linux-gnu".to_string(),
        cpu: "generic".to_string(),
        features: String::new(),
        opt_level: OptLevel::Debug,
    };
    let lookup_err = create_target_machine(&bad_cfg)
        .expect_err("lookalike x86_64 architecture must be rejected");
    assert!(matches!(
        lookup_err,
        CodegenError::UnsupportedTargetTriple { ref triple }
            if triple == "x86_64bogus-unknown-linux-gnu"
    ));
}

#[test]
fn emit_and_pass_failure_paths() {
    let target_config = TargetConfig::host_linux_x86_64(OptLevel::Debug).expect("host target");
    let target_machine = create_target_machine(&target_config).expect("target machine");
    let temp_dir = TempDir::new("emit_errors");

    // 1. ModuleVerification: function with an unterminated basic block.
    {
        let context = Context::create();
        let module = context.create_module("invalid_unterminated");
        let i32_type = context.i32_type();
        let fn_val = module.add_function("broken", i32_type.fn_type(&[], false), None);
        let _unterminated_bb = context.append_basic_block(fn_val, "entry");

        let verify_err = verify_module(&module).expect_err("unterminated block must fail verify");
        assert!(matches!(
            verify_err,
            CodegenError::ModuleVerification { ref message } if !message.is_empty()
        ));

        let out_path = temp_dir.path().join("should_not_exist.o");
        let compile_err =
            compile_module_to_object(&module, &target_machine, OptLevel::Debug, &out_path)
                .expect_err("compile_module_to_object must reject invalid module");
        assert!(matches!(
            compile_err,
            CodegenError::ModuleVerification { .. }
        ));
        assert!(
            !out_path.exists(),
            "failed verification must not emit an object file"
        );
    }

    // 2. PassExecution: invalid New Pass Manager pipeline string.
    {
        let context = Context::create();
        let module = build_exit_42_module(&context);
        configure_module(&module, &target_machine);
        verify_module(&module).expect("valid module");

        let pass_err = run_pass_pipeline(&module, &target_machine, "njc-invalid-pass-xyz")
            .expect_err("invalid pass pipeline must fail");
        assert!(matches!(
            pass_err,
            CodegenError::PassExecution { ref pipeline, ref message }
                if pipeline == "njc-invalid-pass-xyz" && !message.is_empty()
        ));
    }

    // 3. InvalidOutputPath & OutputWrite on emit_object_file.
    {
        let context = Context::create();
        let module = build_exit_42_module(&context);
        configure_module(&module, &target_machine);
        verify_module(&module).expect("valid module");

        let empty_err = emit_object_file(&module, &target_machine, Path::new(""))
            .expect_err("empty output path must fail");
        assert!(matches!(empty_err, CodegenError::InvalidOutputPath { .. }));

        let dir_err = emit_object_file(&module, &target_machine, temp_dir.path())
            .expect_err("directory output path must fail");
        assert!(matches!(dir_err, CodegenError::InvalidOutputPath { .. }));

        let missing_parent = temp_dir.path().join("nonexistent_subdir").join("out.o");
        let write_err = emit_object_file(&module, &target_machine, &missing_parent)
            .expect_err("missing parent directory must fail with OutputWrite");
        assert!(matches!(
            write_err,
            CodegenError::OutputWrite { ref path, .. } if path == &missing_parent
        ));
    }
}

#[test]
fn linker_failure_paths_and_stale_output_removal() {
    let temp_dir = TempDir::new("linker_errors");
    let exe_path = temp_dir.path().join("out_exe");
    let bad_obj_path = temp_dir.path().join("corrupt.o");
    fs::write(&bad_obj_path, b"not-a-valid-elf-object").expect("write corrupt object");

    // 1. EmptyObjectList + stale-output removal.
    fs::write(&exe_path, b"stale-before-empty-obj").expect("seed stale output before empty list");
    assert!(
        exe_path.exists(),
        "stale binary must exist before EmptyObjectList"
    );
    let empty_cfg = LinkConfig::with_clang(Vec::new(), exe_path.clone());
    let empty_err = link_executable(&empty_cfg).expect_err("empty object list must fail");
    assert!(matches!(empty_err, CodegenError::EmptyObjectList));
    assert!(
        !exe_path.exists(),
        "EmptyObjectList must remove stale output binary at {}",
        exe_path.display()
    );

    // 2. InvalidOutputPath: empty path and existing directory.
    let empty_out_cfg = LinkConfig::with_clang(vec![bad_obj_path.clone()], PathBuf::new());
    let empty_out_err = link_executable(&empty_out_cfg).expect_err("empty output path must fail");
    assert!(matches!(
        empty_out_err,
        CodegenError::InvalidOutputPath { .. }
    ));

    let dir_out_cfg =
        LinkConfig::with_clang(vec![bad_obj_path.clone()], temp_dir.path().to_path_buf());
    let dir_out_err = link_executable(&dir_out_cfg).expect_err("directory output path must fail");
    assert!(matches!(
        dir_out_err,
        CodegenError::InvalidOutputPath { .. }
    ));

    // 3. LinkerSpawn: nonexistent linker binary + stale-output removal.
    fs::write(&exe_path, b"stale-before-spawn-fail").expect("seed stale output before spawn fail");
    assert!(
        exe_path.exists(),
        "stale binary must exist before LinkerSpawn"
    );
    let spawn_cfg = LinkConfig {
        linker: PathBuf::from("njc-nonexistent-linker-xyz"),
        object_paths: vec![bad_obj_path.clone()],
        output_path: exe_path.clone(),
    };
    let spawn_err = link_executable(&spawn_cfg).expect_err("missing linker binary must fail");
    assert!(matches!(
        spawn_err,
        CodegenError::LinkerSpawn { ref linker, .. }
            if linker == Path::new("njc-nonexistent-linker-xyz")
    ));
    assert!(
        !exe_path.exists(),
        "LinkerSpawn failure must remove stale output binary at {}",
        exe_path.display()
    );

    // 4. LinkerFailed + stale-output removal: pre-create a stale binary at `exe_path`,
    //    link the corrupt `.o`, and verify `LinkerFailed` with stderr AND `!exe_path.exists()`.
    fs::write(&exe_path, b"stale-binary-content").expect("seed stale output file");
    assert!(exe_path.exists(), "stale binary must exist before link");

    let fail_cfg = LinkConfig::with_clang(vec![bad_obj_path], exe_path.clone());
    let fail_err = link_executable(&fail_cfg).expect_err("corrupt object must fail linking");
    match fail_err {
        CodegenError::LinkerFailed {
            ref linker,
            status_code,
            ref stderr,
        } => {
            assert_eq!(linker, Path::new("clang"));
            assert!(
                status_code.is_some(),
                "clang link failure must report a non-zero exit code"
            );
            assert!(
                !stderr.trim().is_empty(),
                "clang link failure must capture non-empty stderr"
            );
        }
        other => panic!("expected CodegenError::LinkerFailed, got {other:?}"),
    }
    assert!(
        !exe_path.exists(),
        "failed link must remove stale output binary at {}",
        exe_path.display()
    );
}

#[test]
fn codegen_error_display_and_source_coverage() {
    let variants: Vec<(CodegenError, bool)> = vec![
        (
            CodegenError::UnsupportedTargetTriple {
                triple: "wasm32-unknown-unknown".into(),
            },
            false,
        ),
        (
            CodegenError::TargetLookup {
                triple: "aarch64-unknown-linux-gnu".into(),
                message: "target not registered".into(),
            },
            false,
        ),
        (
            CodegenError::ModuleVerification {
                message: "basic block missing terminator".into(),
            },
            false,
        ),
        (
            CodegenError::PassExecution {
                pipeline: "bad-pass".into(),
                message: "unknown pass name".into(),
            },
            false,
        ),
        (
            CodegenError::ObjectEmission {
                message: "inline asm error".into(),
            },
            false,
        ),
        (
            CodegenError::InvalidOutputPath {
                path: PathBuf::from("/tmp/dir"),
                reason: "output path is a directory",
            },
            false,
        ),
        (
            CodegenError::OutputWrite {
                path: PathBuf::from("/nonexistent/out.o"),
                source: io::Error::new(io::ErrorKind::NotFound, "no such file"),
            },
            true,
        ),
        (CodegenError::EmptyObjectList, false),
        (
            CodegenError::LinkerSpawn {
                linker: PathBuf::from("njc-missing-ld"),
                source: io::Error::new(io::ErrorKind::NotFound, "not found"),
            },
            true,
        ),
        (
            CodegenError::LinkerFailed {
                linker: PathBuf::from("clang"),
                status_code: Some(1),
                stderr: "undefined reference to `foo`".into(),
            },
            false,
        ),
        (
            CodegenError::LinkerFailed {
                linker: PathBuf::from("clang"),
                status_code: None,
                stderr: "terminated by signal".into(),
            },
            false,
        ),
    ];

    for (err, expect_source) in variants {
        let display = err.to_string();
        let debug = format!("{err:?}");
        assert!(!display.is_empty(), "Display must be non-empty for {debug}");
        assert!(!debug.is_empty());
        assert_eq!(
            err.source().is_some(),
            expect_source,
            "unexpected Error::source() presence for {debug}"
        );
    }
}
