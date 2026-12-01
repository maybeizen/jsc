//! Week 1 native ELF compilation proof of concept (ADR 0003).
//!
//! Lowers a minimal LLVM IR module (`njc_poc_compute(i64, i64) -> i64` and
//! `main() -> i32`), emits a Linux x86-64 PIC ELF64 relocatable object file,
//! links it into a standalone native executable via `clang`, and verifies the
//! resulting object and binary using `readelf` (`-h`, `-lW`, `-d`), `nm`, and isolated
//! (`env_clear`) execution under both Debug (`None`) and Release (`default<O2>`)
//! profiles.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};

use inkwell::AddressSpace;
use inkwell::OptimizationLevel;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::context::Context;
use inkwell::module::Linkage;
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine,
};
use njc_codegen::linker::LINUX_X86_64_INTERPRETER;
use njc_codegen::{LinkConfig, link_executable};

static INIT_X86_TARGET: Once = Once::new();
static TEMP_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

fn init_x86_target_once() {
    INIT_X86_TARGET.call_once(|| {
        Target::initialize_x86(&InitializationConfig::default());
    });
}

/// RAII temporary directory under `std::env::temp_dir()` that cleans up on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir_name = format!("njc_elf_poc_{label}_{}_{seq}", std::process::id());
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

fn assert_no_fast_math(ir: &str) {
    // Check function attributes and IR text for prohibited fast-math markers.
    for forbidden in [
        "unsafe-fp-math",
        "no-nans-fp-math",
        "no-infs-fp-math",
        "no-signed-zeros-fp-math",
        "approx-func-fp-math",
    ] {
        assert!(
            !ir.contains(forbidden),
            "unexpected fast-math attribute `{forbidden}` in IR:\n{ir}"
        );
    }
}

fn build_link_and_verify_poc(
    profile_name: &str,
    opt_level: OptimizationLevel,
    run_o2_passes: bool,
) {
    init_x86_target_once();

    let triple = TargetMachine::get_default_triple();
    let triple_str = triple.as_str().to_string_lossy();
    assert!(
        triple_str.starts_with("x86_64") && triple_str.contains("linux"),
        "expected Linux x86-64 host triple, got `{triple_str}`"
    );

    let target = Target::from_triple(&triple).expect("resolve LLVM target from triple");
    let target_machine = target
        .create_target_machine(
            &triple,
            "x86-64",
            "",
            opt_level,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .expect("create x86-64 PIC TargetMachine");

    let context = Context::create();
    let module = context.create_module("njc_native_elf_poc");
    module.set_triple(&triple);
    module.set_data_layout(&target_machine.get_target_data().get_data_layout());

    let i32_type = context.i32_type();
    let i64_type = context.i64_type();
    let ptr_type = context.ptr_type(AddressSpace::default());

    // Declare libc `printf(const char*, ...) -> i32`.
    let printf_type = i32_type.fn_type(&[ptr_type.into()], true);
    let printf_fn = module.add_function("printf", printf_type, Some(Linkage::External));

    // Define `njc_poc_compute(i64 %a, i64 %b) -> i64 { return a + b; }`.
    // External linkage + `noinline` ensures the native symbol is preserved even under O2.
    let compute_type = i64_type.fn_type(&[i64_type.into(), i64_type.into()], false);
    let compute_fn = module.add_function("njc_poc_compute", compute_type, Some(Linkage::External));
    let noinline_kind = Attribute::get_named_enum_kind_id("noinline");
    assert_ne!(
        noinline_kind, 0,
        "LLVM `noinline` enum attribute must exist"
    );
    let noinline_attr = context.create_enum_attribute(noinline_kind, 0);
    compute_fn.add_attribute(AttributeLoc::Function, noinline_attr);

    let builder = context.create_builder();
    let compute_entry = context.append_basic_block(compute_fn, "entry");
    builder.position_at_end(compute_entry);
    let param_a = compute_fn
        .get_nth_param(0)
        .expect("param 0")
        .into_int_value();
    let param_b = compute_fn
        .get_nth_param(1)
        .expect("param 1")
        .into_int_value();
    let sum = builder
        .build_int_add(param_a, param_b, "sum")
        .expect("build int add");
    builder.build_return(Some(&sum)).expect("build return");

    // Define `main() -> i32 { printf("%lld\n", njc_poc_compute(40, 2)); return 0; }`.
    let main_type = i32_type.fn_type(&[], false);
    let main_fn = module.add_function("main", main_type, Some(Linkage::External));
    let main_entry = context.append_basic_block(main_fn, "entry");
    builder.position_at_end(main_entry);

    let arg_40 = i64_type.const_int(40, false);
    let arg_2 = i64_type.const_int(2, false);
    let call_result = builder
        .build_call(compute_fn, &[arg_40.into(), arg_2.into()], "res")
        .expect("call njc_poc_compute")
        .try_as_basic_value()
        .basic()
        .expect("njc_poc_compute returns i64");

    let fmt_str = builder
        .build_global_string_ptr("%lld\n", "fmt")
        .expect("build format string");
    builder
        .build_call(
            printf_fn,
            &[fmt_str.as_pointer_value().into(), call_result.into()],
            "printf_call",
        )
        .expect("call printf");

    builder
        .build_return(Some(&i32_type.const_int(0, false)))
        .expect("build main return");

    // Verify module before optimization / emission (ADR 0003 §2).
    module
        .verify()
        .expect("LLVM module must verify before optimization");

    if run_o2_passes {
        let pass_options = PassBuilderOptions::create();
        pass_options.set_verify_each(true);
        module
            .run_passes("default<O2>", &target_machine, pass_options)
            .expect("New Pass Manager default<O2> pipeline");
        module
            .verify()
            .expect("LLVM module must verify after default<O2>");
    }

    let ir_text = module.print_to_string().to_string();
    assert_no_fast_math(&ir_text);

    // Emit ELF64 relocatable object via memory buffer (ADR 0003 §4).
    let obj_buffer = target_machine
        .write_to_memory_buffer(&module, FileType::Object)
        .expect("emit ELF relocatable object to memory buffer");

    let temp_dir = TempDir::new(profile_name);
    let temp_dir_path = temp_dir.path().to_path_buf();
    let obj_path = temp_dir.path().join("poc.o");
    let exe_path = temp_dir.path().join("poc");

    fs::write(&obj_path, obj_buffer.as_slice()).expect("write object file");

    // Link the object with the production linker (ADR 0003 §5).
    let link_config = LinkConfig::with_clang(vec![obj_path.clone()], exe_path.clone());
    link_executable(&link_config).expect("link standalone PIE");

    // 1. Verify relocatable object ELF header via `readelf -h <obj.o>`.
    let obj_path_str = obj_path.to_str().expect("UTF-8 obj path");
    let exe_path_str = exe_path.to_str().expect("UTF-8 exe path");

    let obj_readelf = run_tool("readelf", &["-h", obj_path_str]);
    assert!(
        obj_readelf.contains("ELF64"),
        "expected ELF64 in obj readelf:\n{obj_readelf}"
    );
    assert!(
        obj_readelf.contains("X86-64"),
        "expected X86-64 in obj readelf:\n{obj_readelf}"
    );
    assert!(
        obj_readelf.contains("REL"),
        "expected REL in obj readelf:\n{obj_readelf}"
    );

    // 2. Verify executable ELF header via `readelf -h <exe>`.
    let exe_readelf = run_tool("readelf", &["-h", exe_path_str]);
    assert!(
        exe_readelf.contains("ELF64"),
        "expected ELF64 in exe readelf:\n{exe_readelf}"
    );
    assert!(
        exe_readelf.contains("X86-64"),
        "expected X86-64 in exe readelf:\n{exe_readelf}"
    );
    assert!(
        exe_readelf
            .lines()
            .any(|line| line.split_whitespace().take(2).eq(["Type:", "DYN"])),
        "expected executable ELF type DYN:\n{exe_readelf}"
    );
    let program_headers = run_tool("readelf", &["-lW", exe_path_str]);
    assert!(program_headers.contains(&format!(
        "[Requesting program interpreter: {LINUX_X86_64_INTERPRETER}]"
    )));

    // 3. Verify defined text symbols via `nm -n --defined-only <exe>`.
    let nm_output = run_tool("nm", &["-n", "--defined-only", exe_path_str]);
    assert!(
        has_defined_text_symbol(&nm_output, "main"),
        "expected defined text symbol `T main` in nm output:\n{nm_output}"
    );
    assert!(
        has_defined_text_symbol(&nm_output, "njc_poc_compute"),
        "expected defined text symbol `T njc_poc_compute` in nm output:\n{nm_output}"
    );

    // 4. Verify dynamic dependencies statically via `readelf -d <exe>` (DT_NEEDED; zero LLVM or JS engine refs).
    let dynamic_output = run_tool("readelf", &["-d", exe_path_str]);
    let needed_libs = parse_dt_needed(&dynamic_output);
    assert!(
        !needed_libs.is_empty(),
        "expected at least one DT_NEEDED shared library in `readelf -d` output:\n{dynamic_output}"
    );
    for soname in &needed_libs {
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

    // 5. Execute standalone native ELF binary in a completely clean environment.
    let run_output = Command::new(&exe_path)
        .env_clear()
        .output()
        .expect("execute standalone native ELF binary");
    assert_eq!(
        run_output.status.code(),
        Some(0),
        "native executable failed (status={:?})\nstderr:\n{}",
        run_output.status.code(),
        String::from_utf8_lossy(&run_output.stderr),
    );
    assert_eq!(
        String::from_utf8_lossy(&run_output.stdout),
        "42\n",
        "unexpected stdout from native executable"
    );

    println!("=== [{profile_name}] readelf -h poc.o ===\n{obj_readelf}");
    println!("=== [{profile_name}] readelf -h poc ===\n{exe_readelf}");
    println!("=== [{profile_name}] readelf -lW poc ===\n{program_headers}");
    println!("=== [{profile_name}] nm -n --defined-only poc (filtered) ===");
    for line in nm_output.lines() {
        if line.contains(" main") || line.contains(" njc_poc_compute") {
            println!("  {line}");
        }
    }
    println!("=== [{profile_name}] readelf -d poc (DT_NEEDED) ===\n{needed_libs:?}");
    println!(
        "=== [{profile_name}] clean-env execution: exit={:?}, stdout={:?} ===",
        run_output.status.code(),
        String::from_utf8_lossy(&run_output.stdout)
    );

    // Verify RAII cleanup deletes the temporary directory on drop.
    drop(temp_dir);
    assert!(
        !temp_dir_path.exists(),
        "TempDir RAII guard failed to clean up {}",
        temp_dir_path.display()
    );
}

#[test]
fn native_elf_poc_debug_unoptimized() {
    build_link_and_verify_poc("debug", OptimizationLevel::None, false);
}

#[test]
fn native_elf_poc_release_o2() {
    build_link_and_verify_poc("release", OptimizationLevel::Default, true);
}
