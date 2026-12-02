use njc_diagnostics::source::SourceId;

use crate::{
    BasicBlock, BinaryArithOp, BlockId, HostOp, Instruction, IrFunction, IrProgram, Terminator,
    ValueCategory, ValueId, VerifyError, verify_program,
};

fn empty_program() -> IrProgram {
    IrProgram::new(SourceId::new(0), IrFunction::new("main"))
}

#[test]
fn valid_program_with_all_instruction_forms_passes() {
    let mut prog = empty_program();
    let v0 = prog.entry.alloc_value(ValueCategory::Number);
    let v1 = prog.entry.alloc_value(ValueCategory::Number);
    let v2 = prog.entry.alloc_value(ValueCategory::Number);
    let v3 = prog.entry.alloc_value(ValueCategory::Dynamic);

    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v0,
            value: 20.0,
            span: None,
        },
    );
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v1,
            value: 22.0,
            span: None,
        },
    );
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: v2,
            op: BinaryArithOp::Add,
            lhs: v0,
            rhs: v1,
            span: None,
        },
    );
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: Some(v3),
            op: HostOp::ConsoleLog,
            args: vec![v2],
            span: None,
        },
    );
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: None,
            op: HostOp::ConsoleLog,
            args: vec![],
            span: None,
        },
    );
    prog.entry.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: Some(v3),
            span: None,
        },
    );

    assert_eq!(verify_program(&prog), Ok(()));
}

#[test]
fn valid_void_return_passes() {
    let mut prog = empty_program();
    prog.entry.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );
    assert_eq!(verify_program(&prog), Ok(()));
}

#[test]
fn missing_entry_block_is_reported() {
    let mut prog = empty_program();
    prog.entry.blocks.clear();
    let errs = verify_program(&prog).unwrap_err();
    assert_eq!(errs, vec![VerifyError::MissingEntryBlock]);
    assert_eq!(errs[0].to_string(), "function is missing entry block bb0");
}

#[test]
fn block_id_mismatch_is_reported() {
    let mut prog = empty_program();
    prog.entry.blocks[0].id = BlockId::new(4);
    prog.entry.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );
    let errs = verify_program(&prog).unwrap_err();
    assert_eq!(
        errs,
        vec![VerifyError::BlockIdMismatch {
            index: 0,
            actual: BlockId::new(4),
        }]
    );
    assert_eq!(
        errs[0].to_string(),
        "block at index 0 has mismatched id bb4"
    );
}

#[test]
fn missing_terminator_is_reported() {
    let prog = empty_program();
    let errs = verify_program(&prog).unwrap_err();
    assert_eq!(
        errs,
        vec![VerifyError::MissingTerminator {
            block: BlockId::ENTRY,
        }]
    );
    assert_eq!(errs[0].to_string(), "block bb0 is missing a terminator");
}

#[test]
fn duplicate_value_id_is_reported() {
    let mut prog = empty_program();
    let v0 = prog.entry.alloc_value(ValueCategory::Number);
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v0,
            value: 1.0,
            span: None,
        },
    );
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: v0,
            value: 2.0,
            span: None,
        },
    );
    prog.entry.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );
    let errs = verify_program(&prog).unwrap_err();
    assert_eq!(
        errs,
        vec![VerifyError::DuplicateValueId {
            value: v0,
            block: BlockId::ENTRY,
        }]
    );
    assert_eq!(
        errs[0].to_string(),
        "value %0 defined multiple times (in bb0)"
    );
}

#[test]
fn undefined_value_in_result_operand_and_return_is_reported_without_panic() {
    let mut prog = empty_program();
    let oob = ValueId::new(99);
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: oob,
            value: 1.0,
            span: None,
        },
    );
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: oob,
            op: BinaryArithOp::Sub,
            lhs: oob,
            rhs: oob,
            span: None,
        },
    );
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: Some(oob),
            op: HostOp::ConsoleLog,
            args: vec![oob],
            span: None,
        },
    );
    prog.entry.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: Some(oob),
            span: None,
        },
    );

    let errs = verify_program(&prog).unwrap_err();
    assert_eq!(errs.len(), 7);
    assert!(errs.iter().all(|e| {
        *e == VerifyError::UndefinedValue {
            value: oob,
            block: BlockId::ENTRY,
        }
    }));
    assert_eq!(errs[0].to_string(), "undefined value %99 referenced in bb0");
}

#[test]
fn use_before_definition_is_reported_for_binary_host_and_return() {
    let mut prog = empty_program();
    let v0 = prog.entry.alloc_value(ValueCategory::Number);
    let v1 = prog.entry.alloc_value(ValueCategory::Number);
    let v2 = prog.entry.alloc_value(ValueCategory::Number);
    let v3 = prog.entry.alloc_value(ValueCategory::Dynamic);

    // Use v0 and v1 before they are defined, and use v2 in HostCall before definition.
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: v2,
            op: BinaryArithOp::Mul,
            lhs: v0,
            rhs: v1,
            span: None,
        },
    );
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: Some(v3),
            op: HostOp::ConsoleLog,
            args: vec![v0],
            span: None,
        },
    );
    prog.entry.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: Some(v1),
            span: None,
        },
    );

    let errs = verify_program(&prog).unwrap_err();
    assert_eq!(
        errs,
        vec![
            VerifyError::UseBeforeDefinition {
                value: v0,
                block: BlockId::ENTRY,
            },
            VerifyError::UseBeforeDefinition {
                value: v1,
                block: BlockId::ENTRY,
            },
            VerifyError::UseBeforeDefinition {
                value: v0,
                block: BlockId::ENTRY,
            },
            VerifyError::UseBeforeDefinition {
                value: v1,
                block: BlockId::ENTRY,
            },
        ]
    );
    assert_eq!(
        errs[0].to_string(),
        "value %0 used before definition in bb0"
    );
}

#[test]
fn type_mismatch_is_reported_for_const_binary_and_host_call() {
    let mut prog = empty_program();
    let dyn_val = prog.entry.alloc_value(ValueCategory::Dynamic);
    let num_val = prog.entry.alloc_value(ValueCategory::Number);
    let num_res = prog.entry.alloc_value(ValueCategory::Number);

    // NumberConst with Dynamic result.
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: dyn_val,
            value: 1.0,
            span: None,
        },
    );
    // NumberConst with Number result (valid).
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberConst {
            result: num_val,
            value: 2.0,
            span: None,
        },
    );
    // NumberBinary with Dynamic lhs & rhs, and Dynamic result (reuse dyn_val? no, alloc fresh).
    let dyn_res = prog.entry.alloc_value(ValueCategory::Dynamic);
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::NumberBinary {
            result: dyn_res,
            op: BinaryArithOp::Div,
            lhs: dyn_val,
            rhs: dyn_val,
            span: None,
        },
    );
    // HostCall with Number result (must be Dynamic).
    prog.entry.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: Some(num_res),
            op: HostOp::ConsoleLog,
            args: vec![num_val],
            span: None,
        },
    );
    prog.entry.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );

    let errs = verify_program(&prog).unwrap_err();
    assert_eq!(
        errs,
        vec![
            VerifyError::TypeMismatch {
                expected: ValueCategory::Number,
                actual: ValueCategory::Dynamic,
                value: dyn_val,
                block: BlockId::ENTRY,
            },
            VerifyError::TypeMismatch {
                expected: ValueCategory::Number,
                actual: ValueCategory::Dynamic,
                value: dyn_val,
                block: BlockId::ENTRY,
            },
            VerifyError::TypeMismatch {
                expected: ValueCategory::Number,
                actual: ValueCategory::Dynamic,
                value: dyn_val,
                block: BlockId::ENTRY,
            },
            VerifyError::TypeMismatch {
                expected: ValueCategory::Number,
                actual: ValueCategory::Dynamic,
                value: dyn_res,
                block: BlockId::ENTRY,
            },
            VerifyError::TypeMismatch {
                expected: ValueCategory::Dynamic,
                actual: ValueCategory::Number,
                value: num_res,
                block: BlockId::ENTRY,
            },
        ]
    );
    assert_eq!(
        errs[0].to_string(),
        "type mismatch for %0 in bb0: expected number, found dynamic"
    );
}

#[test]
fn multiple_blocks_are_verified_in_order() {
    let mut prog = empty_program();
    prog.entry.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );
    prog.entry.blocks.push(BasicBlock::new(BlockId::new(1)));
    let errs = verify_program(&prog).unwrap_err();
    assert_eq!(
        errs,
        vec![VerifyError::MissingTerminator {
            block: BlockId::new(1),
        }]
    );
}
