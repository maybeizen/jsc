//! Toolchain compatibility spike (GOAL.md §4, week 1): proves the pinned Oxc
//! release compiles with the pinned Rust toolchain and parses a strict-mode
//! script. This is not a frontend feature test.

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

#[test]
fn pinned_oxc_parses_a_strict_script() {
    let allocator = Allocator::default();
    let source = "\"use strict\";\nlet x = 1 + 2;\n";
    let ret = Parser::new(&allocator, source, SourceType::cjs()).parse();
    assert!(
        ret.diagnostics.is_empty(),
        "unexpected errors: {:?}",
        ret.diagnostics
    );
    assert_eq!(ret.program.body.len(), 1);
    assert_eq!(ret.program.directives.len(), 1);
}

#[test]
fn pinned_oxc_reports_syntax_errors() {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, "let = ;", SourceType::cjs()).parse();
    assert!(!ret.diagnostics.is_empty());
}
