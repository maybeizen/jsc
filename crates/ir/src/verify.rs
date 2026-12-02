//! Deterministic IR verifier enforcing structural, definition, and type invariants.

use std::error::Error;
use std::fmt;

use crate::ir::{BlockId, Instruction, IrProgram, Terminator, ValueCategory, ValueId};

/// Verification failure reported by [`verify_program`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyError {
    /// The function has no basic blocks (`bb0` is missing).
    MissingEntryBlock,
    /// A basic block's [`BlockId`] does not match its index in `blocks`.
    BlockIdMismatch {
        /// Index of the block in [`crate::IrFunction::blocks`].
        index: usize,
        /// Actual [`BlockId`] stored on the block.
        actual: BlockId,
    },
    /// A basic block has `terminator: None`.
    MissingTerminator {
        /// Block missing a terminator.
        block: BlockId,
    },
    /// A [`ValueId`] was defined more than once.
    DuplicateValueId {
        /// Value ID that was redefined.
        value: ValueId,
        /// Block containing the duplicate definition.
        block: BlockId,
    },
    /// A [`ValueId`] is out of bounds of `value_categories`.
    UndefinedValue {
        /// Out-of-bounds value ID.
        value: ValueId,
        /// Block containing the invalid value ID.
        block: BlockId,
    },
    /// A [`ValueId`] was used before its defining instruction.
    UseBeforeDefinition {
        /// Value ID used prior to definition.
        value: ValueId,
        /// Block containing the premature use.
        block: BlockId,
    },
    /// A [`ValueId`] has a [`ValueCategory`] incompatible with its instruction.
    TypeMismatch {
        /// Expected value category.
        expected: ValueCategory,
        /// Actual value category recorded in `value_categories`.
        actual: ValueCategory,
        /// Value ID with the mismatched category.
        value: ValueId,
        /// Block containing the mismatched value.
        block: BlockId,
    },
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEntryBlock => f.write_str("function is missing entry block bb0"),
            Self::BlockIdMismatch { index, actual } => {
                write!(f, "block at index {index} has mismatched id {actual}")
            }
            Self::MissingTerminator { block } => {
                write!(f, "block {block} is missing a terminator")
            }
            Self::DuplicateValueId { value, block } => {
                write!(f, "value {value} defined multiple times (in {block})")
            }
            Self::UndefinedValue { value, block } => {
                write!(f, "undefined value {value} referenced in {block}")
            }
            Self::UseBeforeDefinition { value, block } => {
                write!(f, "value {value} used before definition in {block}")
            }
            Self::TypeMismatch {
                expected,
                actual,
                value,
                block,
            } => write!(
                f,
                "type mismatch for {value} in {block}: expected {expected}, found {actual}"
            ),
        }
    }
}

impl Error for VerifyError {}

/// Verifies all structural, definition, and type invariants of an [`IrProgram`].
///
/// Never panics on malformed IR; collects all detected [`VerifyError`]s in
/// deterministic order.
pub fn verify_program(program: &IrProgram) -> Result<(), Vec<VerifyError>> {
    let func = &program.entry;
    let mut errors = Vec::new();

    if func.blocks.is_empty() {
        errors.push(VerifyError::MissingEntryBlock);
        return Err(errors);
    }

    let mut defined = vec![false; func.value_categories.len()];

    for (index, block) in func.blocks.iter().enumerate() {
        if block.id.index() != index {
            errors.push(VerifyError::BlockIdMismatch {
                index,
                actual: block.id,
            });
        }

        let block_id = block.id;

        for inst in &block.instructions {
            match inst {
                Instruction::NumberConst { result, .. } => {
                    define_result(
                        *result,
                        ValueCategory::Number,
                        block_id,
                        &func.value_categories,
                        &mut defined,
                        &mut errors,
                    );
                }
                Instruction::NumberBinary {
                    result, lhs, rhs, ..
                } => {
                    check_operand(
                        *lhs,
                        Some(ValueCategory::Number),
                        block_id,
                        &func.value_categories,
                        &defined,
                        &mut errors,
                    );
                    check_operand(
                        *rhs,
                        Some(ValueCategory::Number),
                        block_id,
                        &func.value_categories,
                        &defined,
                        &mut errors,
                    );
                    define_result(
                        *result,
                        ValueCategory::Number,
                        block_id,
                        &func.value_categories,
                        &mut defined,
                        &mut errors,
                    );
                }
                Instruction::HostCall { result, args, .. } => {
                    for &arg in args {
                        check_operand(
                            arg,
                            None,
                            block_id,
                            &func.value_categories,
                            &defined,
                            &mut errors,
                        );
                    }
                    if let Some(res) = result {
                        define_result(
                            *res,
                            ValueCategory::Dynamic,
                            block_id,
                            &func.value_categories,
                            &mut defined,
                            &mut errors,
                        );
                    }
                }
            }
        }

        match &block.terminator {
            None => errors.push(VerifyError::MissingTerminator { block: block_id }),
            Some(Terminator::ReturnNormal { value, .. }) => {
                if let Some(val) = value {
                    check_operand(
                        *val,
                        None,
                        block_id,
                        &func.value_categories,
                        &defined,
                        &mut errors,
                    );
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn check_operand(
    value: ValueId,
    expected: Option<ValueCategory>,
    block: BlockId,
    value_categories: &[ValueCategory],
    defined: &[bool],
    errors: &mut Vec<VerifyError>,
) {
    let Some(&actual) = value_categories.get(value.index()) else {
        errors.push(VerifyError::UndefinedValue { value, block });
        return;
    };

    if !defined[value.index()] {
        errors.push(VerifyError::UseBeforeDefinition { value, block });
    }

    if let Some(exp) = expected
        && actual != exp
    {
        errors.push(VerifyError::TypeMismatch {
            expected: exp,
            actual,
            value,
            block,
        });
    }
}

fn define_result(
    value: ValueId,
    expected: ValueCategory,
    block: BlockId,
    value_categories: &[ValueCategory],
    defined: &mut [bool],
    errors: &mut Vec<VerifyError>,
) {
    let Some(&actual) = value_categories.get(value.index()) else {
        errors.push(VerifyError::UndefinedValue { value, block });
        return;
    };

    if defined[value.index()] {
        errors.push(VerifyError::DuplicateValueId { value, block });
    } else {
        defined[value.index()] = true;
    }

    if actual != expected {
        errors.push(VerifyError::TypeMismatch {
            expected,
            actual,
            value,
            block,
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/verify.rs"]
mod tests;
