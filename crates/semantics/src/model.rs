//! Lifetime-free semantic representation for NativeJS (`njc`).
//!
//! All types in this module are fully owned and independent of Oxc AST
//! lifetimes (`'a`), ensuring parser AST nodes never escape semantic analysis.

use njc_diagnostics::{SourceId, Span};

/// Static semantic value type within the Week 2 NativeJS subset.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SemanticType {
    /// IEEE-754 binary64 ECMAScript `Number`.
    Number,
    /// ECMAScript `Undefined` (e.g., the return value of `console.log`).
    Undefined,
}

/// Supported binary arithmetic operators (ECMA-262 §13.6–§13.8, §13.15).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SemanticArithOp {
    /// Addition (`+`).
    Add,
    /// Subtraction (`-`).
    Sub,
    /// Multiplication (`*`).
    Mul,
    /// Division (`/`).
    Div,
    /// Remainder (`%`).
    Rem,
    /// Exponentiation (`**`).
    Exp,
}

/// Resolved host environment binding.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum HostBinding {
    /// `console.log(...)` host output function (`GOAL.md` §8.3).
    ConsoleLog,
}

/// An owned, type-validated semantic expression.
#[derive(Clone, Debug, PartialEq)]
pub enum SemanticExpr {
    /// Numeric literal evaluated as an IEEE-754 binary64 `Number`.
    NumberLiteral {
        /// Evaluated `f64` value.
        value: f64,
        /// Source byte span.
        span: Span,
    },
    /// Binary arithmetic expression with `Number`-typed operands.
    BinaryArith {
        /// Arithmetic operator.
        op: SemanticArithOp,
        /// Left-hand side operand (evaluated first).
        lhs: Box<SemanticExpr>,
        /// Right-hand side operand (evaluated second).
        rhs: Box<SemanticExpr>,
        /// Source byte span.
        span: Span,
    },
    /// Direct call to a resolved host binding.
    HostCall {
        /// Resolved host target.
        target: HostBinding,
        /// Argument expressions (evaluated left-to-right).
        args: Vec<SemanticExpr>,
        /// Source byte span.
        span: Span,
    },
}

impl SemanticExpr {
    /// Returns the static [`SemanticType`] produced by this expression.
    #[must_use]
    pub const fn ty(&self) -> SemanticType {
        match self {
            Self::NumberLiteral { .. } | Self::BinaryArith { .. } => SemanticType::Number,
            Self::HostCall { .. } => SemanticType::Undefined,
        }
    }

    /// Returns the source [`Span`] of this expression.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::NumberLiteral { span, .. }
            | Self::BinaryArith { span, .. }
            | Self::HostCall { span, .. } => *span,
        }
    }
}

/// An owned semantic statement.
#[derive(Clone, Debug, PartialEq)]
pub enum SemanticStmt {
    /// Expression statement evaluated for its side effects or completion value.
    Expr {
        /// Inner semantic expression.
        expr: SemanticExpr,
        /// Source byte span of the statement.
        span: Span,
    },
}

/// Complete, lifetime-free semantic representation of a validated script.
#[derive(Clone, Debug, PartialEq)]
pub struct SemanticProgram {
    /// Identifier of the source file from which this program was analyzed.
    pub source_id: SourceId,
    /// Ordered list of semantic statements in the program body.
    pub statements: Vec<SemanticStmt>,
}

#[cfg(test)]
#[path = "../tests/unit/model.rs"]
mod tests;
