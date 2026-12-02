//! Host `console.log` runtime entry point and formatting.

use std::io::{Write, stderr, stdout};

use njc_runtime_abi::{
    COMPLETION_FATAL_INTERNAL, COMPLETION_FATAL_UNSUPPORTED, COMPLETION_NORMAL, CompletionStatus,
    JsValue, TAG_NUMBER, TAG_UNDEFINED,
};

use crate::catch_runtime_panic;
use crate::number::format_ecmascript_number;

/// Formats `args` as a single `console.log` line and writes it to `writer`.
///
/// All arguments are formatted before any bytes are written so that an
/// unsupported value tag returns [`COMPLETION_FATAL_UNSUPPORTED`] without
/// producing partial output.
pub fn write_console_log<W: Write>(args: &[JsValue], writer: &mut W) -> CompletionStatus {
    write_console_log_dyn(args, writer)
}

fn write_console_log_dyn(args: &[JsValue], writer: &mut dyn Write) -> CompletionStatus {
    let mut line = String::new();
    for (index, value) in args.iter().enumerate() {
        if index > 0 {
            line.push(' ');
        }
        match value.tag {
            TAG_NUMBER => line.push_str(&format_ecmascript_number(f64::from_bits(value.payload))),
            TAG_UNDEFINED => line.push_str("undefined"),
            tag => {
                let _ = writeln!(
                    stderr().lock(),
                    "NativeJS runtime unsupported: console.log does not support value tag {tag}"
                );
                return COMPLETION_FATAL_UNSUPPORTED;
            }
        }
    }
    line.push('\n');

    match writer
        .write_all(line.as_bytes())
        .and_then(|()| writer.flush())
    {
        Ok(()) => COMPLETION_NORMAL,
        Err(err) => {
            let _ = writeln!(
                stderr().lock(),
                "NativeJS runtime internal error: failed to write console.log output: {err}"
            );
            COMPLETION_FATAL_INTERNAL
        }
    }
}

/// C ABI entry point for host `console.log`.
///
/// # Safety
///
/// When `count > 0`, `args` must be non-null, properly aligned for [`JsValue`],
/// and point to at least `count` initialized [`JsValue`] elements valid for
/// reads for the duration of this call. When `count == 0`, `args` is never
/// dereferenced and may be null.
// SAFETY: This project owns the C ABI symbol, and the signature is RuntimeConsoleLogFn.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn njc_rt_console_log(
    args: *const JsValue,
    count: usize,
) -> CompletionStatus {
    catch_runtime_panic(|| {
        if count == 0 {
            return write_console_log(&[], &mut stdout().lock());
        }
        if args.is_null() {
            let _ = writeln!(
                stderr().lock(),
                "NativeJS runtime internal error: console.log called with null args and count {count}"
            );
            return COMPLETION_FATAL_INTERNAL;
        }
        // SAFETY: `count > 0` and `args` is non-null; the caller guarantees
        // `args` is aligned and points to `count` initialized `JsValue` items
        // valid for reads during this call.
        let slice = unsafe { std::slice::from_raw_parts(args, count) };
        write_console_log(slice, &mut stdout().lock())
    })
}

#[cfg(test)]
#[path = "../tests/unit/console.rs"]
mod tests;
