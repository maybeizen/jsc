use super::*;
use crate::SourceId;
use crate::diagnostic::{
    CODE_SOURCE_INPUT, CODE_SYNTAX_ERROR, CODE_UNSUPPORTED_SYNTAX, DiagnosticCategory, Label,
    Severity,
};

#[test]
fn render_basic_diagnostic_with_notes_help_and_labels() {
    let mut sources = SourceMap::new();
    let sid = sources.add_text("main.js", "let x = 1;\nlet y = @;\n");

    let diag = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "unexpected character `@`",
    )
    .with_span(sid, Span::new(19, 20))
    .with_label(Label {
        source_id: sid,
        span: Span::new(0, 3),
        message: Some("previous binding".to_owned()),
        is_primary: false,
    })
    .with_label(Label {
        source_id: sid,
        span: Span::new(19, 20),
        message: None,
        is_primary: true,
    })
    .with_note("expected an expression")
    .with_help("replace `@` with a valid literal");

    let rendered = render_diagnostic(&diag, &sources);
    let expected = "\
error[NJC-0100]: unexpected character `@`
 --> main.js:2:9
   |
 2 | let y = @;
   |         ^
 --> main.js:1:1
   |
 1 | let x = 1;
   | --- previous binding
 --> main.js:2:9
   |
 2 | let y = @;
   |         ^
 = note: expected an expression
 = help: replace `@` with a valid literal";
    assert_eq!(rendered, expected);
}

#[test]
fn render_handles_missing_source_and_no_span() {
    let mut sources = SourceMap::new();
    let sid = sources.add_text("file.js", "let x = 1;");

    let no_source = Diagnostic::error(
        CODE_SOURCE_INPUT,
        DiagnosticCategory::SourceInput,
        "missing file",
    );
    assert_eq!(
        render_diagnostic(&no_source, &sources),
        "error[NJC-0001]: missing file"
    );

    let unknown_source =
        Diagnostic::error(CODE_SOURCE_INPUT, DiagnosticCategory::SourceInput, "bad id")
            .with_span(SourceId::new(42), Span::new(0, 1))
            .with_label(Label {
                source_id: SourceId::new(99),
                span: Span::empty(0),
                message: Some("ignored".to_owned()),
                is_primary: false,
            });
    assert_eq!(
        render_diagnostic(&unknown_source, &sources),
        "error[NJC-0001]: bad id"
    );

    let source_no_span = Diagnostic::new(
        CODE_UNSUPPORTED_SYNTAX,
        DiagnosticCategory::UnsupportedSyntax,
        Severity::Warning,
        "file-level warning",
    );
    let mut with_src = source_no_span;
    with_src.source_id = Some(sid);
    assert_eq!(
        render_diagnostic(&with_src, &sources),
        "warning[NJC-0300]: file-level warning\n --> file.js"
    );
}

#[test]
fn render_handles_unicode_tabs_eof_zero_len_and_multiline_spans() {
    let mut sources = SourceMap::new();
    // Tab + unicode '🦀' + newline + second line
    let sid = sources.add_text("uni.js", "\tlet 🦀 = 1;\nlet b = 2;");

    // Zero-length span at EOF
    let eof_diag = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "unexpected EOF",
    )
    .with_span(sid, Span::empty(999));
    let eof_out = render_diagnostic(&eof_diag, &sources);
    assert!(eof_out.contains(" --> uni.js:2:11"));
    assert!(eof_out.contains("2 | let b = 2;"));
    assert!(eof_out.contains("           ^"));

    // Tab + multibyte char alignment (tab = 1 col, '🦀' = 1 col)
    let tab_diag = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "emoji identifier",
    )
    .with_span(sid, Span::new(5, 9));
    let tab_out = render_diagnostic(&tab_diag, &sources);
    assert!(tab_out.contains(" --> uni.js:1:6"));
    assert!(tab_out.contains("     ^"));

    // Multiline span highlights to end of start line
    let multi_diag = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "multiline",
    )
    .with_span(sid, Span::new(5, 20));
    let multi_out = render_diagnostic(&multi_diag, &sources);
    assert!(multi_out.contains("     ^^^^^"));
}

#[test]
fn render_caps_very_long_lines_cleanly() {
    let mut sources = SourceMap::new();

    // Case 1: long line with caret near the start (window_start == 0, trailing "...")
    let long_start = format!("let a = {};", "x".repeat(200));
    let sid1 = sources.add_text("long1.js", long_start);
    let d1 = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "near start",
    )
    .with_span(sid1, Span::new(4, 5));
    let out1 = render_diagnostic(&d1, &sources);
    assert!(out1.contains("let a = "));
    assert!(out1.contains("..."));
    assert!(!out1.contains(&"x".repeat(150)));

    // Case 2: long line with caret in the middle (both leading and trailing "...")
    let long_mid = format!("{}@{}", "a".repeat(100), "b".repeat(100));
    let sid2 = sources.add_text("long2.js", long_mid);
    let d2 = Diagnostic::error(
        CODE_SYNTAX_ERROR,
        DiagnosticCategory::SyntaxError,
        "in middle",
    )
    .with_span(sid2, Span::new(100, 101));
    let out2 = render_diagnostic(&d2, &sources);
    assert!(out2.contains("..."));
    assert!(out2.contains('@'));

    // Case 3: long line with caret at the very end (leading "...", no trailing "...")
    let long_end = format!("{}@", "a".repeat(200));
    let sid3 = sources.add_text("long3.js", long_end);
    let d3 = Diagnostic::error(CODE_SYNTAX_ERROR, DiagnosticCategory::SyntaxError, "at end")
        .with_span(sid3, Span::new(200, 201));
    let out3 = render_diagnostic(&d3, &sources);
    assert!(out3.contains("..."));
    assert!(out3.contains('@'));
    assert!(!out3.ends_with("..."));
}

#[test]
fn render_multiple_diagnostics_joined_by_blank_line() {
    let mut sources = SourceMap::new();
    let sid = sources.add_text("a.js", "x;\ny;");

    let d1 = Diagnostic::error(CODE_SYNTAX_ERROR, DiagnosticCategory::SyntaxError, "first")
        .with_span(sid, Span::new(0, 1));
    let d2 = Diagnostic::error(CODE_SYNTAX_ERROR, DiagnosticCategory::SyntaxError, "second")
        .with_span(sid, Span::new(3, 4));

    assert_eq!(render_diagnostics(&[], &sources), "");
    let combined = render_diagnostics(&[d1, d2], &sources);
    assert!(combined.contains("first"));
    assert!(combined.contains("\n\nerror[NJC-0100]: second"));
}
