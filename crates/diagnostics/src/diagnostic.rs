//! Structured compiler diagnostics, error codes, categories, and sorting.

use std::fmt;

use crate::source::{SourceId, Span};

/// Diagnostic severity level.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Fatal or compilation-blocking error.
    Error,
    /// Non-fatal warning.
    Warning,
    /// Informational note attached to a diagnostic.
    Note,
}

impl Severity {
    /// Returns the lowercase string label for this severity.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// High-level compiler phase or policy category for a [`Diagnostic`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticCategory {
    /// Lexer or parser syntax error.
    SyntaxError,
    /// Strict-mode policy violation or rejected sloppy-mode construct.
    StrictPolicy,
    /// Valid ECMAScript syntax that is outside the supported `njc` subset.
    UnsupportedSyntax,
    /// Source file I/O or UTF-8 decoding failure.
    SourceInput,
    /// Unexpected internal compiler error.
    InternalError,
}

/// Stable, machine-readable diagnostic code (e.g., `NJC-0100`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DiagnosticCode(pub &'static str);

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// Source file I/O or UTF-8 decoding error code.
pub const CODE_SOURCE_INPUT: DiagnosticCode = DiagnosticCode("NJC-0001");
/// ECMAScript syntax error code.
pub const CODE_SYNTAX_ERROR: DiagnosticCode = DiagnosticCode("NJC-0100");
/// Strict-mode early error code.
pub const CODE_STRICT_EARLY_ERROR: DiagnosticCode = DiagnosticCode("NJC-0101");
/// Strict-mode entry or policy rejection code.
pub const CODE_STRICT_POLICY: DiagnosticCode = DiagnosticCode("NJC-0200");
/// Unsupported ECMAScript syntax or feature code.
pub const CODE_UNSUPPORTED_SYNTAX: DiagnosticCode = DiagnosticCode("NJC-0300");
/// Internal compiler error code.
pub const CODE_INTERNAL_ERROR: DiagnosticCode = DiagnosticCode("NJC-0900");

/// Source span annotation attached to a [`Diagnostic`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// Source file containing the labeled span.
    pub source_id: SourceId,
    /// Byte span within `source_id`.
    pub span: Span,
    /// Optional inline explanation for this span.
    pub message: Option<String>,
    /// Whether this label marks the primary diagnostic location.
    pub is_primary: bool,
}

/// A structured compiler diagnostic with stable code, category, severity, and spans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable diagnostic code.
    pub code: DiagnosticCode,
    /// Compiler category for this diagnostic.
    pub category: DiagnosticCategory,
    /// Severity level.
    pub severity: Severity,
    /// Primary human-readable diagnostic message.
    pub message: String,
    /// Optional primary source file identifier.
    pub source_id: Option<SourceId>,
    /// Optional primary byte span within `source_id`.
    pub primary_span: Option<Span>,
    /// Additional or primary source labels.
    pub labels: Vec<Label>,
    /// Supplemental notes displayed after the snippet.
    pub notes: Vec<String>,
    /// Optional remediation hint displayed after notes.
    pub help: Option<String>,
}

impl Diagnostic {
    /// Creates a new [`Diagnostic`] with the given code, category, severity, and message.
    #[must_use]
    pub fn new(
        code: DiagnosticCode,
        category: DiagnosticCategory,
        severity: Severity,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            category,
            severity,
            message: message.into(),
            source_id: None,
            primary_span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            help: None,
        }
    }

    /// Creates a new [`Severity::Error`] diagnostic.
    #[must_use]
    pub fn error(
        code: DiagnosticCode,
        category: DiagnosticCategory,
        message: impl Into<String>,
    ) -> Self {
        Self::new(code, category, Severity::Error, message)
    }

    /// Attaches a primary [`SourceId`] and [`Span`] to this diagnostic.
    #[must_use]
    pub fn with_span(mut self, source_id: SourceId, span: Span) -> Self {
        self.source_id = Some(source_id);
        self.primary_span = Some(span);
        self
    }

    /// Appends a [`Label`] to this diagnostic.
    #[must_use]
    pub fn with_label(mut self, label: Label) -> Self {
        self.labels.push(label);
        self
    }

    /// Appends a note line to this diagnostic.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Sets the optional help message for this diagnostic.
    #[must_use]
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
}

/// Sorts diagnostics deterministically by `(source_id, primary_span, code, severity, message)`.
pub fn sort_diagnostics(diags: &mut [Diagnostic]) {
    diags.sort_by(|a, b| {
        (
            a.source_id,
            a.primary_span,
            a.code,
            a.severity,
            a.message.as_str(),
        )
            .cmp(&(
                b.source_id,
                b.primary_span,
                b.code,
                b.severity,
                b.message.as_str(),
            ))
    });
}

#[cfg(test)]
#[path = "../tests/unit/diagnostic.rs"]
mod tests;
