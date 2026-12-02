use njc_diagnostics::{CODE_UNSUPPORTED_SYNTAX, DiagnosticCategory, SourceFile, SourceId};
use oxc_allocator::Allocator;

use crate::parser::parse_script;

use super::validate_week2_subset;

fn check_subset(src: &str) -> Vec<njc_diagnostics::Diagnostic> {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(SourceId::new(0), "subset.js", src);
    let program = parse_script(&allocator, &source).expect("must parse");
    validate_week2_subset(&source, &program)
}

#[test]
fn accepts_week2_supported_nodes_and_operators() {
    for ok in [
        "\"use strict\"; console.log(20 + 22);",
        "\"use strict\"; (1 + 2 - 3 * 4 / 5 % 6 ** 2);",
        "\"use strict\"; obj[0](a, b);",
        "\"use strict\"; console;",
    ] {
        let diags = check_subset(ok);
        assert!(diags.is_empty(), "unexpected errors for {ok}: {diags:?}");
    }
}

#[test]
fn rejects_unsupported_statements_expressions_operators_optional_and_spread() {
    for bad in [
        "\"use strict\"; let x = 1;",
        "\"use strict\"; if (1) { 2; }",
        "\"use strict\"; console.log(\"hello\");",
        "\"use strict\"; 1 && 2;",
        "\"use strict\"; 1 == 2;",
        "\"use strict\"; obj?.log;",
        "\"use strict\"; obj?.[0];",
        "\"use strict\"; fn?.(1);",
        "\"use strict\"; fn(...args);",
    ] {
        let diags = check_subset(bad);
        assert!(!diags.is_empty(), "expected unsupported error for: {bad}");
        assert!(
            diags.iter().all(|d| {
                d.code == CODE_UNSUPPORTED_SYNTAX
                    && d.category == DiagnosticCategory::UnsupportedSyntax
                    && d.primary_span.is_some()
            }),
            "unexpected diagnostic for {bad}: {diags:?}"
        );
    }
}
