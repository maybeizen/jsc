use njc_diagnostics::{CODE_INTERNAL_ERROR, DiagnosticCategory, SourceId, Span};
use njc_ir::{
    BinaryArithOp, BlockId, HostOp, Instruction, IrFunction, IrProgram, Terminator, ValueCategory,
    ValueId, format_program, verify_program,
};
use njc_semantics::{HostBinding, SemanticArithOp, SemanticExpr, SemanticProgram, SemanticStmt};

use crate::{lower_program, verify_or_diagnose};

fn num(value: f64, start: u32, end: u32) -> SemanticExpr {
    SemanticExpr::NumberLiteral {
        value,
        span: Span::new(start, end),
    }
}

fn bin(
    op: SemanticArithOp,
    lhs: SemanticExpr,
    rhs: SemanticExpr,
    start: u32,
    end: u32,
) -> SemanticExpr {
    SemanticExpr::BinaryArith {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
        span: Span::new(start, end),
    }
}

fn log_call(args: Vec<SemanticExpr>, start: u32, end: u32) -> SemanticExpr {
    SemanticExpr::HostCall {
        target: HostBinding::ConsoleLog,
        args,
        span: Span::new(start, end),
    }
}

#[test]
fn lowers_numeric_literal_statement() {
    let program = SemanticProgram {
        source_id: SourceId::new(0),
        statements: vec![SemanticStmt::Expr {
            expr: num(42.0, 0, 2),
            span: Span::new(0, 3),
        }],
    };

    let ir = lower_program(&program).expect("lowering should succeed");
    assert_eq!(ir.source_id, SourceId::new(0));
    assert_eq!(ir.entry.name, "@main");
    assert_eq!(ir.entry.value_categories, vec![ValueCategory::Number]);
    assert_eq!(ir.entry.blocks.len(), 1);
    assert_eq!(
        ir.entry.blocks[0].instructions,
        vec![Instruction::NumberConst {
            result: ValueId::new(0),
            value: 42.0,
            span: Some(Span::new(0, 2)),
        }]
    );
    assert_eq!(
        ir.entry.blocks[0].terminator,
        Some(Terminator::ReturnNormal {
            value: None,
            span: None,
        })
    );
    verify_program(&ir).expect("IR should verify");
}

#[test]
fn lowers_all_six_binary_operators_without_constant_folding() {
    let cases = [
        (SemanticArithOp::Add, BinaryArithOp::Add),
        (SemanticArithOp::Sub, BinaryArithOp::Sub),
        (SemanticArithOp::Mul, BinaryArithOp::Mul),
        (SemanticArithOp::Div, BinaryArithOp::Div),
        (SemanticArithOp::Rem, BinaryArithOp::Rem),
        (SemanticArithOp::Exp, BinaryArithOp::Exp),
    ];

    for (sem_op, ir_op) in cases {
        let program = SemanticProgram {
            source_id: SourceId::new(1),
            statements: vec![SemanticStmt::Expr {
                expr: bin(sem_op, num(20.0, 0, 2), num(22.0, 5, 7), 0, 7),
                span: Span::new(0, 8),
            }],
        };

        let ir = lower_program(&program).expect("lowering should succeed");
        assert_eq!(
            ir.entry.blocks[0].instructions,
            vec![
                Instruction::NumberConst {
                    result: ValueId::new(0),
                    value: 20.0,
                    span: Some(Span::new(0, 2)),
                },
                Instruction::NumberConst {
                    result: ValueId::new(1),
                    value: 22.0,
                    span: Some(Span::new(5, 7)),
                },
                Instruction::NumberBinary {
                    result: ValueId::new(2),
                    op: ir_op,
                    lhs: ValueId::new(0),
                    rhs: ValueId::new(1),
                    span: Some(Span::new(0, 7)),
                },
            ]
        );
    }
}

#[test]
fn preserves_strict_left_to_right_evaluation_order_in_nested_arithmetic() {
    // (1 + 2) * (3 - 4)
    let left = bin(SemanticArithOp::Add, num(1.0, 1, 2), num(2.0, 5, 6), 1, 6);
    let right = bin(
        SemanticArithOp::Sub,
        num(3.0, 11, 12),
        num(4.0, 15, 16),
        11,
        16,
    );
    let root = bin(SemanticArithOp::Mul, left, right, 0, 17);

    let program = SemanticProgram {
        source_id: SourceId::new(0),
        statements: vec![SemanticStmt::Expr {
            expr: root,
            span: Span::new(0, 18),
        }],
    };

    let ir = lower_program(&program).expect("lowering should succeed");
    assert_eq!(
        ir.entry.blocks[0].instructions,
        vec![
            Instruction::NumberConst {
                result: ValueId::new(0),
                value: 1.0,
                span: Some(Span::new(1, 2)),
            },
            Instruction::NumberConst {
                result: ValueId::new(1),
                value: 2.0,
                span: Some(Span::new(5, 6)),
            },
            Instruction::NumberBinary {
                result: ValueId::new(2),
                op: BinaryArithOp::Add,
                lhs: ValueId::new(0),
                rhs: ValueId::new(1),
                span: Some(Span::new(1, 6)),
            },
            Instruction::NumberConst {
                result: ValueId::new(3),
                value: 3.0,
                span: Some(Span::new(11, 12)),
            },
            Instruction::NumberConst {
                result: ValueId::new(4),
                value: 4.0,
                span: Some(Span::new(15, 16)),
            },
            Instruction::NumberBinary {
                result: ValueId::new(5),
                op: BinaryArithOp::Sub,
                lhs: ValueId::new(3),
                rhs: ValueId::new(4),
                span: Some(Span::new(11, 16)),
            },
            Instruction::NumberBinary {
                result: ValueId::new(6),
                op: BinaryArithOp::Mul,
                lhs: ValueId::new(2),
                rhs: ValueId::new(5),
                span: Some(Span::new(0, 17)),
            },
        ]
    );
}

#[test]
fn lowers_zero_arg_and_multi_arg_console_log() {
    let program = SemanticProgram {
        source_id: SourceId::new(2),
        statements: vec![
            SemanticStmt::Expr {
                expr: log_call(vec![], 0, 13),
                span: Span::new(0, 14),
            },
            SemanticStmt::Expr {
                expr: log_call(vec![num(1.0, 27, 28), num(2.0, 30, 31)], 15, 32),
                span: Span::new(15, 33),
            },
        ],
    };

    let ir = lower_program(&program).expect("lowering should succeed");
    assert_eq!(
        ir.entry.blocks[0].instructions,
        vec![
            Instruction::HostCall {
                result: None,
                op: HostOp::ConsoleLog,
                args: vec![],
                span: Some(Span::new(0, 13)),
            },
            Instruction::NumberConst {
                result: ValueId::new(0),
                value: 1.0,
                span: Some(Span::new(27, 28)),
            },
            Instruction::NumberConst {
                result: ValueId::new(1),
                value: 2.0,
                span: Some(Span::new(30, 31)),
            },
            Instruction::HostCall {
                result: None,
                op: HostOp::ConsoleLog,
                args: vec![ValueId::new(0), ValueId::new(1)],
                span: Some(Span::new(15, 32)),
            },
        ]
    );
}

#[test]
fn lowering_is_deterministic_across_repeated_runs() {
    let program = SemanticProgram {
        source_id: SourceId::new(5),
        statements: vec![
            SemanticStmt::Expr {
                expr: log_call(
                    vec![bin(
                        SemanticArithOp::Add,
                        num(20.0, 12, 14),
                        num(22.0, 17, 19),
                        12,
                        19,
                    )],
                    0,
                    20,
                ),
                span: Span::new(0, 21),
            },
            SemanticStmt::Expr {
                expr: num(99.0, 22, 24),
                span: Span::new(22, 25),
            },
        ],
    };

    let ir_a = lower_program(&program).expect("first lowering should succeed");
    let ir_b = lower_program(&program).expect("second lowering should succeed");

    assert_eq!(ir_a, ir_b);
    assert_eq!(format_program(&ir_a), format_program(&ir_b));
}

#[test]
fn handles_void_subexpressions_defensively() {
    // Although njc-semantics rejects HostCall in value positions, exercise the
    // defensive None-propagation paths in lower_expr.
    let program = SemanticProgram {
        source_id: SourceId::new(0),
        statements: vec![
            SemanticStmt::Expr {
                expr: bin(
                    SemanticArithOp::Add,
                    log_call(vec![], 0, 13),
                    num(1.0, 16, 17),
                    0,
                    17,
                ),
                span: Span::new(0, 18),
            },
            SemanticStmt::Expr {
                expr: bin(
                    SemanticArithOp::Sub,
                    num(1.0, 19, 20),
                    log_call(vec![], 23, 36),
                    19,
                    36,
                ),
                span: Span::new(19, 37),
            },
            SemanticStmt::Expr {
                expr: log_call(vec![log_call(vec![], 50, 63)], 38, 64),
                span: Span::new(38, 65),
            },
        ],
    };

    let ir = lower_program(&program).expect("defensive lowering should still verify");
    assert_eq!(
        ir.entry.blocks[0].instructions,
        vec![
            Instruction::HostCall {
                result: None,
                op: HostOp::ConsoleLog,
                args: vec![],
                span: Some(Span::new(0, 13)),
            },
            Instruction::NumberConst {
                result: ValueId::new(0),
                value: 1.0,
                span: Some(Span::new(19, 20)),
            },
            Instruction::HostCall {
                result: None,
                op: HostOp::ConsoleLog,
                args: vec![],
                span: Some(Span::new(23, 36)),
            },
            Instruction::HostCall {
                result: None,
                op: HostOp::ConsoleLog,
                args: vec![],
                span: Some(Span::new(50, 63)),
            },
            Instruction::HostCall {
                result: None,
                op: HostOp::ConsoleLog,
                args: vec![],
                span: Some(Span::new(38, 64)),
            },
        ]
    );
}

#[test]
fn verify_or_diagnose_maps_verify_errors_to_internal_error_diagnostics() {
    let source_id = SourceId::new(7);
    let mut func = IrFunction::new("@main");
    // Deliberately omit terminator on bb0 and reference an undefined value.
    func.push_inst(
        BlockId::ENTRY,
        Instruction::HostCall {
            result: None,
            op: HostOp::ConsoleLog,
            args: vec![ValueId::new(99)],
            span: None,
        },
    );
    let invalid = IrProgram::new(source_id, func);

    let diags = verify_or_diagnose(invalid, source_id)
        .expect_err("invalid IR should produce internal error diagnostics");
    assert_eq!(diags.len(), 2);
    for diag in &diags {
        assert_eq!(diag.code, CODE_INTERNAL_ERROR);
        assert_eq!(diag.category, DiagnosticCategory::InternalError);
        assert_eq!(diag.source_id, Some(source_id));
        assert!(diag.message.starts_with("IR verification failed: "));
    }
}
