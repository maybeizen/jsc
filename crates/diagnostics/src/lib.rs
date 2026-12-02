//! Source-aware compiler diagnostics for NativeJS (`njc`).
//!
//! Provides immutable UTF-8 source management ([`SourceMap`], [`SourceFile`],
//! [`SourceId`], [`Span`], [`LineColumn`]), structured compiler diagnostics
//! ([`Diagnostic`], [`DiagnosticCode`], [`DiagnosticCategory`], [`Severity`],
//! [`Label`]), deterministic diagnostic sorting, and color-free rendering.

pub mod diagnostic;
pub mod render;
pub mod source;

pub use diagnostic::{
    CODE_INTERNAL_ERROR, CODE_SOURCE_INPUT, CODE_STRICT_EARLY_ERROR, CODE_STRICT_POLICY,
    CODE_SYNTAX_ERROR, CODE_UNSUPPORTED_SYNTAX, Diagnostic, DiagnosticCategory, DiagnosticCode,
    Label, Severity, sort_diagnostics,
};
pub use render::{render_diagnostic, render_diagnostics};
pub use source::{LineColumn, SourceFile, SourceId, SourceInputError, SourceMap, Span};
