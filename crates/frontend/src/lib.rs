//! Production JavaScript frontend for NativeJS (`njc`).
//!
//! Wraps the pinned Oxc `0.160.0` parser (`SourceType::script()`) with
//! strict-script policy enforcement ([`ADR 0002`]), ECMAScript strict-mode
//! early-error checking, and Week 2 supported-subset validation.
//!
//! # AST Ownership and Lifetime Contract
//!
//! [`ParsedScript<'a>`] borrows `'a` from both the caller-owned [`Allocator`]
//! (which holds all arena-allocated AST nodes) and the [`SourceFile`] (which
//! holds the UTF-8 source text). Oxc AST types must never escape past the
//! lowering stage (`GOAL.md` §4).
//!
//! ```
//! use njc_diagnostics::{SourceFile, SourceId};
//! use njc_frontend::{SyntaxCategory, classify_diagnostics, parse_and_validate};
//! use oxc_allocator::Allocator;
//!
//! let allocator = Allocator::default();
//! let source = SourceFile::from_text(
//!     SourceId::new(0),
//!     "hello.js",
//!     "\"use strict\"; console.log(20 + 22);",
//! );
//!
//! let parsed = parse_and_validate(&allocator, &source).expect("valid Week 2 script");
//! assert_eq!(parsed.source_id(), source.id());
//! assert_eq!(parsed.program().body.len(), 1);
//! assert_eq!(classify_diagnostics(&[]), SyntaxCategory::Supported);
//! ```

#![forbid(unsafe_code)]

mod parser;
mod strict;
mod subset;

use njc_diagnostics::{
    CODE_SOURCE_INPUT, Diagnostic, DiagnosticCategory, SourceFile, SourceId, Span, sort_diagnostics,
};
use oxc_allocator::Allocator;
use oxc_ast::ast::Program;

/// Maximum source file size in bytes accepted by the Oxc `0.160.0` parser.
const MAX_SOURCE_BYTES: usize = if size_of::<usize>() >= 8 {
    (u32::MAX as usize) - 256
} else {
    isize::MAX as usize
};

/// A parsed and validated strict-mode ECMAScript `Script` AST.
///
/// The lifetime `'a` ties the AST to the [`Allocator`] and [`SourceFile`] used
/// during parsing.
#[derive(Debug)]
pub struct ParsedScript<'a> {
    source_id: SourceId,
    program: Program<'a>,
}

impl<'a> ParsedScript<'a> {
    /// Returns the [`SourceId`] of the parsed source file.
    #[must_use]
    pub const fn source_id(&self) -> SourceId {
        self.source_id
    }

    /// Returns a shared reference to the underlying Oxc [`Program`].
    #[must_use]
    pub const fn program(&self) -> &Program<'a> {
        &self.program
    }

    /// Consumes this wrapper and returns the underlying Oxc [`Program`].
    #[must_use]
    pub fn into_program(self) -> Program<'a> {
        self.program
    }
}

/// High-level frontend classification of a diagnostic set.
///
/// Ordered from lowest to highest precedence when classifying multiple
/// diagnostics.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SyntaxCategory {
    /// No diagnostics; valid strict-mode script within the supported subset.
    Supported,
    /// Valid strict-mode ECMAScript outside the current supported subset.
    UnsupportedSubset,
    /// Valid ECMAScript `Script` rejected by NativeJS strict-script policy.
    StrictPolicyViolation,
    /// Invalid ECMAScript syntax or strict-mode early error.
    SyntaxOrEarlyError,
    /// Internal compiler error or source-input failure.
    InternalError,
}

/// Classifies a slice of [`Diagnostic`]s into a single [`SyntaxCategory`].
///
/// Empty slices return [`SyntaxCategory::Supported`]. Non-empty slices return
/// the highest-precedence category present (`InternalError` >
/// `SyntaxOrEarlyError` > `StrictPolicyViolation` > `UnsupportedSubset`).
#[must_use]
pub fn classify_diagnostics(diags: &[Diagnostic]) -> SyntaxCategory {
    diags
        .iter()
        .map(|diag| match diag.category {
            DiagnosticCategory::UnsupportedSyntax => SyntaxCategory::UnsupportedSubset,
            DiagnosticCategory::StrictPolicy => SyntaxCategory::StrictPolicyViolation,
            DiagnosticCategory::SyntaxError => SyntaxCategory::SyntaxOrEarlyError,
            DiagnosticCategory::InternalError | DiagnosticCategory::SourceInput => {
                SyntaxCategory::InternalError
            }
        })
        .max()
        .unwrap_or(SyntaxCategory::Supported)
}

/// Parses `source` as an ECMAScript `Script`, enforces NativeJS strict-script
/// policy and strict-mode early errors, and validates the Week 2 subset.
///
/// Returns `Ok(ParsedScript<'a>)` on success, or `Err(Vec<Diagnostic>)` sorted
/// deterministically on any parse, policy, early-error, or subset failure.
pub fn parse_and_validate<'a>(
    allocator: &'a Allocator,
    source: &'a SourceFile,
) -> Result<ParsedScript<'a>, Vec<Diagnostic>> {
    parse_script_with_max_bytes(allocator, source, MAX_SOURCE_BYTES)
}

/// Internal entry point allowing unit tests to exercise the source-length limit
/// without allocating 4 GiB.
pub(crate) fn parse_script_with_max_bytes<'a>(
    allocator: &'a Allocator,
    source: &'a SourceFile,
    max_bytes: usize,
) -> Result<ParsedScript<'a>, Vec<Diagnostic>> {
    if source.len() > max_bytes {
        return Err(vec![
            Diagnostic::error(
                CODE_SOURCE_INPUT,
                DiagnosticCategory::SourceInput,
                format!(
                    "source file `{}` ({} bytes) exceeds maximum supported length of {max_bytes} bytes",
                    source.name(),
                    source.len()
                ),
            )
            .with_span(source.id(), Span::empty(0)),
        ]);
    }

    let program = parser::parse_script(allocator, source)?;

    let mut strict_diags = strict::validate_strict_script(source, &program);
    if !strict_diags.is_empty() {
        sort_diagnostics(&mut strict_diags);
        return Err(strict_diags);
    }

    let mut subset_diags = subset::validate_week2_subset(source, &program);
    if !subset_diags.is_empty() {
        sort_diagnostics(&mut subset_diags);
        return Err(subset_diags);
    }

    Ok(ParsedScript {
        source_id: source.id(),
        program,
    })
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
