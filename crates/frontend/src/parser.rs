//! Oxc `0.160.0` `Script` parser adapter and diagnostic conversion.

use njc_diagnostics::{
    CODE_SYNTAX_ERROR, Diagnostic, DiagnosticCategory, Label, Severity, SourceFile, Span,
    sort_diagnostics,
};
use oxc_allocator::Allocator;
use oxc_ast::ast::Program;
use oxc_diagnostics::{OxcDiagnostic, Severity as OxcSeverity};
use oxc_parser::Parser;
use oxc_span::SourceType;

/// Converts an Oxc byte [`oxc_span::Span`] into an [`njc_diagnostics::Span`],
/// clamped to `source_len`.
#[must_use]
pub(crate) fn to_njc_span(span: oxc_span::Span, source_len: usize) -> Span {
    Span::new(span.start, span.end).clamp_to(source_len)
}

/// Parses `source` under [`SourceType::script()`] and rejects any parse with
/// `fatal_error` or non-empty diagnostics.
pub(crate) fn parse_script<'a>(
    allocator: &'a Allocator,
    source: &'a SourceFile,
) -> Result<Program<'a>, Vec<Diagnostic>> {
    let ret = Parser::new(allocator, source.text(), SourceType::script()).parse();
    if ret.fatal_error || !ret.diagnostics.is_empty() {
        let mut diags: Vec<Diagnostic> = ret
            .diagnostics
            .iter()
            .map(|oxc| convert_oxc_diagnostic(source, oxc))
            .collect();
        sort_diagnostics(&mut diags);
        return Err(diags);
    }
    Ok(ret.program)
}

/// Converts a single [`OxcDiagnostic`] into an [`njc_diagnostics::Diagnostic`].
#[must_use]
pub(crate) fn convert_oxc_diagnostic(source: &SourceFile, oxc: &OxcDiagnostic) -> Diagnostic {
    let source_id = source.id();
    let source_len = source.len();
    let severity = match oxc.severity {
        OxcSeverity::Error => Severity::Error,
        OxcSeverity::Warning => Severity::Warning,
        OxcSeverity::Advice => Severity::Note,
    };

    let mut diag = Diagnostic::new(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        severity,
        oxc.message.as_ref(),
    );

    let primary_span = oxc
        .labels
        .iter()
        .find(|label| label.primary())
        .or_else(|| oxc.labels.first())
        .map(|label| to_njc_span(label.span(), source_len));

    if let Some(span) = primary_span {
        diag = diag.with_span(source_id, span);
    }

    for labeled in &oxc.labels {
        diag = diag.with_label(Label {
            source_id,
            span: to_njc_span(labeled.span(), source_len),
            message: labeled.label().map(str::to_owned),
            is_primary: labeled.primary(),
        });
    }

    if let Some(note) = &oxc.note {
        diag = diag.with_note(note.as_ref());
    }

    if let Some(help) = &oxc.help {
        diag = diag.with_help(help.as_ref());
    }

    diag
}

#[cfg(test)]
#[path = "../tests/unit/parser.rs"]
mod tests;
