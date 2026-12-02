//! Semantic analyzer translating a validated [`ParsedScript`] into a
//! lifetime-free [`SemanticProgram`].

use njc_diagnostics::{
    CODE_UNSUPPORTED_SYNTAX, Diagnostic, DiagnosticCategory, SourceId, Span, sort_diagnostics,
};
use njc_frontend::ParsedScript;
use oxc_ast::ast::{Argument, BinaryOperator, Expression, Program, Statement};
use oxc_span::GetSpan;

use crate::model::{
    HostBinding, SemanticArithOp, SemanticExpr, SemanticProgram, SemanticStmt, SemanticType,
};

/// Analyzes a parsed and frontend-validated script into an owned
/// [`SemanticProgram`].
///
/// Enforces Week 2 semantic rules (such as `Number`-only binary arithmetic
/// operands and `console.log(...)`-only call resolution), emitting
/// `CODE_UNSUPPORTED_SYNTAX` (`NJC-0300`) diagnostics for valid ECMAScript
/// constructs outside the supported subset.
///
/// # Errors
///
/// Returns `Err(Vec<Diagnostic>)` sorted deterministically if any semantic
/// validation errors are encountered.
pub fn analyze(parsed: &ParsedScript<'_>) -> Result<SemanticProgram, Vec<Diagnostic>> {
    analyze_program(parsed.source_id(), parsed.program())
}

/// Internal entry point operating directly on an Oxc [`Program`] and
/// [`SourceId`] so unit tests can exercise defensive fallback branches.
pub(crate) fn analyze_program(
    source_id: SourceId,
    program: &Program<'_>,
) -> Result<SemanticProgram, Vec<Diagnostic>> {
    let mut analyzer = SemanticAnalyzer {
        source_id,
        diags: Vec::new(),
    };

    let mut statements = Vec::with_capacity(program.body.len());
    for stmt in &program.body {
        if let Some(sem_stmt) = analyzer.analyze_stmt(stmt) {
            statements.push(sem_stmt);
        }
    }

    if !analyzer.diags.is_empty() {
        sort_diagnostics(&mut analyzer.diags);
        return Err(analyzer.diags);
    }

    Ok(SemanticProgram {
        source_id,
        statements,
    })
}

struct SemanticAnalyzer {
    source_id: SourceId,
    diags: Vec<Diagnostic>,
}

impl SemanticAnalyzer {
    fn emit_unsupported(&mut self, span: oxc_span::Span, message: impl Into<String>) {
        self.diags.push(
            Diagnostic::error(
                CODE_UNSUPPORTED_SYNTAX,
                DiagnosticCategory::UnsupportedSyntax,
                message,
            )
            .with_span(self.source_id, to_njc_span(span)),
        );
    }

    fn analyze_stmt(&mut self, stmt: &Statement<'_>) -> Option<SemanticStmt> {
        match stmt {
            Statement::ExpressionStatement(expr_stmt) => {
                let expr = self.analyze_expr(&expr_stmt.expression)?;
                Some(SemanticStmt::Expr {
                    expr,
                    span: to_njc_span(expr_stmt.span),
                })
            }
            _ => {
                self.emit_unsupported(
                    stmt.span(),
                    "this statement is valid ECMAScript outside NativeJS's current supported subset",
                );
                None
            }
        }
    }

    fn analyze_expr(&mut self, expr: &Expression<'_>) -> Option<SemanticExpr> {
        match expr {
            Expression::ParenthesizedExpression(paren) => self.analyze_expr(&paren.expression),
            Expression::NumericLiteral(lit) => Some(SemanticExpr::NumberLiteral {
                value: lit.value,
                span: to_njc_span(lit.span),
            }),
            Expression::BinaryExpression(bin) => {
                let op = map_binary_op(bin.operator);
                if op.is_none() {
                    self.emit_unsupported(
                        bin.span,
                        format!(
                            "binary operator `{}` is valid ECMAScript outside NativeJS's current supported subset",
                            bin.operator.as_str()
                        ),
                    );
                }

                let lhs = self.analyze_expr(&bin.left);
                let rhs = self.analyze_expr(&bin.right);

                let lhs_ok = check_number_operand(&mut self.diags, self.source_id, lhs.as_ref());
                let rhs_ok = check_number_operand(&mut self.diags, self.source_id, rhs.as_ref());

                match (op, lhs, rhs) {
                    (Some(op), Some(lhs), Some(rhs)) if lhs_ok && rhs_ok => {
                        Some(SemanticExpr::BinaryArith {
                            op,
                            lhs: Box::new(lhs),
                            rhs: Box::new(rhs),
                            span: to_njc_span(bin.span),
                        })
                    }
                    _ => None,
                }
            }
            Expression::CallExpression(call) => {
                if call.optional {
                    self.emit_unsupported(
                        call.span,
                        "optional chaining calls are valid ECMAScript outside NativeJS's current supported subset",
                    );
                }

                let target = self.resolve_host_callee(&call.callee);

                let mut args = Vec::with_capacity(call.arguments.len());
                let mut args_ok = true;
                for arg in &call.arguments {
                    match arg {
                        Argument::SpreadElement(spread) => {
                            self.emit_unsupported(
                                spread.span,
                                "spread arguments are valid ECMAScript outside NativeJS's current supported subset",
                            );
                            args_ok = false;
                        }
                        _ => {
                            if let Some(analyzed) = self.analyze_expr(arg.to_expression()) {
                                args.push(analyzed);
                            } else {
                                args_ok = false;
                            }
                        }
                    }
                }

                match target {
                    Some(target) if !call.optional && args_ok => Some(SemanticExpr::HostCall {
                        target,
                        args,
                        span: to_njc_span(call.span),
                    }),
                    _ => None,
                }
            }
            Expression::Identifier(ident) => {
                self.emit_unsupported(
                    ident.span,
                    format!(
                        "general identifier lookup `{}` is valid ECMAScript outside NativeJS's current supported subset",
                        ident.name
                    ),
                );
                None
            }
            Expression::StaticMemberExpression(member) => {
                self.emit_unsupported(
                    member.span,
                    "general property lookup is valid ECMAScript outside NativeJS's current supported subset",
                );
                None
            }
            Expression::ComputedMemberExpression(member) => {
                self.emit_unsupported(
                    member.span,
                    "general computed property lookup is valid ECMAScript outside NativeJS's current supported subset",
                );
                None
            }
            _ => {
                self.emit_unsupported(
                    expr.span(),
                    "this expression is valid ECMAScript outside NativeJS's current supported subset",
                );
                None
            }
        }
    }

    fn resolve_host_callee(&mut self, callee: &Expression<'_>) -> Option<HostBinding> {
        if let Expression::StaticMemberExpression(member) = callee
            && !member.optional
            && let Expression::Identifier(obj) = &member.object
            && obj.name == "console"
            && member.property.name == "log"
        {
            return Some(HostBinding::ConsoleLog);
        }

        self.emit_unsupported(
            callee.span(),
            "calls to targets other than `console.log` are valid ECMAScript outside NativeJS's current supported subset",
        );
        None
    }
}

fn check_number_operand(
    diags: &mut Vec<Diagnostic>,
    source_id: SourceId,
    operand: Option<&SemanticExpr>,
) -> bool {
    let Some(expr) = operand else {
        return false;
    };
    if expr.ty() != SemanticType::Number {
        diags.push(
            Diagnostic::error(
                CODE_UNSUPPORTED_SYNTAX,
                DiagnosticCategory::UnsupportedSyntax,
                "non-Number coercion in binary arithmetic is outside NativeJS's current supported subset",
            )
            .with_span(source_id, expr.span()),
        );
        return false;
    }
    true
}

const fn map_binary_op(op: BinaryOperator) -> Option<SemanticArithOp> {
    match op {
        BinaryOperator::Addition => Some(SemanticArithOp::Add),
        BinaryOperator::Subtraction => Some(SemanticArithOp::Sub),
        BinaryOperator::Multiplication => Some(SemanticArithOp::Mul),
        BinaryOperator::Division => Some(SemanticArithOp::Div),
        BinaryOperator::Remainder => Some(SemanticArithOp::Rem),
        BinaryOperator::Exponential => Some(SemanticArithOp::Exp),
        _ => None,
    }
}

const fn to_njc_span(span: oxc_span::Span) -> Span {
    Span {
        start: span.start,
        end: span.end,
    }
}

#[cfg(test)]
#[path = "../tests/unit/analyzer.rs"]
mod tests;
