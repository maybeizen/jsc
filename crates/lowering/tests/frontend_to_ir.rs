//! End-to-end frontend-to-IR integration tests.

use njc_diagnostics::{CODE_UNSUPPORTED_SYNTAX, SourceFile, SourceId};
use njc_frontend::parse_and_validate;
use njc_ir::{format_program, verify_program};
use njc_lowering::lower_program;
use njc_semantics::analyze;
use oxc_allocator::Allocator;

fn compile_to_ir_text(src: &str) -> String {
    let allocator = Allocator::default();
    let source = SourceFile::from_text(SourceId::new(0), "test.js", src);
    let parsed = parse_and_validate(&allocator, &source).expect("frontend should succeed");
    let semantic = analyze(&parsed).expect("semantics should succeed");
    let ir = lower_program(&semantic).expect("lowering should succeed");
    verify_program(&ir).expect("IR should verify");
    format_program(&ir)
}

#[test]
fn end_to_end_console_log_addition() {
    let src = "\"use strict\";\nconsole.log(20 + 22);\n";
    let formatted = compile_to_ir_text(src);

    let expected = "\
source #0
fn @main() {
bb0:
  %0: number = const.f64 20 @26..28
  %1: number = const.f64 22 @31..33
  %2: number = add.f64 %0, %1 @26..33
  host console.log(%2) @14..34
  ret
}";
    assert_eq!(formatted, expected);
}

#[test]
fn end_to_end_nested_arithmetic_preserves_order_and_operators() {
    let src = "\"use strict\";\nconsole.log((1 + 2) * (3 - 4) / 5 % 2 ** 3);\n";
    let formatted = compile_to_ir_text(src);

    assert!(formatted.contains("add.f64 %0, %1"));
    assert!(formatted.contains("sub.f64 %3, %4"));
    assert!(formatted.contains("mul.f64 %2, %5"));
    assert!(formatted.contains("div.f64 %6, %7"));
    assert!(formatted.contains("exp.f64 %9, %10"));
    assert!(formatted.contains("rem.f64 %8, %11"));
    assert!(formatted.contains("host console.log(%12)"));
}

#[test]
fn end_to_end_special_ieee754_expressions() {
    let src = "\
\"use strict\";
console.log((0 - 1) * 0);
console.log(1 / 0);
console.log(0 / 0);
console.log(1 ** (1 / 0));
";
    let formatted = compile_to_ir_text(src);

    assert!(formatted.contains("sub.f64"));
    assert!(formatted.contains("mul.f64"));
    assert!(formatted.contains("div.f64"));
    assert!(formatted.contains("exp.f64"));
}

#[test]
fn end_to_end_deterministic_repeated_translation() {
    let src = "\"use strict\";\nconsole.log(20 + 22);\n";

    let run = || {
        let allocator = Allocator::default();
        let source = SourceFile::from_text(SourceId::new(3), "det.js", src);
        let parsed = parse_and_validate(&allocator, &source).expect("frontend should succeed");
        let semantic = analyze(&parsed).expect("semantics should succeed");
        let ir = lower_program(&semantic).expect("lowering should succeed");
        verify_program(&ir).expect("IR should verify");
        let text = format_program(&ir);
        (ir, text)
    };

    let (ir1, text1) = run();
    let (ir2, text2) = run();
    assert_eq!(ir1, ir2);
    assert_eq!(text1, text2);
}

#[test]
fn unsupported_constructs_rejected_before_lowering() {
    let cases = [
        "foo;",
        "console.warn(1);",
        "console.log(1) + 2;",
        "let x = 1;",
    ];

    for snippet in cases {
        let src = format!("\"use strict\";\n{snippet}\n");
        let allocator = Allocator::default();
        let source = SourceFile::from_text(SourceId::new(0), "bad.js", &src);

        match parse_and_validate(&allocator, &source) {
            Err(diags) => {
                assert!(
                    diags.iter().any(|d| d.code == CODE_UNSUPPORTED_SYNTAX),
                    "expected NJC-0300 from frontend for `{snippet}`, got {diags:?}"
                );
            }
            Ok(parsed) => {
                let diags = analyze(&parsed)
                    .expect_err(&format!("expected semantic rejection for `{snippet}`"));
                assert!(
                    diags.iter().any(|d| d.code == CODE_UNSUPPORTED_SYNTAX),
                    "expected NJC-0300 from semantics for `{snippet}`, got {diags:?}"
                );
            }
        }
    }
}
