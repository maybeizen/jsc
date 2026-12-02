//! Shared runtime ABI: layouts, signatures, and ABI version.
//!
//! The single authoritative source for the generated-code/runtime boundary (GOAL.md §5, §8.1).
//!
//! The layouts and status codes follow ADRs 0004 and 0005.

/// Version expected by callers of the NativeJS runtime ABI.
pub const RUNTIME_ABI_VERSION: u32 = 1;

/// Link-time symbol required from archives implementing this ABI version.
pub const RUNTIME_ABI_MARKER_SYMBOL: &str = "njc_rt_abi_v1";

/// C ABI symbol for the startup version check.
pub const RUNTIME_INIT_SYMBOL: &str = "njc_rt_init";

/// C ABI symbol for host `console.log` output.
pub const RUNTIME_CONSOLE_LOG_SYMBOL: &str = "njc_rt_console_log";

/// C ABI symbol for spec-compliant ECMAScript `Number::exponentiate` (`**`).
pub const RUNTIME_NUMBER_EXP_SYMBOL: &str = "njc_rt_number_exp";

/// Signature of the startup version check, which does not use runtime state.
pub type RuntimeInitFn = extern "C" fn(u32) -> CompletionStatus;

/// Signature of host `console.log` taking a pointer to `count` tagged values.
pub type RuntimeConsoleLogFn = unsafe extern "C" fn(*const JsValue, usize) -> CompletionStatus;

/// Signature of pure, non-panicking ECMAScript `Number::exponentiate`.
pub type RuntimeNumberExpFn = extern "C" fn(f64, f64) -> f64;

/// Scalar result status returned across the generated-code boundary.
pub type CompletionStatus = u32;

/// Normal completion.
pub const COMPLETION_NORMAL: CompletionStatus = 0;
/// Thrown JavaScript value.
pub const COMPLETION_THROW: CompletionStatus = 1;
/// Fatal unsupported behavior that bypasses JavaScript handlers.
pub const COMPLETION_FATAL_UNSUPPORTED: CompletionStatus = 2;
/// Fatal internal failure that bypasses JavaScript handlers and runtime cleanup.
pub const COMPLETION_FATAL_INTERNAL: CompletionStatus = 3;

/// Undefined value with a zero payload.
pub const TAG_UNDEFINED: u64 = 0;
/// Null value with a zero payload.
pub const TAG_NULL: u64 = 1;
/// Boolean value with payload zero (false) or one (true).
pub const TAG_BOOLEAN: u64 = 2;
/// Number with the raw IEEE-754 binary64 bits as its payload.
pub const TAG_NUMBER: u64 = 3;
/// Heap object with a non-null, 8-byte-aligned pointer as its payload.
pub const TAG_HEAP_OBJECT: u64 = 4;
/// Internal sentinel for an uninitialized binding or array hole, with a zero payload.
pub const TAG_EMPTY: u64 = 5;

/// A tagged JavaScript value in the generated-code ABI.
///
/// On Linux x86-64, the structure is 16 bytes with 8-byte alignment.
/// Rust equality compares both fields bit for bit; JavaScript equality needs
/// its own semantic operation.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct JsValue {
    /// Discriminant selecting how to interpret the payload.
    pub tag: u64,
    /// Value bits encoded according to the tag.
    pub payload: u64,
}

impl JsValue {
    /// The undefined value, equivalent to zero-initialized ABI storage.
    pub const UNDEFINED: Self = Self {
        tag: TAG_UNDEFINED,
        payload: 0,
    };

    /// Stores a number without changing any bits, including NaN payloads.
    pub const fn from_number(value: f64) -> Self {
        Self {
            tag: TAG_NUMBER,
            payload: value.to_bits(),
        }
    }

    /// Reads a number's exact bits as a binary64 value, without coercion.
    pub const fn as_number(self) -> Option<f64> {
        if self.tag == TAG_NUMBER {
            Some(f64::from_bits(self.payload))
        } else {
            None
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/layout.rs"]
mod tests;
