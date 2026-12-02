use inkwell::context::Context;
use njc_diagnostics::source::SourceId;
use njc_ir::{
    BinaryArithOp, BlockId, HostOp, Instruction, IrFunction, IrProgram, Terminator, ValueCategory,
};

use super::*;
use crate::{OptLevel, create_target_machine, optimize_module};

const FORBIDDEN_FAST_MATH_TOKENS: &[&str] = &[
    " fast ",
    " nnan ",
    " ninf ",
    " nsz ",
    " reassoc ",
    " arcp ",
    " contract ",
    " afn ",
    "unsafe-fp-math",
    "no-nans-fp-math",
    "no-infs-fp-math",
    "no-signed-zeros-fp-math",
    "approx-func-fp-math",
];

fn assert_strict_ieee754_ir(ir: &str) {
    for forbidden in FORBIDDEN_FAST_MATH_TOKENS {
        assert!(
            !ir.contains(forbidden),
            "forbidden fast-math token `{forbidden}` found in LLVM IR:\n{ir}"
        );
    }
}

fn build_console_log_sum_program() -> IrProgram {
    let mut func = IrFunction::new("main");
    let v0 = func.alloc_value(ValueCategory::Number);
    let v1 = func.alloc_value(ValueCategory::Number);
    let v2 = func.alloc_value(ValueCategory::Number);
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v0,
            value: 20.0,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v1,
            value: 22.0,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: v2,
            op: BinaryArithOp::Add,
            lhs: v0,
            rhs: v1,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: None,
            op: HostOp::ConsoleLog,
            args: vec![v2],
            span: None,
        },
    );
    func.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );
    IrProgram::new(SourceId::new(0), func)
}

#[test]
fn rejects_malformed_ir_with_ir_verification_error() {
    let cfg = TargetConfig::host_linux_x86_64(OptLevel::Debug).expect("host config");
    let machine = create_target_machine(&cfg).expect("target machine");
    let context = Context::create();

    // Missing terminator in bb0 must fail verification before lowering.
    let func = IrFunction::new("main");
    let bad_program = IrProgram::new(SourceId::new(0), func);

    let err = lower_ir_to_module(&context, &bad_program, &cfg, &machine)
        .expect_err("malformed IR must be rejected");
    assert!(matches!(
        err,
        CodegenError::IrVerification { ref details }
            if details.contains("missing a terminator")
    ));
}

#[test]
fn lowers_console_log_sum_without_fast_math_in_debug_and_release() {
    let program = build_console_log_sum_program();

    for opt_level in [OptLevel::Debug, OptLevel::Release] {
        let cfg = TargetConfig::host_linux_x86_64(opt_level).expect("host config");
        let machine = create_target_machine(&cfg).expect("target machine");
        let context = Context::create();

        let module =
            lower_ir_to_module(&context, &program, &cfg, &machine).expect("lower valid IR program");

        let pre_opt_ir = module.print_to_string().to_string();
        assert_strict_ieee754_ir(&pre_opt_ir);
        assert!(
            pre_opt_ir.contains("@njc_rt_abi_v1"),
            "expected @njc_rt_abi_v1 in pre-opt IR:\n{pre_opt_ir}"
        );
        assert!(
            pre_opt_ir.contains("@njc_rt_number_exp"),
            "expected @njc_rt_number_exp declaration in pre-opt IR:\n{pre_opt_ir}"
        );

        optimize_module(&module, &machine, opt_level).expect("optimize module");

        let ir = module.print_to_string().to_string();
        assert_strict_ieee754_ir(&ir);
        assert!(ir.contains("nounwind"), "expected nounwind in IR:\n{ir}");
        assert!(
            ir.contains("@njc_rt_init"),
            "expected @njc_rt_init in IR:\n{ir}"
        );
        assert!(
            ir.contains("@njc_rt_console_log"),
            "expected @njc_rt_console_log in IR:\n{ir}"
        );
        // 42.0f64.to_bits() == 0x4045_0000_0000_0000 == 4631107791820423168.
        assert!(
            ir.contains("4631107791820423168"),
            "expected bit-exact 42.0 payload in IR:\n{ir}"
        );
    }
}

#[test]
fn lowers_special_floats_all_binary_ops_and_console_log_variants() {
    let mut func = IrFunction::new("main");
    let neg_zero = func.alloc_value(ValueCategory::Number);
    let pos_inf = func.alloc_value(ValueCategory::Number);
    let neg_inf = func.alloc_value(ValueCategory::Number);
    let payload_nan = func.alloc_value(ValueCategory::Number);
    let exp = func.alloc_value(ValueCategory::Number);
    let sum = func.alloc_value(ValueCategory::Number);
    let diff = func.alloc_value(ValueCategory::Number);
    let prod = func.alloc_value(ValueCategory::Number);
    let quot = func.alloc_value(ValueCategory::Number);
    let rem = func.alloc_value(ValueCategory::Number);
    let log_res = func.alloc_value(ValueCategory::Dynamic);

    // Distinct quiet NaN payload to verify bit-exact constant materialization.
    let custom_nan = f64::from_bits(0x7FF8_0000_0000_1234);

    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: neg_zero,
            value: -0.0,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: pos_inf,
            value: f64::INFINITY,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: neg_inf,
            value: f64::NEG_INFINITY,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: payload_nan,
            value: custom_nan,
            span: None,
        },
    );

    // Start with Exp so downstream arithmetic uses a runtime SSA double (not constant-folded).
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: exp,
            op: BinaryArithOp::Exp,
            lhs: payload_nan,
            rhs: neg_inf,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: sum,
            op: BinaryArithOp::Add,
            lhs: exp,
            rhs: pos_inf,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: diff,
            op: BinaryArithOp::Sub,
            lhs: sum,
            rhs: neg_inf,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: prod,
            op: BinaryArithOp::Mul,
            lhs: diff,
            rhs: payload_nan,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: quot,
            op: BinaryArithOp::Div,
            lhs: prod,
            rhs: neg_zero,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: rem,
            op: BinaryArithOp::Rem,
            lhs: quot,
            rhs: pos_inf,
            span: None,
        },
    );

    // 0-arg console.log with Some(Dynamic) result.
    func.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: Some(log_res),
            op: HostOp::ConsoleLog,
            args: vec![],
            span: None,
        },
    );
    // Multi-arg console.log mixing Number and Dynamic values.
    func.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: None,
            op: HostOp::ConsoleLog,
            args: vec![neg_zero, rem, log_res],
            span: None,
        },
    );
    func.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );

    let program = IrProgram::new(SourceId::new(0), func);
    let cfg = TargetConfig::host_linux_x86_64(OptLevel::Debug).expect("host config");
    let machine = create_target_machine(&cfg).expect("target machine");
    let context = Context::create();

    let module = lower_ir_to_module(&context, &program, &cfg, &machine)
        .expect("lower full arithmetic and host-call program");
    let debug_ir = module.print_to_string().to_string();

    assert_strict_ieee754_ir(&debug_ir);
    assert!(
        debug_ir.contains("+nan(0x1234)"),
        "expected exact NaN payload bits in IR:\n{debug_ir}"
    );
    // (-0.0f64).to_bits() as i64 == -9223372036854775808 (0x8000_0000_0000_0000).
    assert!(
        debug_ir.contains("-9223372036854775808"),
        "expected bit-exact -0.0 payload in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("call double @njc_rt_number_exp"),
        "expected njc_rt_number_exp call in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("fadd double"),
        "expected fadd in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("fsub double"),
        "expected fsub in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("fmul double"),
        "expected fmul in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("fdiv double"),
        "expected fdiv in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("frem double"),
        "expected frem in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("call i32 @njc_rt_console_log(ptr null, i64 0)"),
        "expected 0-arg console.log call in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("[3 x { i64, i64 }]"),
        "expected 3-arg JsValue array in IR:\n{debug_ir}"
    );
    assert!(
        debug_ir.contains("{ i64, i64 } zeroinitializer"),
        "expected TAG_UNDEFINED dynamic value in IR:\n{debug_ir}"
    );

    // Also verify Release optimization preserves strict IEEE-754 invariants.
    let rel_cfg = TargetConfig::host_linux_x86_64(OptLevel::Release).expect("release config");
    let rel_machine = create_target_machine(&rel_cfg).expect("release target machine");
    optimize_module(&module, &rel_machine, OptLevel::Release).expect("optimize O2");
    let rel_ir = module.print_to_string().to_string();
    assert_strict_ieee754_ir(&rel_ir);
    assert!(
        rel_ir.contains("@njc_rt_number_exp"),
        "expected @njc_rt_number_exp preserved in O2 IR:\n{rel_ir}"
    );
}
