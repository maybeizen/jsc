//! Differential parse-only verification comparing `njc-frontend` against the
//! pinned Node.js (`v26.13.1`) `node:vm` `Script` oracle.
//!
//! Node.js is invoked strictly as a parse-only oracle via `new vm.Script(src)`
//! so ECMAScript `Script`-goal syntax and strict-mode early errors are checked
//! without executing any JavaScript.

use std::process::Command;

use njc_diagnostics::{DiagnosticCategory, SourceFile, SourceId};
use njc_frontend::{SyntaxCategory, classify_diagnostics, parse_and_validate};
use oxc_allocator::Allocator;

/// Expected Node.js version pinned in the repository `.nvmrc`.
const EXPECTED_NODE_VERSION: &str = include_str!("../../../.nvmrc");

/// Parse-only `node:vm` wrapper executed via `node -e <wrapper> -- <source>`.
///
/// Constructs `new vm.Script(source)` in `Script` mode without executing it.
/// Exits 0 if ECMAScript parsing and early-error checks succeed, or non-zero
/// with `SyntaxError` on stderr if parsing fails.
const VM_PARSE_ONLY_WRAPPER: &str = "\
const vm = require('node:vm');\
const source = process.argv[1];\
new vm.Script(source, { filename: '<differential-oracle>' });";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeParseOutcome {
    Accepted,
    SyntaxError,
}

fn verify_pinned_node_version() {
    let output = Command::new("node")
        .arg("--version")
        .output()
        .expect("failed to invoke `node --version`; Node.js v26.13.1 is required on PATH");
    assert!(
        output.status.success(),
        "`node --version` failed with status {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let actual = String::from_utf8_lossy(&output.stdout);
    let expected = EXPECTED_NODE_VERSION.trim();
    assert_eq!(
        actual.trim(),
        expected,
        "Node.js oracle version mismatch: expected {expected} from .nvmrc, got {}",
        actual.trim()
    );
}

fn node_vm_script_parse(source: &str) -> NodeParseOutcome {
    let output = Command::new("node")
        .env("NO_COLOR", "1")
        .args(["-e", VM_PARSE_ONLY_WRAPPER, "--", source])
        .output()
        .expect("failed to invoke `node` oracle");

    if output.status.success() {
        return NodeParseOutcome::Accepted;
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("SyntaxError"),
        "expected Node `vm.Script` failure to be a SyntaxError, got stderr:\n{stderr}"
    );
    NodeParseOutcome::SyntaxError
}

fn frontend_classify(
    source: &str,
) -> Result<(), (SyntaxCategory, Vec<njc_diagnostics::Diagnostic>)> {
    let allocator = Allocator::default();
    let file = SourceFile::from_text(SourceId::new(0), "differential.js", source);
    match parse_and_validate(&allocator, &file) {
        Ok(_) => Ok(()),
        Err(diags) => {
            let category = classify_diagnostics(&diags);
            Err((category, diags))
        }
    }
}

#[test]
fn node_oracle_matches_pinned_nvmrc_version() {
    verify_pinned_node_version();
}

#[test]
fn both_accept_valid_week2_strict_scripts() {
    verify_pinned_node_version();

    let cases = [
        "\"use strict\";\nconsole.log(20 + 22);\n",
        "\"use strict\";\n(1 + 2) * 3 - 4 / 2 % 2 ** 3;\n",
        "/* comment */ 'use strict';\nfoo.bar(0x10, 0b10, 0o10);\n",
    ];

    for src in cases {
        assert_eq!(
            node_vm_script_parse(src),
            NodeParseOutcome::Accepted,
            "Node vm.Script should accept valid script:\n{src}"
        );
        assert!(
            frontend_classify(src).is_ok(),
            "njc-frontend should accept valid Week 2 script:\n{src}"
        );
    }
}

#[test]
fn both_reject_syntax_and_strict_early_errors() {
    verify_pinned_node_version();

    let cases = [
        "\"use strict\";\nwith ({}) {}\n",
        "\"use strict\";\n010;\n",
        "\"use strict\";\n08;\n",
        "\"use strict\";\n\"\\01\";\n",
        "\"use strict\";\n\"\\8\";\n",
        "\"use strict\";\ndelete x;\n",
        "\"use strict\";\neval = 1;\n",
        "\"use strict\";\nlet = 1;\n",
        "\"use strict\";\nfunction f(a, a) {}\n",
        "\"use strict\";\nreturn 1;\n",
        "\"use strict\";\nimport x from \"y\";\n",
        "\"use strict\";\nlet = ;\n",
    ];

    for src in cases {
        assert_eq!(
            node_vm_script_parse(src),
            NodeParseOutcome::SyntaxError,
            "Node vm.Script should reject with SyntaxError:\n{src}"
        );
        let (category, diags) = frontend_classify(src).expect_err(&format!(
            "njc-frontend should reject syntax/early error:\n{src}"
        ));
        assert_eq!(
            category,
            SyntaxCategory::SyntaxOrEarlyError,
            "expected SyntaxOrEarlyError for:\n{src}"
        );
        assert!(
            diags
                .iter()
                .any(|d| d.category == DiagnosticCategory::SyntaxError),
            "expected DiagnosticCategory::SyntaxError for:\n{src}, got {diags:?}"
        );
    }
}

#[test]
fn node_accepts_while_frontend_distinguishes_policy_and_unsupported() {
    verify_pinned_node_version();

    let cases = [
        (
            "console.log(42);",
            DiagnosticCategory::StrictPolicy,
            SyntaxCategory::StrictPolicyViolation,
        ),
        (
            "",
            DiagnosticCategory::StrictPolicy,
            SyntaxCategory::StrictPolicyViolation,
        ),
        (
            "\"\\u0075se strict\"; console.log(1);",
            DiagnosticCategory::StrictPolicy,
            SyntaxCategory::StrictPolicyViolation,
        ),
        (
            "\"use strict\"; let x = 1 + 2;",
            DiagnosticCategory::UnsupportedSyntax,
            SyntaxCategory::UnsupportedSubset,
        ),
        (
            "\"use strict\"; if (1) { console.log(1); }",
            DiagnosticCategory::UnsupportedSyntax,
            SyntaxCategory::UnsupportedSubset,
        ),
        (
            "\"use strict\"; console.log(\"hi\");",
            DiagnosticCategory::UnsupportedSyntax,
            SyntaxCategory::UnsupportedSubset,
        ),
    ];

    for (src, expected_diag_cat, expected_syntax_cat) in cases {
        assert_eq!(
            node_vm_script_parse(src),
            NodeParseOutcome::Accepted,
            "Node vm.Script should accept valid ECMAScript:\n{src}"
        );
        let (category, diags) = frontend_classify(src).expect_err(&format!(
            "njc-frontend should reject non-Week-2/sloppy:\n{src}"
        ));
        assert_eq!(
            category, expected_syntax_cat,
            "unexpected SyntaxCategory for:\n{src}"
        );
        assert!(
            diags.iter().all(|d| d.category == expected_diag_cat),
            "expected all diagnostics to have category {expected_diag_cat:?} for:\n{src}, got {diags:?}"
        );
    }
}
