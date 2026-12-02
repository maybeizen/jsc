//! Runtime: values, objects, strings, GC, promises, and jobs.
//!
//! Must not depend on the frontend or code generator (GOAL.md §5).
//!
//! Provides the startup ABI check and panic boundary for native callers.

pub mod console;
pub mod number;

pub use console::{njc_rt_console_log, write_console_log};
pub use number::{format_ecmascript_number, njc_rt_number_exp};

use std::any::Any;
use std::io::{Write, stderr};
use std::panic::{UnwindSafe, catch_unwind};

use njc_runtime_abi::{
    COMPLETION_FATAL_INTERNAL, COMPLETION_NORMAL, CompletionStatus, RUNTIME_ABI_VERSION,
};

/// Link-time marker for version 1 of the NativeJS runtime ABI.
// SAFETY: This project owns the versioned C ABI symbol and defines it once.
#[unsafe(no_mangle)]
pub static njc_rt_abi_v1: u8 = 0;

/// Checks the generated program's expected ABI version before execution.
///
/// Returns normal completion when versions match and fatal-internal
/// completion with a diagnostic otherwise.
// SAFETY: This project owns the C ABI symbol, and the signature is RuntimeInitFn.
#[unsafe(no_mangle)]
pub extern "C" fn njc_rt_init(expected_version: u32) -> CompletionStatus {
    catch_runtime_panic(|| {
        if expected_version == RUNTIME_ABI_VERSION {
            COMPLETION_NORMAL
        } else {
            let _ = writeln!(
                stderr().lock(),
                "NativeJS runtime ABI mismatch: program expects {expected_version}, runtime provides {RUNTIME_ABI_VERSION}"
            );
            COMPLETION_FATAL_INTERNAL
        }
    })
}

/// Calls an ABI entry point body and converts an unwinding panic to status 3.
///
/// When status 3 is returned, generated code must propagate it directly to
/// process exit without resuming JavaScript or accessing runtime state.
/// Abort-mode panics and other process aborts cannot be caught here.
pub fn catch_runtime_panic(
    body: impl FnOnce() -> CompletionStatus + UnwindSafe,
) -> CompletionStatus {
    catch_unwind(body).unwrap_or_else(report_runtime_panic)
}

fn report_runtime_panic(payload: Box<dyn Any + Send>) -> CompletionStatus {
    // A panic payload's destructor may panic. Leave it for process exit.
    std::mem::forget(payload);
    let _ = stderr()
        .lock()
        .write_all(b"NativeJS runtime panic: fatal internal error\n");
    COMPLETION_FATAL_INTERNAL
}

#[cfg(test)]
#[path = "../tests/unit/boundary.rs"]
mod tests;
