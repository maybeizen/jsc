//! Toolchain compatibility spike (GOAL.md §4, week 1): proves the pinned Oxc
//! release compiles with the pinned Rust toolchain and exposes the parser
//! behaviour the NativeJS frontend relies on. This is not a frontend feature
//! test.
//!
//! ADR-0002 accepts the *strict script* goal and requires an explicit leading
//! `"use strict";` directive. The pinned Oxc parser does not enforce that
//! requirement itself: [`SourceType::script`] parses sloppy scripts without
//! diagnostics, so the NativeJS frontend must reject a script when its program’s
//! `has_use_strict_directive()` method returns `false`. The tests below pin
//! that parser behavior without naming `oxc_ast` directly.

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

struct ParsedScriptSummary {
    has_use_strict: bool,
    directive_count: usize,
    body_len: usize,
    diagnostics: Vec<String>,
}

/// Parses `source` under the script goal and summarizes the resulting program
/// and diagnostics without adding direct `oxc_ast` dependency edges.
fn parse_script(source: &str) -> ParsedScriptSummary {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::script()).parse();
    ParsedScriptSummary {
        has_use_strict: ret.program.has_use_strict_directive(),
        directive_count: ret.program.directives.len(),
        body_len: ret.program.body.len(),
        diagnostics: ret.diagnostics.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn script_with_use_strict_directive_parses_cleanly() {
    let summary = parse_script("\"use strict\";\nlet x = 1 + 2;\n");
    assert!(
        summary.diagnostics.is_empty(),
        "unexpected errors: {:?}",
        summary.diagnostics
    );
    assert!(summary.has_use_strict);
    assert_eq!(summary.directive_count, 1);
    assert_eq!(summary.body_len, 1);
}

#[test]
fn script_without_directive_parses_cleanly_but_is_not_strict() {
    // Oxc accepts sloppy scripts, so ADR-0002's explicit-strict requirement
    // must be enforced by the NativeJS frontend using this predicate.
    let summary = parse_script("let x = 1 + 2;\n");
    assert!(
        summary.diagnostics.is_empty(),
        "unexpected errors: {:?}",
        summary.diagnostics
    );
    assert!(!summary.has_use_strict);
    assert_eq!(summary.directive_count, 0);
    assert_eq!(summary.body_len, 1);
}

#[test]
fn escaped_use_strict_is_not_the_directive() {
    // ECMA-262: a Use Strict Directive may not contain an EscapeSequence.
    let summary = parse_script("\"\\u0075se strict\";\nlet x = 1;\n");
    assert!(
        summary.diagnostics.is_empty(),
        "unexpected errors: {:?}",
        summary.diagnostics
    );
    assert_eq!(summary.directive_count, 1);
    assert!(!summary.has_use_strict);
}

#[test]
fn parenthesised_use_strict_is_not_the_directive() {
    // A parenthesised string is an expression statement, not a directive.
    let summary = parse_script("(\"use strict\");\nlet x = 1;\n");
    assert!(
        summary.diagnostics.is_empty(),
        "unexpected errors: {:?}",
        summary.diagnostics
    );
    assert_eq!(summary.directive_count, 0);
    assert_eq!(summary.body_len, 2);
    assert!(!summary.has_use_strict);
}

#[test]
fn script_goal_rejects_top_level_return() {
    let summary = parse_script("\"use strict\";\nreturn 1;\n");
    assert!(
        !summary.diagnostics.is_empty(),
        "top-level return must be diagnosed"
    );
}

#[test]
fn script_goal_rejects_module_syntax() {
    for source in [
        "\"use strict\";\nimport x from \"y\";\n",
        "\"use strict\";\nexport const x = 1;\n",
    ] {
        let summary = parse_script(source);
        assert!(
            !summary.diagnostics.is_empty(),
            "module syntax must be diagnosed: {source}"
        );
    }
}

#[test]
fn syntax_errors_are_diagnosed() {
    let summary = parse_script("\"use strict\";\nlet = ;\n");
    assert!(!summary.diagnostics.is_empty());
}
