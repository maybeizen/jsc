//! Integration acceptance tests for the NativeJS production frontend.

use std::thread;

use njc_diagnostics::{
    CODE_STRICT_EARLY_ERROR, CODE_STRICT_POLICY, CODE_SYNTAX_ERROR, CODE_UNSUPPORTED_SYNTAX,
    DiagnosticCategory, SourceFile, SourceId,
};
use njc_frontend::{SyntaxCategory, classify_diagnostics, parse_and_validate};
use oxc_allocator::Allocator;

fn run_frontend(src: &str) -> Result<(), (SyntaxCategory, Vec<njc_diagnostics::Diagnostic>)> {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(SourceId::new(0), "acceptance.js", src);
    match parse_and_validate(&allocator, &source) {
        Ok(_) => Ok(()),
        Err(diags) => {
            let category = classify_diagnostics(&diags);
            Err((category, diags))
        }
    }
}

#[test]
fn accepts_week2_target_and_supported_subset() {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(
        SourceId::new(1),
        "hello.js",
        "\"use strict\"; console.log(20 + 22);",
    );
    let parsed = parse_and_validate(&allocator, &source).expect("Week 2 target must succeed");
    assert_eq!(parsed.source_id(), SourceId::new(1));
    assert_eq!(parsed.program().body.len(), 1);
    assert!(parsed.program().has_use_strict_directive());

    for valid in [
        "\"use strict\"; 1 + 2 - 3 * 4 / 5 % 6 ** 2;",
        "\"use strict\"; ((20 + 22));",
        "\"use strict\"; console[idx](1, 2, 3);",
        "\"use strict\"; 0o10 + 0x10 + 0b10;",
        "'use strict'; console.log(1);",
        "/* leading */ \"use strict\"; console.log(1);",
        "\"other\"; \"use strict\"; console.log(1);",
        "\"use strict\"\nconsole.log(1);",
        "\"use strict\"; /* café ☕ */ α + β;",
    ] {
        assert!(
            run_frontend(valid).is_ok(),
            "expected valid Week 2 script: {valid}"
        );
    }
}

#[test]
fn rejects_directive_prologue_violations_as_strict_policy() {
    for sloppy in [
        "",
        "   // comment only\n",
        "console.log(1);",
        "\"\\u0075se strict\"; console.log(1);",
        "(\"use strict\"); console.log(1);",
        "1; \"use strict\";",
        "function f() { \"use strict\"; }",
    ] {
        let (cat, diags) = run_frontend(sloppy).expect_err("must reject sloppy script");
        assert_eq!(cat, SyntaxCategory::StrictPolicyViolation, "src: {sloppy}");
        assert_eq!(diags[0].code, CODE_STRICT_POLICY);
        assert_eq!(diags[0].category, DiagnosticCategory::StrictPolicy);
        assert!(diags[0].help.is_some());
    }
}

#[test]
fn rejects_strict_mode_early_errors_as_syntax_or_early_error() {
    for early in [
        "\"use strict\"; with ({}) { 1; }",
        "\"use strict\"; 010;",
        "\"use strict\"; 08;",
        "\"use strict\"; \"\\01\";",
        "\"use strict\"; \"\\8\";",
        "\"use strict\"; delete x;",
        "\"use strict\"; eval = 1;",
        "\"use strict\"; var arguments = 1;",
        "\"use strict\"; implements;",
        "\"use strict\"; function f(a, a) {}",
        "\"use strict\"; (a, a) => a;",
    ] {
        let (cat, diags) = run_frontend(early).expect_err("must reject strict early error");
        assert_eq!(cat, SyntaxCategory::SyntaxOrEarlyError, "src: {early}");
        assert_eq!(diags[0].code, CODE_STRICT_EARLY_ERROR);
        assert_eq!(diags[0].category, DiagnosticCategory::SyntaxError);
    }
}

#[test]
fn rejects_valid_unsupported_syntax_as_unsupported_subset_never_syntax_error() {
    for unsupported in [
        "\"use strict\"; let x = 1;",
        "\"use strict\"; function f() {}",
        "\"use strict\"; if (1) { 2; }",
        "\"use strict\"; while (false) {}",
        "\"use strict\"; for (;;) { break; }",
        "\"use strict\"; console.log(\"str\");",
        "\"use strict\"; true;",
        "\"use strict\"; null;",
        "\"use strict\"; [1, 2];",
        "\"use strict\"; ({ a: 1 });",
        "\"use strict\"; -1;",
        "\"use strict\"; x++;",
        "\"use strict\"; x = 1;",
        "\"use strict\"; 1 && 2;",
        "\"use strict\"; obj?.prop;",
        "\"use strict\"; obj?.[0];",
        "\"use strict\"; fn?.();",
        "\"use strict\"; fn(...args);",
        // Unreachable code must still be validated.
        "\"use strict\"; if (false) { let x = 1; }",
    ] {
        let (cat, diags) = run_frontend(unsupported).expect_err("must reject unsupported syntax");
        assert_eq!(
            cat,
            SyntaxCategory::UnsupportedSubset,
            "src: {unsupported}, diags: {diags:?}"
        );
        assert_eq!(diags[0].code, CODE_UNSUPPORTED_SYNTAX);
        assert_eq!(diags[0].category, DiagnosticCategory::UnsupportedSyntax);
    }
}

#[test]
fn rejects_syntax_module_ts_jsx_and_top_level_script_violations() {
    for invalid in [
        "\"use strict\"; let = ;",
        "\"use strict\"; import x from \"y\";",
        "\"use strict\"; export const x = 1;",
        "\"use strict\"; const x: number = 1;",
        "\"use strict\"; <div />;",
        "\"use strict\"; return 1;",
        "\"use strict\"; new.target;",
        "\"use strict\"; import.meta;",
        "\"use strict\"; 1 + ; 2 + ;",
    ] {
        let (cat, diags) = run_frontend(invalid).expect_err("must reject invalid syntax");
        assert_eq!(cat, SyntaxCategory::SyntaxOrEarlyError, "src: {invalid}");
        assert_eq!(diags[0].code, CODE_SYNTAX_ERROR);
        assert_eq!(diags[0].category, DiagnosticCategory::SyntaxError);
    }
}

#[test]
fn supports_repeated_and_concurrent_parsing() {
    let mut allocator = Allocator::default();
    for i in 0..10 {
        let src = format!("\"use strict\"; console.log({i} + 22);");
        let source = SourceFile::from_text(SourceId::new(i), "repeat.js", src);
        {
            let parsed = parse_and_validate(&allocator, &source).expect("repeated parse succeeds");
            assert_eq!(parsed.program().body.len(), 1);
        }
        allocator.reset();
    }

    let handles: Vec<_> = (0..4)
        .map(|idx| {
            thread::spawn(move || {
                let alloc = Allocator::default();
                let source = SourceFile::from_text(
                    SourceId::new(idx),
                    "thread.js",
                    "\"use strict\"; console.log(20 + 22);",
                );
                let parsed =
                    parse_and_validate(&alloc, &source).expect("concurrent parse succeeds");
                assert_eq!(parsed.source_id(), SourceId::new(idx));
            })
        })
        .collect();

    for handle in handles {
        handle.join().expect("worker thread must succeed");
    }
}
