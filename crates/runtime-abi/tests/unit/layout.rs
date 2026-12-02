use std::mem::{align_of, offset_of, size_of};

use super::*;

#[test]
fn layout_and_zero_value_match_the_abi() {
    assert_eq!(size_of::<JsValue>(), 16);
    assert_eq!(align_of::<JsValue>(), 8);
    assert_eq!(offset_of!(JsValue, tag), 0);
    assert_eq!(offset_of!(JsValue, payload), 8);
    // SAFETY: JsValue contains only two u64 fields, which permit all-zero bits.
    let zeroed = unsafe { std::mem::zeroed::<JsValue>() };
    assert_eq!(zeroed, JsValue::UNDEFINED);
    assert_eq!(zeroed.tag, TAG_UNDEFINED);
}

#[test]
fn abi_names_tags_and_status_codes_match_the_contract() {
    assert_eq!(RUNTIME_ABI_VERSION, 1);
    assert_eq!(
        RUNTIME_ABI_MARKER_SYMBOL,
        format!("njc_rt_abi_v{RUNTIME_ABI_VERSION}")
    );
    assert_eq!(RUNTIME_INIT_SYMBOL, "njc_rt_init");
    assert_eq!(RUNTIME_CONSOLE_LOG_SYMBOL, "njc_rt_console_log");
    assert_eq!(RUNTIME_NUMBER_EXP_SYMBOL, "njc_rt_number_exp");
    assert_eq!(
        [
            TAG_UNDEFINED,
            TAG_NULL,
            TAG_BOOLEAN,
            TAG_NUMBER,
            TAG_HEAP_OBJECT,
            TAG_EMPTY,
        ],
        [0, 1, 2, 3, 4, 5]
    );
    assert_eq!(
        [
            COMPLETION_NORMAL,
            COMPLETION_THROW,
            COMPLETION_FATAL_UNSUPPORTED,
            COMPLETION_FATAL_INTERNAL,
        ],
        [0, 1, 2, 3]
    );
}

#[test]
fn number_values_preserve_all_payload_bits() {
    for bits in [
        42.0_f64.to_bits(),
        0.0_f64.to_bits(),
        (-0.0_f64).to_bits(),
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
        1,                     // Smallest positive subnormal.
        0x7ff8_0000_0000_1234, // Quiet NaN with a payload.
        0xfff0_0000_0000_4321, // Negative signaling NaN with a payload.
    ] {
        let value = JsValue::from_number(f64::from_bits(bits));
        assert_eq!(value.tag, TAG_NUMBER);
        assert_eq!(value.payload, bits);
        assert_eq!(value.as_number().map(f64::to_bits), Some(bits));
    }

    assert_eq!(JsValue::UNDEFINED.as_number(), None);
    assert_ne!(JsValue::from_number(0.0), JsValue::from_number(-0.0));
}
