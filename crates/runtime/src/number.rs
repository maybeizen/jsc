//! ECMAScript `Number` runtime operations (ECMA-262 §6.1.6.1).

/// Formats an IEEE-754 binary64 value according to ECMA-262 §6.1.6.1.20
/// (`Number::toString(value, 10)`).
pub fn format_ecmascript_number(value: f64) -> String {
    if value.is_nan() {
        return String::from("NaN");
    }
    if value == 0.0 {
        return String::from("0");
    }
    if value < 0.0 {
        return format!("-{}", format_ecmascript_number(-value));
    }
    if value.is_infinite() {
        return String::from("Infinity");
    }

    let scientific = format!("{value:e}");
    let (mantissa, exp_str) = scientific
        .split_once('e')
        .expect("Rust exponential formatting always contains 'e'");
    let exp: i32 = exp_str
        .parse()
        .expect("Rust exponential formatting always produces a valid i32 exponent");

    let digits = mantissa.replace('.', "");
    let k = digits.len() as i32;
    let n = exp + 1;

    if k <= n && n <= 21 {
        let zeros = "0".repeat((n - k) as usize);
        format!("{digits}{zeros}")
    } else if 0 < n && n <= 21 {
        let split = n as usize;
        format!("{}.{}", &digits[..split], &digits[split..])
    } else if -6 < n && n <= 0 {
        let zeros = "0".repeat((-n) as usize);
        format!("0.{zeros}{digits}")
    } else if exp > 0 {
        format!("{mantissa}e+{exp}")
    } else {
        scientific
    }
}

/// Computes ECMAScript `Number::exponentiate(base, exp)` (`**`) per
/// ECMA-262 §6.1.6.1.3.
///
/// Pure and non-panicking; returns directly in `xmm0` on Linux x86-64.
// SAFETY: This project owns the C ABI symbol, and the signature is RuntimeNumberExpFn.
#[unsafe(no_mangle)]
pub extern "C" fn njc_rt_number_exp(base: f64, exp: f64) -> f64 {
    if exp == 0.0 {
        return 1.0;
    }
    if base.is_nan() || exp.is_nan() {
        return f64::NAN;
    }
    if base.abs() == 1.0 && exp.is_infinite() {
        return f64::NAN;
    }
    base.powf(exp)
}

#[cfg(test)]
#[path = "../tests/unit/number.rs"]
mod tests;
