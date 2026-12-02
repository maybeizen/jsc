//! Week 2 supported-subset validation for strict-mode ECMAScript ASTs.

use njc_diagnostics::{
    CODE_UNSUPPORTED_SYNTAX, Diagnostic, DiagnosticCategory, SourceFile, sort_diagnostics,
};
use oxc_ast::ast::{Argument, BinaryOperator, Expression, Program, Statement};
use oxc_span::GetSpan;

use crate::parser::to_njc_span;

/// Validates that every statement and expression in `program` falls within
/// the Week 2 NativeJS supported subset.
pub(crate) fn validate_week2_subset(source: &SourceFile, program: &Program<'_>) -> Vec<Diagnostic> {
    let mut validator = SubsetValidator {
        source,
        diags: Vec::new(),
    };
    for stmt in &program.body {
        validator.visit_statement(stmt);
    }
    sort_diagnostics(&mut validator.diags);
    validator.diags
}

struct SubsetValidator<'a> {
    source: &'a SourceFile,
    diags: Vec<Diagnostic>,
}

impl<'a> SubsetValidator<'a> {
    fn emit_unsupported(&mut self, span: oxc_span::Span, feature: &str) {
        self.diags.push(
            Diagnostic::error(
                CODE_UNSUPPORTED_SYNTAX,
                DiagnosticCategory::UnsupportedSyntax,
                format!(
                    "{feature} is valid ECMAScript outside NativeJS's current supported subset"
                ),
            )
            .with_span(self.source.id(), to_njc_span(span, self.source.len())),
        );
    }

    fn visit_statement(&mut self, stmt: &Statement<'_>) {
        match stmt {
            Statement::ExpressionStatement(expr_stmt) => {
                self.visit_expression(&expr_stmt.expression);
            }
            _ => {
                self.emit_unsupported(stmt.span(), "this statement");
            }
        }
    }

    fn visit_expression(&mut self, expr: &Expression<'_>) {
        match expr {
            Expression::NumericLiteral(_) | Expression::Identifier(_) => {}
            Expression::ParenthesizedExpression(paren) => {
                self.visit_expression(&paren.expression);
            }
            Expression::BinaryExpression(bin) => {
                if !is_supported_binary_op(bin.operator) {
                    self.emit_unsupported(
                        bin.span,
                        &format!("binary operator `{}`", bin.operator.as_str()),
                    );
                }
                self.visit_expression(&bin.left);
                self.visit_expression(&bin.right);
            }
            Expression::StaticMemberExpression(member) => {
                self.visit_expression(&member.object);
            }
            Expression::ComputedMemberExpression(member) => {
                self.visit_expression(&member.object);
                self.visit_expression(&member.expression);
            }
            Expression::CallExpression(call) => {
                self.visit_expression(&call.callee);
                for arg in &call.arguments {
                    match arg {
                        Argument::SpreadElement(spread) => {
                            self.emit_unsupported(spread.span, "spread arguments");
                        }
                        _ => self.visit_expression(arg.to_expression()),
                    }
                }
            }
            _ => {
                self.emit_unsupported(expr.span(), "this expression");
            }
        }
    }
}

fn is_supported_binary_op(op: BinaryOperator) -> bool {
    matches!(
        op,
        BinaryOperator::Addition
            | BinaryOperator::Subtraction
            | BinaryOperator::Multiplication
            | BinaryOperator::Division
            | BinaryOperator::Remainder
            | BinaryOperator::Exponential
    )
}

#[cfg(test)]
#[path = "../tests/unit/subset.rs"]
mod tests;
