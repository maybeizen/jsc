//! Lowering from the semantic representation ([`SemanticProgram`]) to the
//! NativeJS language IR ([`IrProgram`]).
//!
//! Preserves strict left-to-right evaluation order and source span provenance
//! (`GOAL.md` §§ 6, 9).

#![forbid(unsafe_code)]

use njc_diagnostics::{
    CODE_INTERNAL_ERROR, Diagnostic, DiagnosticCategory, SourceId, sort_diagnostics,
};
use njc_ir::{
    BinaryArithOp, BlockId, HostOp, Instruction, IrFunction, IrProgram, Terminator, ValueCategory,
    ValueId, verify_program,
};
use njc_semantics::{HostBinding, SemanticArithOp, SemanticExpr, SemanticProgram, SemanticStmt};

/// Lowers a validated [`SemanticProgram`] into a verified [`IrProgram`].
///
/// Creates an entry [`IrFunction`] named `"@main"` with [`BlockId::ENTRY`]
/// (`bb0`), lowers each statement in order preserving strict left-to-right
/// evaluation without constant folding, terminates `bb0` with
/// [`Terminator::ReturnNormal`], and runs [`verify_program`].
///
/// # Errors
///
/// Returns `Err(Vec<Diagnostic>)` with [`CODE_INTERNAL_ERROR`] (`NJC-0900`) if
/// the lowered IR fails [`verify_program`].
pub fn lower_program(semantic: &SemanticProgram) -> Result<IrProgram, Vec<Diagnostic>> {
    let mut func = IrFunction::new("@main");

    for stmt in &semantic.statements {
        match stmt {
            SemanticStmt::Expr { expr, .. } => {
                let _ = lower_expr(&mut func, expr);
            }
        }
    }

    func.set_terminator(
        BlockId::ENTRY,
        Terminator::ReturnNormal {
            value: None,
            span: None,
        },
    );

    let program = IrProgram::new(semantic.source_id, func);
    verify_or_diagnose(program, semantic.source_id)
}

/// Verifies `program` with [`verify_program`], mapping any [`njc_ir::VerifyError`]s
/// into sorted [`CODE_INTERNAL_ERROR`] (`NJC-0900`) diagnostics.
pub(crate) fn verify_or_diagnose(
    program: IrProgram,
    source_id: SourceId,
) -> Result<IrProgram, Vec<Diagnostic>> {
    match verify_program(&program) {
        Ok(()) => Ok(program),
        Err(errors) => {
            let mut diags = errors
                .into_iter()
                .map(|err| {
                    let mut diag = Diagnostic::error(
                        CODE_INTERNAL_ERROR,
                        DiagnosticCategory::InternalError,
                        format!("IR verification failed: {err}"),
                    );
                    diag.source_id = Some(source_id);
                    diag
                })
                .collect::<Vec<_>>();
            sort_diagnostics(&mut diags);
            Err(diags)
        }
    }
}

fn lower_expr(func: &mut IrFunction, expr: &SemanticExpr) -> Option<ValueId> {
    match expr {
        SemanticExpr::NumberLiteral { value, span } => {
            let result = func.alloc_value(ValueCategory::Number);
            func.push_inst(
                BlockId::ENTRY,
                Instruction::NumberConst {
                    result,
                    value: *value,
                    span: Some(*span),
                },
            );
            Some(result)
        }
        SemanticExpr::BinaryArith { op, lhs, rhs, span } => {
            let lhs_id = lower_expr(func, lhs)?;
            let rhs_id = lower_expr(func, rhs)?;
            let result = func.alloc_value(ValueCategory::Number);
            func.push_inst(
                BlockId::ENTRY,
                Instruction::NumberBinary {
                    result,
                    op: map_arith_op(*op),
                    lhs: lhs_id,
                    rhs: rhs_id,
                    span: Some(*span),
                },
            );
            Some(result)
        }
        SemanticExpr::HostCall { target, args, span } => {
            let mut arg_ids = Vec::with_capacity(args.len());
            for arg in args {
                if let Some(arg_id) = lower_expr(func, arg) {
                    arg_ids.push(arg_id);
                }
            }
            let op = match target {
                HostBinding::ConsoleLog => HostOp::ConsoleLog,
            };
            func.push_inst(
                BlockId::ENTRY,
                Instruction::HostCall {
                    result: None,
                    op,
                    args: arg_ids,
                    span: Some(*span),
                },
            );
            None
        }
    }
}

const fn map_arith_op(op: SemanticArithOp) -> BinaryArithOp {
    match op {
        SemanticArithOp::Add => BinaryArithOp::Add,
        SemanticArithOp::Sub => BinaryArithOp::Sub,
        SemanticArithOp::Mul => BinaryArithOp::Mul,
        SemanticArithOp::Div => BinaryArithOp::Div,
        SemanticArithOp::Rem => BinaryArithOp::Rem,
        SemanticArithOp::Exp => BinaryArithOp::Exp,
    }
}

#[cfg(test)]
#[path = "../tests/unit/lowering.rs"]
mod tests;
