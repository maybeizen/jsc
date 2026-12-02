//! Language-level IR: typed IDs, CFG, instructions, formatter, and verifier.
//!
//! Custom IR above LLVM IR; must not expose parser AST or LLVM types (`GOAL.md` §§ 4, 9).

#![forbid(unsafe_code)]

pub mod format;
pub mod ir;
pub mod verify;

pub use format::{format_f64, format_program};
pub use ir::{
    BasicBlock, BinaryArithOp, BlockId, HostOp, Instruction, IrFunction, IrProgram, Terminator,
    ValueCategory, ValueId,
};
pub use verify::{VerifyError, verify_program};
