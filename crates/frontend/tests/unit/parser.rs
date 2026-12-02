use njc_diagnostics::{
    CODE_SYNTAX_ERROR, DiagnosticCategory, Severity, SourceFile, SourceId, Span,
};
use oxc_allocator::Allocator;
use oxc_diagnostics::{LabeledSpan, OxcDiagnostic};

use super::{convert_oxc_diagnostic, parse_script, to_njc_span};

#[test]
fn parses_valid_script_and_rejects_fatal_and_recoverable_errors() {
    let allocator = Allocator::default();

    let ok = SourceFile::from_text(SourceId::new(0), "ok.js", "\"use strict\"; 1 + 2;");
    assert!(parse_script(&allocator, &ok).is_ok());

    // Fatal syntax error (`fatal_error == true`).
    let fatal = SourceFile::from_text(SourceId::new(1), "fatal.js", "\"use strict\"; let = ;");
    let fatal_diags = parse_script(&allocator, &fatal).expect_err("must reject fatal syntax error");
    assert!(!fatal_diags.is_empty());
    assert_eq!(fatal_diags[0].code, CODE_SYNTAX_ERROR);
    assert_eq!(fatal_diags[0].category, DiagnosticCategory::SyntaxError);

    // Recoverable syntax error (`fatal_error == false`, `diagnostics` non-empty).
    let recoverable =
        SourceFile::from_text(SourceId::new(2), "rec.js", "\"use strict\"; return 1;");
    let rec_diags =
        parse_script(&allocator, &recoverable).expect_err("must reject top-level return");
    assert!(!rec_diags.is_empty());
    assert_eq!(rec_diags[0].code, CODE_SYNTAX_ERROR);
}

#[test]
fn converts_oxc_diagnostic_fields_labels_and_severities() {
    let source = SourceFile::from_text(SourceId::new(7), "conv.js", "0123456789");

    // Primary + secondary label + note + help + Warning severity.
    let oxc_warn = OxcDiagnostic::warn("warn msg")
        .with_labels([
            LabeledSpan::new_with_span(Some("secondary".into()), oxc_span::Span::new(1, 3)),
            LabeledSpan::new_primary_with_span(Some("primary".into()), oxc_span::Span::new(4, 8)),
        ])
        .with_note("some note")
        .with_help("some help");

    let diag_warn = convert_oxc_diagnostic(&source, &oxc_warn);
    assert_eq!(diag_warn.code, CODE_SYNTAX_ERROR);
    assert_eq!(diag_warn.severity, Severity::Warning);
    assert_eq!(diag_warn.message, "warn msg");
    assert_eq!(diag_warn.source_id, Some(SourceId::new(7)));
    assert_eq!(diag_warn.primary_span, Some(Span::new(4, 8)));
    assert_eq!(diag_warn.labels.len(), 2);
    assert!(!diag_warn.labels[0].is_primary);
    assert!(diag_warn.labels[1].is_primary);
    assert_eq!(diag_warn.notes, vec!["some note"]);
    assert_eq!(diag_warn.help.as_deref(), Some("some help"));

    // Advice severity, no primary flag (falls back to first label), clamped span.
    let oxc_advice = OxcDiagnostic::error("advice msg")
        .with_label(LabeledSpan::underline(oxc_span::Span::new(2, 999)));
    let mut oxc_advice = oxc_advice;
    oxc_advice.severity = oxc_diagnostics::Severity::Advice;
    let diag_advice = convert_oxc_diagnostic(&source, &oxc_advice);
    assert_eq!(diag_advice.severity, Severity::Note);
    assert_eq!(diag_advice.primary_span, Some(Span::new(2, 10)));
    assert_eq!(diag_advice.labels[0].message, None);

    // No labels at all, Error severity.
    let oxc_no_label = OxcDiagnostic::error("bare error");
    let diag_bare = convert_oxc_diagnostic(&source, &oxc_no_label);
    assert_eq!(diag_bare.severity, Severity::Error);
    assert_eq!(diag_bare.primary_span, None);
    assert!(diag_bare.labels.is_empty());
    assert!(diag_bare.notes.is_empty());
    assert_eq!(diag_bare.help, None);

    assert_eq!(to_njc_span(oxc_span::Span::new(5, 2), 10), Span::new(5, 5));
}
