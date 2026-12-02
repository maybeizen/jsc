use std::io::{self, Write};
use std::ptr;

use njc_runtime_abi::{
    COMPLETION_FATAL_INTERNAL, COMPLETION_FATAL_UNSUPPORTED, COMPLETION_NORMAL, JsValue,
    RuntimeConsoleLogFn, TAG_BOOLEAN, TAG_EMPTY, TAG_HEAP_OBJECT, TAG_NULL,
};

use super::*;

struct FailingWriter {
    fail_on_write: bool,
    fail_on_flush: bool,
}

impl Write for FailingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.fail_on_write {
            Err(io::Error::other("simulated write failure"))
        } else {
            Ok(buf.len())
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.fail_on_flush {
            Err(io::Error::other("simulated flush failure"))
        } else {
            Ok(())
        }
    }
}

#[test]
fn writes_zero_one_and_multiple_console_log_arguments() {
    let mut out = Vec::new();
    assert_eq!(write_console_log(&[], &mut out), COMPLETION_NORMAL);
    assert_eq!(out, b"\n");

    out.clear();
    assert_eq!(
        write_console_log(&[JsValue::from_number(42.0)], &mut out),
        COMPLETION_NORMAL
    );
    assert_eq!(out, b"42\n");

    out.clear();
    let multi = [
        JsValue::from_number(42.0),
        JsValue::UNDEFINED,
        JsValue::from_number(-0.0),
        JsValue::from_number(f64::NAN),
        JsValue::from_number(f64::INFINITY),
        JsValue::from_number(f64::NEG_INFINITY),
    ];
    assert_eq!(write_console_log(&multi, &mut out), COMPLETION_NORMAL);
    assert_eq!(out, b"42 undefined 0 NaN Infinity -Infinity\n");
}

#[test]
fn rejects_unsupported_tags_without_writing_partial_output() {
    let unsupported_tags = [TAG_NULL, TAG_BOOLEAN, TAG_HEAP_OBJECT, TAG_EMPTY, 99];

    for tag in unsupported_tags {
        let mut out = Vec::new();
        let args = [
            JsValue::from_number(1.0),
            JsValue { tag, payload: 0 },
            JsValue::UNDEFINED,
        ];
        assert_eq!(
            write_console_log(&args, &mut out),
            COMPLETION_FATAL_UNSUPPORTED,
            "tag {tag} must be rejected"
        );
        assert!(
            out.is_empty(),
            "tag {tag} must not write any bytes before failing"
        );
    }
}

#[test]
fn returns_fatal_internal_on_writer_or_flush_error() {
    let args = [JsValue::from_number(7.0)];

    let mut fail_write = FailingWriter {
        fail_on_write: true,
        fail_on_flush: false,
    };
    assert_eq!(
        write_console_log(&args, &mut fail_write),
        COMPLETION_FATAL_INTERNAL
    );

    let mut fail_flush = FailingWriter {
        fail_on_write: false,
        fail_on_flush: true,
    };
    assert_eq!(
        write_console_log(&args, &mut fail_flush),
        COMPLETION_FATAL_INTERNAL
    );
}

#[test]
fn c_abi_console_log_handles_empty_null_valid_and_unsupported() {
    let console_log: RuntimeConsoleLogFn = njc_rt_console_log;

    // SAFETY: `count == 0`, so `njc_rt_console_log` does not dereference `args`.
    let empty_status = unsafe { console_log(ptr::null(), 0) };
    assert_eq!(empty_status, COMPLETION_NORMAL);

    // SAFETY: `args` is null; `njc_rt_console_log` checks for null before dereferencing.
    let null_status = unsafe { console_log(ptr::null(), 1) };
    assert_eq!(null_status, COMPLETION_FATAL_INTERNAL);

    let valid = [JsValue::from_number(123.0), JsValue::UNDEFINED];
    // SAFETY: `valid` is a live slice of 2 initialized `JsValue` elements.
    let valid_status = unsafe { console_log(valid.as_ptr(), valid.len()) };
    assert_eq!(valid_status, COMPLETION_NORMAL);

    let unsupported = [JsValue {
        tag: TAG_NULL,
        payload: 0,
    }];
    // SAFETY: `unsupported` is a live slice of 1 initialized `JsValue` element.
    let unsupported_status = unsafe { console_log(unsupported.as_ptr(), unsupported.len()) };
    assert_eq!(unsupported_status, COMPLETION_FATAL_UNSUPPORTED);
}
