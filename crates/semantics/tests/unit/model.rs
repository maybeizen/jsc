use std::collections::HashSet;

use njc_diagnostics::{SourceId, Span};

use super::{
    HostBinding, SemanticArithOp, SemanticExpr, SemanticProgram, SemanticStmt, SemanticType,
};

#[test]
fn semantic_expr_ty_and_span() {
    let num = SemanticExpr::NumberLiteral {
        value: 42.0,
        span: Span::new(10, 12),
    };
    assert_eq!(num.ty(), SemanticType::Number);
    assert_eq!(num.span(), Span::new(10, 12));

    let bin = SemanticExpr::BinaryArith {
        op: SemanticArithOp::Add,
        lhs: Box::new(num.clone()),
        rhs: Box::new(SemanticExpr::NumberLiteral {
            value: 1.0,
            span: Span::new(15, 16),
        }),
        span: Span::new(10, 16),
    };
    assert_eq!(bin.ty(), SemanticType::Number);
    assert_eq!(bin.span(), Span::new(10, 16));

    let call = SemanticExpr::HostCall {
        target: HostBinding::ConsoleLog,
        args: vec![bin],
        span: Span::new(0, 17),
    };
    assert_eq!(call.ty(), SemanticType::Undefined);
    assert_eq!(call.span(), Span::new(0, 17));
}

#[test]
fn model_traits_and_program_construction() {
    let mut types = HashSet::new();
    types.insert(SemanticType::Number);
    types.insert(SemanticType::Undefined);
    assert_eq!(types.len(), 2);

    let mut ops = HashSet::new();
    for op in [
        SemanticArithOp::Add,
        SemanticArithOp::Sub,
        SemanticArithOp::Mul,
        SemanticArithOp::Div,
        SemanticArithOp::Rem,
        SemanticArithOp::Exp,
    ] {
        ops.insert(op);
    }
    assert_eq!(ops.len(), 6);

    let mut hosts = HashSet::new();
    hosts.insert(HostBinding::ConsoleLog);
    assert_eq!(hosts.len(), 1);

    let prog = SemanticProgram {
        source_id: SourceId::new(3),
        statements: vec![SemanticStmt::Expr {
            expr: SemanticExpr::NumberLiteral {
                value: 1.0,
                span: Span::new(0, 1),
            },
            span: Span::new(0, 2),
        }],
    };
    assert_eq!(prog.clone(), prog);
}
