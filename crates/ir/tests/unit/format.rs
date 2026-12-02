use njc_diagnostics::Span;
use njc_diagnostics::source::SourceId;

use crate::{
    BinaryArithOp, BlockId, HostOp, Instruction, IrFunction, IrProgram, Terminator, ValueCategory,
    ValueId, format_f64, format_program,
};

#[test]
fn format_f64_preserves_special_values_and_nan_payloads() {
    assert_eq!(format_f64(0.0), "0");
    assert_eq!(format_f64(-0.0), "-0.0");
    assert_eq!(format_f64(f64::INFINITY), "inf");
    assert_eq!(format_f64(f64::NEG_INFINITY), "-inf");
    assert_eq!(format_f64(f64::NAN), "nan");

    let payload_nan = f64::from_bits(0x7ff8_0000_0000_0042);
    assert_eq!(format_f64(payload_nan), "nan(0x7ff8000000000042)");

    let neg_nan = f64::from_bits(0xfff8_0000_0000_0000);
    assert_eq!(format_f64(neg_nan), "nan(0xfff8000000000000)");

    assert_eq!(format_f64(42.5), "42.5");
}

#[test]
fn format_program_is_deterministic_and_includes_spans() {
    let build = || {
        let mut func = IrFunction::new("main");
        let v0 = func.alloc_value(ValueCategory::Number);
        let v1 = func.alloc_value(ValueCategory::Number);
        let v2 = func.alloc_value(ValueCategory::Number);
        let v3 = func.alloc_value(ValueCategory::Dynamic);

        func.push_inst(
            BlockId::ENTRY,
            Instruction::NumberConst {
                result: v0,
                value: 20.0,
                span: Some(Span::new(14, 16)),
            },
        );
        func.push_inst(
            BlockId::ENTRY,
            Instruction::NumberConst {
                result: v1,
                value: 22.0,
                span: Some(Span::new(19, 21)),
            },
        );
        func.push_inst(
            BlockId::ENTRY,
            Instruction::NumberBinary {
                result: v2,
                op: BinaryArithOp::Add,
                lhs: v0,
                rhs: v1,
                span: Some(Span::new(14, 21)),
            },
        );
        func.push_inst(
            BlockId::ENTRY,
            Instruction::HostCall {
                result: Some(v3),
                op: HostOp::ConsoleLog,
                args: vec![v2],
                span: Some(Span::new(2, 22)),
            },
        );
        func.set_terminator(
            BlockId::ENTRY,
            Terminator::ReturnNormal {
                value: Some(v3),
                span: Some(Span::new(2, 22)),
            },
        );

        IrProgram::new(SourceId::new(0), func)
    };

    let prog = build();
    let first = format_program(&prog);
    let second = prog.to_string();
    assert_eq!(first, second);

    let expected = "\
source #0
fn main() {
bb0:
  %0: number = const.f64 20 @14..16
  %1: number = const.f64 22 @19..21
  %2: number = add.f64 %0, %1 @14..21
  %3: dynamic = host console.log(%2) @2..22
  ret %3 @2..22
}";
    assert_eq!(first, expected);
}

#[test]
fn format_handles_multi_arg_void_host_call_void_return_and_malformed_ir() {
    let mut func = IrFunction::new("edge");
    let v0 = func.alloc_value(ValueCategory::Number);
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v0,
            value: -0.0,
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: None,
            op: HostOp::ConsoleLog,
            args: vec![v0, ValueId::new(99)],
            span: None,
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: ValueId::new(99),
            value: 1.0,
            span: None,
        },
    );

    let formatted = func.to_string();
    let expected = "\
fn edge() {
bb0:
  %0: number = const.f64 -0.0
  host console.log(%0, %99)
  %99: ? = const.f64 1
  <missing terminator>
}";
    assert_eq!(formatted, expected);

    // Also cover void ReturnNormal without value.
    func.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );
    assert!(func.to_string().contains("\n  ret\n"));
}
