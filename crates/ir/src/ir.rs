//! Core NativeJS intermediate representation types.

use std::fmt;

use njc_diagnostics::Span;
use njc_diagnostics::source::SourceId;

/// Opaque SSA-like value identifier within an [`IrFunction`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueId(u32);

impl ValueId {
    /// Creates a [`ValueId`] from a raw `u32` index.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns this value identifier as a `usize` slice index.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Returns the underlying `u32` value.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

impl fmt::Display for ValueId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "%{}", self.0)
    }
}

/// Opaque basic block identifier within an [`IrFunction`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(u32);

impl BlockId {
    /// The entry basic block (`bb0`) of every [`IrFunction`].
    pub const ENTRY: Self = Self(0);

    /// Creates a [`BlockId`] from a raw `u32` index.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns this block identifier as a `usize` slice index.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Returns the underlying `u32` value.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

impl fmt::Display for BlockId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bb{}", self.0)
    }
}

/// Static representation category of an IR value.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ValueCategory {
    /// Unboxed IEEE-754 `f64` ECMAScript `Number`.
    Number,
    /// NaN-boxed dynamic ECMAScript value.
    Dynamic,
}

impl fmt::Display for ValueCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number => f.write_str("number"),
            Self::Dynamic => f.write_str("dynamic"),
        }
    }
}

/// Binary arithmetic operators on unboxed `Number` values.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum BinaryArithOp {
    /// IEEE-754 addition (`+`).
    Add,
    /// IEEE-754 subtraction (`-`).
    Sub,
    /// IEEE-754 multiplication (`*`).
    Mul,
    /// IEEE-754 division (`/`).
    Div,
    /// ECMAScript truncating remainder (`%`).
    Rem,
    /// ECMAScript exponentiation (`**`).
    Exp,
}

impl fmt::Display for BinaryArithOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Add => "add.f64",
            Self::Sub => "sub.f64",
            Self::Mul => "mul.f64",
            Self::Div => "div.f64",
            Self::Rem => "rem.f64",
            Self::Exp => "exp.f64",
        };
        f.write_str(name)
    }
}

/// Host-provided operations with observable side effects.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum HostOp {
    /// `console.log(...)` host output binding.
    ConsoleLog,
}

impl fmt::Display for HostOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConsoleLog => f.write_str("console.log"),
        }
    }
}

/// A single IR instruction inside a [`BasicBlock`].
#[derive(Clone, Debug, PartialEq)]
pub enum Instruction {
    /// Materializes a constant IEEE-754 `f64` [`ValueCategory::Number`] value.
    NumberConst {
        /// Destination value ID.
        result: ValueId,
        /// Constant `f64` value.
        value: f64,
        /// Optional source span provenance.
        span: Option<Span>,
    },
    /// Performs a binary arithmetic operation on two `Number` operands.
    NumberBinary {
        /// Destination value ID.
        result: ValueId,
        /// Arithmetic operator.
        op: BinaryArithOp,
        /// Left-hand side operand.
        lhs: ValueId,
        /// Right-hand side operand.
        rhs: ValueId,
        /// Optional source span provenance.
        span: Option<Span>,
    },
    /// Invokes a host operation with observable side effects.
    HostCall {
        /// Optional destination value ID (must be [`ValueCategory::Dynamic`] if `Some`).
        result: Option<ValueId>,
        /// Host operation to invoke.
        op: HostOp,
        /// Argument value IDs evaluated in order.
        args: Vec<ValueId>,
        /// Optional source span provenance.
        span: Option<Span>,
    },
}

/// Control-flow terminator at the end of a [`BasicBlock`].
#[derive(Clone, Debug, PartialEq)]
pub enum Terminator {
    /// Returns normally from the current [`IrFunction`].
    ReturnNormal {
        /// Optional return value ID.
        value: Option<ValueId>,
        /// Optional source span provenance.
        span: Option<Span>,
    },
}

/// A basic block containing a sequence of [`Instruction`]s and an optional [`Terminator`].
#[derive(Clone, Debug, PartialEq)]
pub struct BasicBlock {
    /// Block identifier (must match its index in [`IrFunction::blocks`]).
    pub id: BlockId,
    /// Ordered instructions in this block.
    pub instructions: Vec<Instruction>,
    /// Block terminator (required by the verifier).
    pub terminator: Option<Terminator>,
}

impl BasicBlock {
    /// Creates an empty [`BasicBlock`] with no terminator.
    #[must_use]
    pub fn new(id: BlockId) -> Self {
        Self {
            id,
            instructions: Vec::new(),
            terminator: None,
        }
    }
}

/// A single IR function with typed values and explicit basic blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct IrFunction {
    /// Function name (e.g., `"main"`).
    pub name: String,
    /// Static [`ValueCategory`] for each [`ValueId`], indexed by [`ValueId::index`].
    pub value_categories: Vec<ValueCategory>,
    /// Basic blocks in this function; block 0 is [`BlockId::ENTRY`].
    pub blocks: Vec<BasicBlock>,
}

impl IrFunction {
    /// Creates a new [`IrFunction`] with an empty entry block (`bb0`).
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value_categories: Vec::new(),
            blocks: vec![BasicBlock::new(BlockId::ENTRY)],
        }
    }

    /// Allocates a new [`ValueId`] with the given [`ValueCategory`].
    pub fn alloc_value(&mut self, cat: ValueCategory) -> ValueId {
        let id = ValueId::new(self.value_categories.len() as u32);
        self.value_categories.push(cat);
        id
    }

    /// Appends an [`Instruction`] to the specified basic block.
    ///
    /// # Panics
    ///
    /// Panics if `block` is out of bounds of `self.blocks`.
    pub fn push_inst(&mut self, block: BlockId, inst: Instruction) {
        self.blocks[block.index()].instructions.push(inst);
    }

    /// Sets the [`Terminator`] of the specified basic block.
    ///
    /// # Panics
    ///
    /// Panics if `block` is out of bounds of `self.blocks`.
    pub fn set_terminator(&mut self, block: BlockId, term: Terminator) {
        self.blocks[block.index()].terminator = Some(term);
    }
}

/// A compiled NativeJS IR program rooted at an entry [`IrFunction`].
#[derive(Clone, Debug, PartialEq)]
pub struct IrProgram {
    /// Source file identifier from `njc-diagnostics`.
    pub source_id: SourceId,
    /// Entrypoint function for the script/program.
    pub entry: IrFunction,
}

impl IrProgram {
    /// Creates a new [`IrProgram`] with the given [`SourceId`] and entry [`IrFunction`].
    #[must_use]
    pub fn new(source_id: SourceId, entry: IrFunction) -> Self {
        Self { source_id, entry }
    }
}

#[cfg(test)]
#[path = "../tests/unit/ir.rs"]
mod tests;
