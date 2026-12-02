use njc_diagnostics::{
    CODE_INTERNAL_ERROR, CODE_SOURCE_INPUT, CODE_STRICT_EARLY_ERROR, CODE_STRICT_POLICY,
    CODE_SYNTAX_ERROR, CODE_UNSUPPORTED_SYNTAX, Diagnostic, DiagnosticCategory, Severity,
    SourceFile, SourceId,
};
use oxc_allocator::Allocator;

use super::{
    SyntaxCategory, classify_diagnostics, parse_and_validate, parse_script_with_max_bytes,
};

#[test]
fn parsed_script_accessors_and_into_program() {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(
        SourceId::new(3),
        "ok.js",
        "\"use strict\"; console.log(20 + 22);",
    );
    let parsed = parse_and_validate(&allocator, &source).expect("valid script");
    assert_eq!(parsed.source_id(), SourceId::new(3));
    assert_eq!(parsed.program().body.len(), 1);
    let program = parsed.into_program();
    assert!(program.has_use_strict_directive());

    let strict_err = SourceFile::from_text(SourceId::new(4), "sloppy.js", "1 + 2;");
    assert_eq!(
        classify_diagnostics(&parse_and_validate(&allocator, &strict_err).unwrap_err()),
        SyntaxCategory::StrictPolicyViolation
    );

    let syntax_err = SourceFile::from_text(SourceId::new(6), "bad.js", "\"use strict\"; let = ;");
    assert_eq!(
        classify_diagnostics(&parse_and_validate(&allocator, &syntax_err).unwrap_err()),
        SyntaxCategory::SyntaxOrEarlyError
    );

    let subset_err =
        SourceFile::from_text(SourceId::new(5), "subset.js", "\"use strict\"; let x = 1;");
    assert_eq!(
        classify_diagnostics(&parse_and_validate(&allocator, &subset_err).unwrap_err()),
        SyntaxCategory::UnsupportedSubset
    );
}

#[test]
fn max_bytes_limit_rejects_oversized_source() {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(
        SourceId::new(0),
        "big.js",
        "\"use strict\"; console.log(1);",
    );
    let diags = parse_script_with_max_bytes(&allocator, &source, 10)
        .expect_err("source exceeding max_bytes must fail");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, CODE_SOURCE_INPUT);
    assert_eq!(diags[0].category, DiagnosticCategory::SourceInput);
    assert_eq!(classify_diagnostics(&diags), SyntaxCategory::InternalError);
}

#[test]
fn classify_diagnostics_covers_all_categories_and_precedence() {
    assert_eq!(classify_diagnostics(&[]), SyntaxCategory::Supported);

    let unsupported = Diagnostic::error(
        CODE_UNSUPPORTED_SYNTAX,
        DiagnosticCategory::UnsupportedSyntax,
        "unsupported",
    );
    let policy = Diagnostic::error(
        CODE_STRICT_POLICY,
        DiagnosticCategory::StrictPolicy,
        "policy",
    );
    let syntax = Diagnostic::error(CODE_SYNTAX_ERROR, DiagnosticCategory::SyntaxError, "syntax");
    let early = Diagnostic::error(
        CODE_STRICT_EARLY_ERROR,
        DiagnosticCategory::SyntaxError,
        "early",
    );
    let source_input =
        Diagnostic::error(CODE_SOURCE_INPUT, DiagnosticCategory::SourceInput, "source");
    let internal = Diagnostic::new(
        CODE_INTERNAL_ERROR,
        DiagnosticCategory::InternalError,
        Severity::Error,
        "ice",
    );

    assert_eq!(
        classify_diagnostics(std::slice::from_ref(&unsupported)),
        SyntaxCategory::UnsupportedSubset
    );
    assert_eq!(
        classify_diagnostics(std::slice::from_ref(&policy)),
        SyntaxCategory::StrictPolicyViolation
    );
    assert_eq!(
        classify_diagnostics(std::slice::from_ref(&syntax)),
        SyntaxCategory::SyntaxOrEarlyError
    );
    assert_eq!(
        classify_diagnostics(std::slice::from_ref(&early)),
        SyntaxCategory::SyntaxOrEarlyError
    );
    assert_eq!(
        classify_diagnostics(std::slice::from_ref(&source_input)),
        SyntaxCategory::InternalError
    );
    assert_eq!(
        classify_diagnostics(std::slice::from_ref(&internal)),
        SyntaxCategory::InternalError
    );

    // Precedence: InternalError > SyntaxOrEarlyError > StrictPolicyViolation > UnsupportedSubset
    assert_eq!(
        classify_diagnostics(&[unsupported.clone(), policy.clone()]),
        SyntaxCategory::StrictPolicyViolation
    );
    assert_eq!(
        classify_diagnostics(&[unsupported.clone(), syntax.clone()]),
        SyntaxCategory::SyntaxOrEarlyError
    );
    assert_eq!(
        classify_diagnostics(&[unsupported, policy, syntax, internal]),
        SyntaxCategory::InternalError
    );
}
