use njc_diagnostics::{
    CODE_STRICT_EARLY_ERROR, CODE_STRICT_POLICY, DiagnosticCategory, SourceFile, SourceId, Span,
};
use oxc_allocator::Allocator;

use crate::parser::parse_script;

use super::{
    has_legacy_octal_or_non_octal_string_escape, is_legacy_octal_or_non_octal_number,
    validate_strict_script,
};

fn check_strict(src: &str) -> Vec<njc_diagnostics::Diagnostic> {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(SourceId::new(0), "test.js", src);
    let program = parse_script(&allocator, &source).expect("must parse under script goal");
    validate_strict_script(&source, &program)
}

#[test]
fn missing_use_strict_directive_policy_cases() {
    let empty = check_strict("");
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].code, CODE_STRICT_POLICY);
    assert_eq!(empty[0].category, DiagnosticCategory::StrictPolicy);
    assert_eq!(empty[0].primary_span, Some(Span::empty(0)));
    assert!(empty[0].help.is_some());

    let comment_only = check_strict("// just a comment\n");
    assert_eq!(comment_only.len(), 1);
    assert_eq!(comment_only[0].code, CODE_STRICT_POLICY);
    assert_eq!(comment_only[0].primary_span, Some(Span::empty(0)));

    for sloppy in [
        "1 + 2;",
        "\"\\u0075se strict\"; 1;",
        "(\"use strict\"); 1;",
        "1; \"use strict\";",
        "function f() { \"use strict\"; }",
    ] {
        let diags = check_strict(sloppy);
        assert_eq!(diags.len(), 1, "expected strict policy error for: {sloppy}");
        assert_eq!(diags[0].code, CODE_STRICT_POLICY);
        assert!(diags[0].primary_span.is_some());
    }
}

#[test]
fn valid_directive_prologue_variations() {
    for valid in [
        "\"use strict\";",
        "'use strict';",
        "// leading\n\"use strict\";",
        "\"other\"; \"use strict\";",
        "\"use strict\"\n1 + 2",
    ] {
        let diags = check_strict(valid);
        assert!(
            diags.is_empty(),
            "expected no errors for {valid}: {diags:?}"
        );
    }
}

#[test]
fn strict_early_errors_with_delete_numbers_and_strings() {
    for bad in [
        "\"use strict\"; with ({}) { 1; }",
        "\"use strict\"; delete x;",
        "\"use strict\"; delete (x);",
        "\"use strict\"; 010;",
        "\"use strict\"; 00;",
        "\"use strict\"; 08;",
        "\"use strict\"; 09;",
        "\"use strict\"; \"\\01\";",
        "\"use strict\"; \"\\1\";",
        "\"use strict\"; \"\\8\";",
        "\"use strict\"; \"\\9\";",
        "\"use strict\"; \"\\01\"; 1;",
        "\"use strict\"; function f() { \"use strict\"; \"\\8\"; }",
        "\"use strict\"; () => { \"\\8\"; };",
    ] {
        let diags = check_strict(bad);
        assert!(!diags.is_empty(), "expected strict early error for: {bad}");
        assert!(
            diags.iter().all(|d| d.code == CODE_STRICT_EARLY_ERROR),
            "unexpected code for {bad}: {diags:?}"
        );
    }

    // Valid forms that must NOT trigger early errors:
    for ok in [
        "\"use strict\"; delete obj.x;",
        "\"use strict\"; 0; 0o10; 0x10; 0b10; 0.5; 0e1;",
        "\"use strict\"; \"\\0\"; \"\\\\8\"; \"\\n\"; \"plain\";",
    ] {
        let diags = check_strict(ok);
        assert!(diags.is_empty(), "unexpected errors for {ok}: {diags:?}");
    }

    assert!(!is_legacy_octal_or_non_octal_number("0"));
    assert!(!is_legacy_octal_or_non_octal_number("10"));
    assert!(is_legacy_octal_or_non_octal_number("08"));
    assert!(!has_legacy_octal_or_non_octal_string_escape("\"\\0\""));
    assert!(has_legacy_octal_or_non_octal_string_escape("\"\\01\""));
}

#[test]
fn strict_early_errors_eval_arguments_and_reserved_words() {
    for bad in [
        // eval / arguments bindings
        "\"use strict\"; var eval = 1;",
        "\"use strict\"; var arguments = 1;",
        "\"use strict\"; function eval() {}",
        "\"use strict\"; class arguments {}",
        "\"use strict\"; try {} catch (eval) {}",
        "\"use strict\"; var [eval] = [1];",
        "\"use strict\"; var { a: arguments } = {};",
        "\"use strict\"; var [a = 1, ...eval] = [];",
        "\"use strict\"; var { ...arguments } = {};",
        // eval / arguments assignment & update targets
        "\"use strict\"; eval = 1;",
        "\"use strict\"; arguments++;",
        "\"use strict\"; [eval] = [1];",
        "\"use strict\"; [eval = 1] = [];",
        "\"use strict\"; [...arguments] = [];",
        "\"use strict\"; ({ eval } = {});",
        "\"use strict\"; ({ eval = 1 } = {});",
        "\"use strict\"; ({ a: arguments } = {});",
        "\"use strict\"; ({ [k]: eval = 1 } = {});",
        "\"use strict\"; ({ ...arguments } = {});",
        "\"use strict\"; for (eval in obj) {}",
        "\"use strict\"; for (arguments of arr) {}",
        // strict-mode reserved words as identifier references, bindings, assignments, labels
        "\"use strict\"; implements;",
        "\"use strict\"; interface;",
        "\"use strict\"; package;",
        "\"use strict\"; private;",
        "\"use strict\"; protected;",
        "\"use strict\"; public;",
        "\"use strict\"; static;",
        "\"use strict\"; yield;",
        "\"use strict\"; var let = 1;",
        "\"use strict\"; package = 1;",
        "\"use strict\"; yield: while (false) { break yield; continue yield; }",
    ] {
        let diags = check_strict(bad);
        assert!(!diags.is_empty(), "expected strict early error for: {bad}");
        assert!(
            diags.iter().all(|d| d.code == CODE_STRICT_EARLY_ERROR),
            "unexpected code for {bad}: {diags:?}"
        );
    }
}

#[test]
fn strict_early_errors_duplicate_formal_parameters() {
    for bad in [
        "\"use strict\"; function f(a, a) {}",
        "\"use strict\"; (a, a) => a;",
        "\"use strict\"; function g(a, [b, { [k]: c, d: a }], ...e) {}",
        "\"use strict\"; function h(a = 1, ...a) {}",
        "\"use strict\"; (a, { ...a }) => {};",
        "\"use strict\"; function j([a, ...b], [c = 1], b) {}",
    ] {
        let diags = check_strict(bad);
        assert!(
            !diags.is_empty(),
            "expected duplicate parameter error for: {bad}"
        );
        assert!(
            diags.iter().all(|d| d.code == CODE_STRICT_EARLY_ERROR),
            "unexpected code for {bad}: {diags:?}"
        );
    }
}

#[test]
fn strict_checker_walks_all_js_constructs_cleanly() {
    let valid_kitchen_sink = r#""use strict";
        ;
        debugger;
        true;
        null;
        this;
        { 1; }
        do { 1; } while (false);
        while (false) { continue; }
        lbl: for (var i = 0; i < 1; i++) { if (i) break lbl; else break; }
        if (true) { 1; }
        for (;;) { break; }
        for (x = 0; ; ) { break; }
        for (var k in obj) {}
        for (var v of arr) {}
        for (obj.a of arr) {}
        for (arr[0] in obj) {}
        switch (x) { case 1: 1; default: 2; }
        try { throw 1; } catch (e) { 1; } finally { 2; }
        try {} catch {}
        try {} finally {}
        function fn(a = 1, [b, ...c] = [], { d, [k]: e = 2, ...f } = {}) { return a; }
        function empty_ret() { return; }
        const arrow_expr = (x) => x + 1;
        const arrow_block = (x) => { return x; };
        async function afn(p) { await p; }
        function* gfn() { yield 1; yield; }
        class C extends Base {
            #priv;
            static { 1; }
            m() { return #priv in this ? this?.#priv : this.#priv || super.m(); }
            [k]() {}
            p = 1;
            [k2] = 2;
            p_empty;
            accessor acc = 3;
            accessor [k3];
            accessor acc_empty;
            get_priv() { this.#priv = 1; this.x = 2; this[0] = 3; this.#priv++; }
        }
        const C2 = class { m() {} };
        const arr_lit = [1, , ...xs];
        const obj_lit = { a: 1, [k]: 2, ...rest };
        const tpl = `a${1}b`;
        const tag = fn`a${1}b`;
        const cond = true ? 1 : 2;
        const logic = a && b;
        const bin = 1 + 2;
        const seq = (1, 2);
        const call = fn(1, ...xs);
        const new_e = new C(1, ...xs);
        const imp = import("x", { with: {} });
        const imp_simple = import("x");
        const chain = obj?.a?.[0]?.b?.(1, ...xs);
        const chain_stat = obj?.a;
        const chain_comp = obj?.[0];
        obj.static;
        (1 + 2);
        +1;
        x++;
        obj.a++;
        arr[0]++;
        (function f() {})();
    "#;
    let diags = check_strict(valid_kitchen_sink);
    assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");

    // Exercise TypeScript-only AST fallback arms so strict.rs has 100% branch/line coverage.
    let ts_alloc = Allocator::default();
    let ts_src = SourceFile::from_text(
        SourceId::new(1),
        "ts_fallback.ts",
        "\"use strict\"; class A { [k: string]: number; } obj?.x!; (x as number) = 1; (x as number)++;",
    );
    let ts_ret =
        oxc_parser::Parser::new(&ts_alloc, ts_src.text(), oxc_span::SourceType::ts()).parse();
    assert!(validate_strict_script(&ts_src, &ts_ret.program).is_empty());
}
