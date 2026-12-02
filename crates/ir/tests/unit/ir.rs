use njc_diagnostics::Span;
use njc_diagnostics::source::SourceId;

use crate::{
    BasicBlock, BinaryArithOp, BlockId, HostOp, Instruction, IrFunction, IrProgram, Terminator,
    ValueCategory, ValueId,
};

#[test]
fn value_and_block_ids_display_and_accessors() {
    let v = ValueId::new(7);
    assert_eq!(v.as_u32(), 7);
    assert_eq!(v.index(), 7);
    assert_eq!(v.to_string(), "%7");

    assert_eq!(BlockId::ENTRY.as_u32(), 0);
    assert_eq!(BlockId::ENTRY.index(), 0);
    assert_eq!(BlockId::ENTRY.to_string(), "bb0");

    let b = BlockId::new(3);
    assert_eq!(b.as_u32(), 3);
    assert_eq!(b.index(), 3);
    assert_eq!(b.to_string(), "bb3");
}

#[test]
fn categories_and_ops_display() {
    assert_eq!(ValueCategory::Number.to_string(), "number");
    assert_eq!(ValueCategory::Dynamic.to_string(), "dynamic");

    assert_eq!(BinaryArithOp::Add.to_string(), "add.f64");
    assert_eq!(BinaryArithOp::Sub.to_string(), "sub.f64");
    assert_eq!(BinaryArithOp::Mul.to_string(), "mul.f64");
    assert_eq!(BinaryArithOp::Div.to_string(), "div.f64");
    assert_eq!(BinaryArithOp::Rem.to_string(), "rem.f64");
    assert_eq!(BinaryArithOp::Exp.to_string(), "exp.f64");

    assert_eq!(HostOp::ConsoleLog.to_string(), "console.log");
}

#[test]
fn function_builder_allocates_and_populates_blocks() {
    let mut func = IrFunction::new("main");
    assert_eq!(func.name, "main");
    assert_eq!(func.blocks.len(), 1);
    assert_eq!(func.blocks[0], BasicBlock::new(BlockId::ENTRY));

    let v0 = func.alloc_value(ValueCategory::Number);
    let v1 = func.alloc_value(ValueCategory::Number);
    let v2 = func.alloc_value(ValueCategory::Number);
    let v3 = func.alloc_value(ValueCategory::Dynamic);
    assert_eq!(v0, ValueId::new(0));
    assert_eq!(v3, ValueId::new(3));

    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v0,
            value: 20.0,
            span: Some(Span::new(0, 2)),
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v1,
            value: 22.0,
            span: Some(Span::new(5, 7)),
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: v2,
            op: BinaryArithOp::Add,
            lhs: v0,
            rhs: v1,
            span: Some(Span::new(0, 7)),
        },
    );
    func.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: Some(v3),
            op: HostOp::ConsoleLog,
            args: vec![v2],
            span: None,
        },
    );
    func.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: Some(v3),
            span: None,
        },
    );

    let program = IrProgram::new(SourceId::new(0), func);
    assert_eq!(program.source_id, SourceId::new(0));
    assert_eq!(program.entry.blocks[0].instructions.len(), 4);
    assert!(program.entry.blocks[0].terminator.is_some());
}
