//! Verification-only C ABI entry points compiled into the integration object.

use njc_runtime::catch_runtime_panic;
use njc_runtime_abi::{COMPLETION_NORMAL, COMPLETION_THROW, CompletionStatus, JsValue};

// SAFETY: The integration module declares this symbol exactly once.
#[unsafe(no_mangle)]
pub extern "C" fn njc_probe_scalar(ctx: *const (), integer: u64, number: f64) -> u64 {
    integer ^ number.to_bits() ^ (ctx as usize as u64)
}

// SAFETY: The integration module declares this symbol exactly once.
#[unsafe(no_mangle)]
pub extern "C" fn njc_probe_pair(
    _ctx: *const (),
    left: JsValue,
    right: JsValue,
    select_right: u32,
) -> JsValue {
    if select_right == 0 { left } else { right }
}

// SAFETY: The integration module declares this symbol exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn njc_probe_status(
    _ctx: *const (),
    left: JsValue,
    right: JsValue,
    out: *mut JsValue,
    status: CompletionStatus,
) -> CompletionStatus {
    catch_runtime_panic(|| {
        let value = match status {
            COMPLETION_NORMAL => left,
            COMPLETION_THROW => right,
            _ => return status,
        };
        // SAFETY: The generated caller supplies a live, aligned JsValue slot.
        unsafe { out.write(value) };
        status
    })
}

// SAFETY: The integration module declares this symbol exactly once.
#[unsafe(no_mangle)]
pub extern "C" fn njc_probe_panic() -> CompletionStatus {
    catch_runtime_panic(|| panic!("verification-only runtime panic"))
}
