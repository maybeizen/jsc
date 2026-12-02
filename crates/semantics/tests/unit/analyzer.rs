use njc_diagnostics::{CODE_UNSUPPORTED_SYNTAX, DiagnosticCategory, SourceFile, SourceId, Span};
use njc_frontend::parse_and_validate;
use oxc_allocator::{Allocator, Vec as ArenaVec};
use oxc_ast::ast::{Argument, BinaryOperator, Expression, IdentifierName, Program, Statement};
use oxc_ast::builder::AstBuilder;
use oxc_span::{SPAN, SourceType};

use super::{analyze, analyze_program};
use crate::model::{
    HostBinding, SemanticArithOp, SemanticExpr, SemanticProgram, SemanticStmt, SemanticType,
};

fn analyze_src(src: &str) -> Result<SemanticProgram, Vec<njc_diagnostics::Diagnostic>> {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(SourceId::new(0), "test.js", src);
    let parsed = parse_and_validate(&allocator, &source).expect("frontend must accept test input");
    analyze(&parsed)
}

#[test]
fn analyzes_week2_smoke_program_and_is_lifetime_free() {
    let src = "\"use strict\"; console.log(20 + 22);";
    let program = {
        let allocator = Allocator::default();
        let source = SourceFile::from_text(SourceId::new(7), "smoke.js", src);
        let parsed = parse_and_validate(&allocator, &source).expect("valid script");
        analyze(&parsed).expect("valid semantics")
    };
    // `allocator` and `source` are dropped above; `program` remains valid and owned.
    assert_eq!(program.source_id, SourceId::new(7));
    assert_eq!(program.statements.len(), 1);

    let SemanticStmt::Expr { expr, span } = &program.statements[0];
    assert_eq!(*span, Span::new(14, 35));
    assert_eq!(expr.ty(), SemanticType::Undefined);
    assert_eq!(expr.span(), Span::new(14, 34));

    match expr {
        SemanticExpr::HostCall { target, args, span } => {
            assert_eq!(*target, HostBinding::ConsoleLog);
            assert_eq!(*span, Span::new(14, 34));
            assert_eq!(args.len(), 1);
            match &args[0] {
                SemanticExpr::BinaryArith { op, lhs, rhs, span } => {
                    assert_eq!(*op, SemanticArithOp::Add);
                    assert_eq!(*span, Span::new(26, 33));
                    assert_eq!(
                        **lhs,
                        SemanticExpr::NumberLiteral {
                            value: 20.0,
                            span: Span::new(26, 28),
                        }
                    );
                    assert_eq!(
                        **rhs,
                        SemanticExpr::NumberLiteral {
                            value: 22.0,
                            span: Span::new(31, 33),
                        }
                    );
                }
                other => panic!("expected BinaryArith, got {other:?}"),
            }
        }
        other => panic!("expected HostCall, got {other:?}"),
    }
}

#[test]
fn analyzes_nested_parenthesized_and_all_six_arithmetic_ops() {
    let prog = analyze_src("\"use strict\"; ((1 + 2) - (3 * 4) / (5 % 6)) ** 2;")
        .expect("valid arithmetic");
    assert_eq!(prog.statements.len(), 1);

    let cases = [
        ("\"use strict\"; 1 + 2;", SemanticArithOp::Add),
        ("\"use strict\"; 1 - 2;", SemanticArithOp::Sub),
        ("\"use strict\"; 1 * 2;", SemanticArithOp::Mul),
        ("\"use strict\"; 1 / 2;", SemanticArithOp::Div),
        ("\"use strict\"; 1 % 2;", SemanticArithOp::Rem),
        ("\"use strict\"; 1 ** 2;", SemanticArithOp::Exp),
    ];

    for (src, expected_op) in cases {
        let prog = analyze_src(src).expect("valid binary op");
        let SemanticStmt::Expr {
            expr: SemanticExpr::BinaryArith { op, .. },
            ..
        } = &prog.statements[0]
        else {
            panic!("expected BinaryArith for {src}");
        };
        assert_eq!(*op, expected_op);
    }
}

#[test]
fn analyzes_zero_and_multi_arg_console_log() {
    let zero = analyze_src("\"use strict\"; console.log();").expect("0-arg console.log");
    let SemanticStmt::Expr {
        expr: SemanticExpr::HostCall { target, args, .. },
        ..
    } = &zero.statements[0]
    else {
        panic!("expected HostCall");
    };
    assert_eq!(*target, HostBinding::ConsoleLog);
    assert!(args.is_empty());

    let multi =
        analyze_src("\"use strict\"; console.log(1, 2 + 3, (4));").expect("multi-arg console.log");
    let SemanticStmt::Expr {
        expr: SemanticExpr::HostCall { target, args, .. },
        ..
    } = &multi.statements[0]
    else {
        panic!("expected HostCall");
    };
    assert_eq!(*target, HostBinding::ConsoleLog);
    assert_eq!(args.len(), 3);
    assert_eq!(args[0].ty(), SemanticType::Number);
    assert_eq!(args[1].ty(), SemanticType::Number);
    assert_eq!(args[2].ty(), SemanticType::Number);
}

#[test]
fn rejects_non_number_coercion_in_binary_arithmetic() {
    for src in [
        "\"use strict\"; console.log(1) + 2;",
        "\"use strict\"; 2 + console.log(1);",
    ] {
        let diags = analyze_src(src).expect_err("must reject Undefined in BinaryArith");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, CODE_UNSUPPORTED_SYNTAX);
        assert_eq!(diags[0].category, DiagnosticCategory::UnsupportedSyntax);
        assert!(diags[0].message.contains("non-Number coercion"));
        assert!(diags[0].primary_span.is_some());
    }
}

#[test]
fn rejects_non_console_log_calls_and_identifiers_as_unsupported_syntax() {
    for src in [
        "\"use strict\"; console.warn(1);",
        "\"use strict\"; other.log(1);",
        "\"use strict\"; (0).log(1);",
        "\"use strict\"; foo();",
        "\"use strict\"; (console.log)(1);",
        "\"use strict\"; foo;",
        "\"use strict\"; foo.bar;",
        "\"use strict\"; foo[0];",
        "\"use strict\"; console;",
        "\"use strict\"; console.log;",
        "\"use strict\"; console.log(console.log);",
        "\"use strict\"; Infinity;",
        "\"use strict\"; NaN;",
    ] {
        let diags = analyze_src(src).expect_err("must reject unsupported construct");
        assert!(!diags.is_empty(), "expected diagnostics for {src}");
        assert!(
            diags.iter().all(|d| {
                d.code == CODE_UNSUPPORTED_SYNTAX
                    && d.category == DiagnosticCategory::UnsupportedSyntax
                    && d.primary_span.is_some()
            }),
            "unexpected diagnostic for {src}: {diags:?}"
        );
    }
}

#[test]
fn sorts_multiple_diagnostics_deterministically() {
    let diags = analyze_src("\"use strict\"; bar; foo + baz;").expect_err("must fail");
    assert_eq!(diags.len(), 3);
    let spans: Vec<Span> = diags.iter().map(|d| d.primary_span.unwrap()).collect();
    assert!(spans[0] < spans[1] && spans[1] < spans[2]);
}

#[test]
fn defensive_ast_fallbacks_emit_unsupported_syntax() {
    let allocator = Allocator::default();
    let ast = AstBuilder::new(&allocator);
    let source_id = SourceId::new(1);

    // 1. Non-ExpressionStatement (EmptyStatement)
    let empty_stmt = Statement::new_empty_statement(oxc_span::Span::new(0, 1), &ast);
    let body = ArenaVec::from_array_in([empty_stmt], &ast);
    let prog = Program::new(
        SPAN,
        SourceType::script(),
        "",
        ArenaVec::new_in(&ast),
        None,
        ArenaVec::new_in(&ast),
        body,
        &ast,
    );
    let diags = analyze_program(source_id, &prog).expect_err("empty statement");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, CODE_UNSUPPORTED_SYNTAX);

    // 2. Unsupported BinaryOperator (1 == 2) and unsupported Expression (BooleanLiteral)
    let lhs = Expression::new_numeric_literal(oxc_span::Span::new(0, 1), 1.0, None, &ast);
    let rhs = Expression::new_boolean_literal(oxc_span::Span::new(5, 9), true, &ast);
    let bin = Expression::new_binary_expression(
        oxc_span::Span::new(0, 9),
        lhs,
        BinaryOperator::Equality,
        rhs,
        &ast,
    );
    let body2 = ArenaVec::from_array_in(
        [Statement::new_expression_statement(
            oxc_span::Span::new(0, 9),
            bin,
            &ast,
        )],
        &ast,
    );
    let prog2 = Program::new(
        SPAN,
        SourceType::script(),
        "",
        ArenaVec::new_in(&ast),
        None,
        ArenaVec::new_in(&ast),
        body2,
        &ast,
    );
    let diags2 = analyze_program(source_id, &prog2).expect_err("unsupported binop + expr");
    assert_eq!(diags2.len(), 2);
    assert!(diags2.iter().all(|d| {
        d.code == CODE_UNSUPPORTED_SYNTAX && d.category == DiagnosticCategory::UnsupportedSyntax
    }));

    // 3. CallExpression with optional=true, optional StaticMemberExpression callee, and SpreadElement
    let obj = Expression::new_identifier(oxc_span::Span::new(0, 7), "console", &ast);
    let prop = IdentifierName::new(oxc_span::Span::new(9, 12), "log", &ast);
    let callee =
        Expression::new_static_member_expression(oxc_span::Span::new(0, 12), obj, prop, true, &ast);
    let spread_arg = Expression::new_identifier(oxc_span::Span::new(16, 17), "x", &ast);
    let args = ArenaVec::from_array_in(
        [Argument::new_spread_element(
            oxc_span::Span::new(13, 17),
            spread_arg,
            &ast,
        )],
        &ast,
    );
    let call =
        Expression::new_call_expression(oxc_span::Span::new(0, 18), callee, None, args, true, &ast);
    let body3 = ArenaVec::from_array_in(
        [Statement::new_expression_statement(
            oxc_span::Span::new(0, 18),
            call,
            &ast,
        )],
        &ast,
    );
    let prog3 = Program::new(
        SPAN,
        SourceType::script(),
        "",
        ArenaVec::new_in(&ast),
        None,
        ArenaVec::new_in(&ast),
        body3,
        &ast,
    );
    let diags3 = analyze_program(source_id, &prog3).expect_err("optional call + spread");
    assert_eq!(diags3.len(), 3);
    assert!(diags3.iter().all(|d| {
        d.code == CODE_UNSUPPORTED_SYNTAX && d.category == DiagnosticCategory::UnsupportedSyntax
    }));

    // 4. Valid console.log callee with an invalid (non-spread) argument
    let obj4 = Expression::new_identifier(oxc_span::Span::new(0, 7), "console", &ast);
    let prop4 = IdentifierName::new(oxc_span::Span::new(8, 11), "log", &ast);
    let callee4 = Expression::new_static_member_expression(
        oxc_span::Span::new(0, 11),
        obj4,
        prop4,
        false,
        &ast,
    );
    let args4 = ArenaVec::from_array_in(
        [Argument::new_boolean_literal(
            oxc_span::Span::new(12, 16),
            true,
            &ast,
        )],
        &ast,
    );
    let call4 = Expression::new_call_expression(
        oxc_span::Span::new(0, 17),
        callee4,
        None,
        args4,
        false,
        &ast,
    );
    let body4 = ArenaVec::from_array_in(
        [Statement::new_expression_statement(
            oxc_span::Span::new(0, 17),
            call4,
            &ast,
        )],
        &ast,
    );
    let prog4 = Program::new(
        SPAN,
        SourceType::script(),
        "",
        ArenaVec::new_in(&ast),
        None,
        ArenaVec::new_in(&ast),
        body4,
        &ast,
    );
    let diags4 = analyze_program(source_id, &prog4).expect_err("bad arg in console.log");
    assert_eq!(diags4.len(), 1);
    assert_eq!(diags4[0].code, CODE_UNSUPPORTED_SYNTAX);

    // 5. Valid console.log callee with optional=true (`console.log?.(1)`)
    let obj5 = Expression::new_identifier(oxc_span::Span::new(0, 7), "console", &ast);
    let prop5 = IdentifierName::new(oxc_span::Span::new(8, 11), "log", &ast);
    let callee5 = Expression::new_static_member_expression(
        oxc_span::Span::new(0, 11),
        obj5,
        prop5,
        false,
        &ast,
    );
    let args5 = ArenaVec::from_array_in(
        [Argument::new_numeric_literal(
            oxc_span::Span::new(14, 15),
            1.0,
            None,
            &ast,
        )],
        &ast,
    );
    let call5 = Expression::new_call_expression(
        oxc_span::Span::new(0, 16),
        callee5,
        None,
        args5,
        true,
        &ast,
    );
    let body5 = ArenaVec::from_array_in(
        [Statement::new_expression_statement(
            oxc_span::Span::new(0, 16),
            call5,
            &ast,
        )],
        &ast,
    );
    let prog5 = Program::new(
        SPAN,
        SourceType::script(),
        "",
        ArenaVec::new_in(&ast),
        None,
        ArenaVec::new_in(&ast),
        body5,
        &ast,
    );
    let diags5 = analyze_program(source_id, &prog5).expect_err("optional console.log?.(1)");
    assert_eq!(diags5.len(), 1);
    assert_eq!(diags5[0].code, CODE_UNSUPPORTED_SYNTAX);
}
