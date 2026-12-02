use njc_runtime_abi::RuntimeNumberExpFn;

use super::*;

#[test]
fn formats_ecmascript_number_edge_cases() {
    let custom_quiet_nan = f64::from_bits(0x7ff8_0000_0000_0042);
    let negative_quiet_nan = f64::from_bits(0xfff8_0000_0000_0042);

    let cases: &[(f64, &str)] = &[
        (0.0, "0"),
        (-0.0, "0"),
        (f64::NAN, "NaN"),
        (custom_quiet_nan, "NaN"),
        (negative_quiet_nan, "NaN"),
        (f64::INFINITY, "Infinity"),
        (f64::NEG_INFINITY, "-Infinity"),
        (-1.0, "-1"),
        (42.0, "42"),
        (1e20, "100000000000000000000"),
        (1e21, "1e+21"),
        (-1e21, "-1e+21"),
        (1.23e21, "1.23e+21"),
        (1.5, "1.5"),
        (0.1, "0.1"),
        (0.1 + 0.2, "0.30000000000000004"),
        (1e-6, "0.000001"),
        (-1e-6, "-0.000001"),
        (1e-7, "1e-7"),
        (1.23e-7, "1.23e-7"),
        (f64::from_bits(1), "5e-324"),
        (f64::MAX, "1.7976931348623157e+308"),
    ];

    for &(input, expected) in cases {
        assert_eq!(
            format_ecmascript_number(input),
            expected,
            "input bits: {:#018x}",
            input.to_bits()
        );
    }
}

#[test]
fn exponentiates_ecmascript_number_edge_cases() {
    let exp_fn: RuntimeNumberExpFn = njc_rt_number_exp;

    assert_eq!(exp_fn(f64::NAN, 0.0), 1.0);
    assert_eq!(exp_fn(f64::NAN, -0.0), 1.0);
    assert!(exp_fn(1.0, f64::NAN).is_nan());
    assert!(exp_fn(f64::NAN, 1.0).is_nan());
    assert!(exp_fn(1.0, f64::INFINITY).is_nan());
    assert!(exp_fn(1.0, f64::NEG_INFINITY).is_nan());
    assert!(exp_fn(-1.0, f64::INFINITY).is_nan());
    assert!(exp_fn(-1.0, f64::NEG_INFINITY).is_nan());

    assert_eq!(exp_fn(1.0, 2.0), 1.0);
    assert_eq!(exp_fn(2.0, f64::INFINITY), f64::INFINITY);
    assert_eq!(exp_fn(-0.0, 3.0).to_bits(), (-0.0_f64).to_bits());
    assert_eq!(exp_fn(-0.0, 2.0).to_bits(), 0.0_f64.to_bits());
    assert_eq!(exp_fn(-0.0, -3.0), f64::NEG_INFINITY);
    assert_eq!(exp_fn(-0.0, -2.0), f64::INFINITY);
    assert!(exp_fn(-2.0, 0.5).is_nan());
    assert_eq!(exp_fn(2.0, 10.0), 1024.0);
}
