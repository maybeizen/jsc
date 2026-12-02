use super::*;

#[test]
fn severity_labels_and_display() {
    assert_eq!(Severity::Error.as_str(), "error");
    assert_eq!(Severity::Warning.as_str(), "warning");
    assert_eq!(Severity::Note.as_str(), "note");

    assert_eq!(Severity::Error.to_string(), "error");
    assert_eq!(Severity::Warning.to_string(), "warning");
    assert_eq!(Severity::Note.to_string(), "note");
}

#[test]
fn diagnostic_codes_display_and_constants() {
    assert_eq!(CODE_SOURCE_INPUT.to_string(), "NJC-0001");
    assert_eq!(CODE_SYNTAX_ERROR.to_string(), "NJC-0100");
    assert_eq!(CODE_STRICT_EARLY_ERROR.to_string(), "NJC-0101");
    assert_eq!(CODE_STRICT_POLICY.to_string(), "NJC-0200");
    assert_eq!(CODE_UNSUPPORTED_SYNTAX.to_string(), "NJC-0300");
    assert_eq!(CODE_INTERNAL_ERROR.to_string(), "NJC-0900");
}

#[test]
fn diagnostic_builders_populate_fields() {
    let sid = SourceId::new(0);
    let span = Span::new(4, 9);
    let label = Label {
        source_id: sid,
        span: Span::new(0, 3),
        message: Some("declared here".to_owned()),
        is_primary: false,
    };

    let diag = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "unexpected token",
    )
    .with_span(sid, span)
    .with_label(label.clone())
    .with_note("strict mode script")
    .with_help("remove the extra token");

    assert_eq!(diag.code, CODE_SYNTAX_ERROR);
    assert_eq!(diag.category, DiagnosticCategory::SyntaxError);
    assert_eq!(diag.severity, Severity::Error);
    assert_eq!(diag.message, "unexpected token");
    assert_eq!(diag.source_id, Some(sid));
    assert_eq!(diag.primary_span, Some(span));
    assert_eq!(diag.labels, vec![label]);
    assert_eq!(diag.notes, vec!["strict mode script"]);
    assert_eq!(diag.help.as_deref(), Some("remove the extra token"));

    let warn = Diagnostic::new(
        CODE_STRICT_POLICY,
        DiagnosticCategory::StrictPolicy,
        Severity::Warning,
        "missing directive",
    );
    assert_eq!(warn.severity, Severity::Warning);
    assert_eq!(warn.source_id, None);
    assert_eq!(warn.primary_span, None);
}

#[test]
fn sort_diagnostics_is_deterministic() {
    let s0 = SourceId::new(0);
    let s1 = SourceId::new(1);

    let d_no_src = Diagnostic::error(
        CODE_SOURCE_INPUT,
        DiagnosticCategory::SourceInput,
        "cannot read file",
    );
    let d_s1 = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "later file",
    )
    .with_span(s1, Span::new(0, 1));
    let d_s0_late = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "later span",
    )
    .with_span(s0, Span::new(10, 12));
    let d_s0_early_warn = Diagnostic::new(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        Severity::Warning,
        "warning",
    )
    .with_span(s0, Span::new(2, 4));
    let d_s0_early_err_b = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "b message",
    )
    .with_span(s0, Span::new(2, 4));
    let d_s0_early_err_a = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "a message",
    )
    .with_span(s0, Span::new(2, 4));

    let mut diags = vec![
        d_s1.clone(),
        d_s0_late.clone(),
        d_s0_early_warn.clone(),
        d_no_src.clone(),
        d_s0_early_err_b.clone(),
        d_s0_early_err_a.clone(),
    ];
    sort_diagnostics(&mut diags);

    assert_eq!(
        diags,
        vec![
            d_no_src,
            d_s0_early_err_a,
            d_s0_early_err_b,
            d_s0_early_warn,
            d_s0_late,
            d_s1,
        ]
    );
}
