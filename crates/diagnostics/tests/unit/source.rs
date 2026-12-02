use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

fn temp_file_path(suffix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "njc-diag-test-{}-{nanos}-{suffix}",
        std::process::id()
    ))
}

#[test]
fn source_id_roundtrip_and_ordering() {
    let a = SourceId::new(0);
    let b = SourceId::new(3);
    assert_eq!(a.as_u32(), 0);
    assert_eq!(b.as_u32(), 3);
    assert!(a < b);
}

#[test]
fn span_constructors_and_clamping() {
    let s1 = Span::new(5, 10);
    assert_eq!(s1.start, 5);
    assert_eq!(s1.end, 10);
    assert_eq!(s1.len(), 5);
    assert!(!s1.is_empty());

    // end < start clamps end to start
    let s2 = Span::new(10, 3);
    assert_eq!(s2, Span::empty(10));
    assert_eq!(s2.len(), 0);
    assert!(s2.is_empty());

    let clamped = Span::new(2, 50).clamp_to(8);
    assert_eq!(clamped, Span::new(2, 8));

    let clamped_past = Span::new(20, 50).clamp_to(8);
    assert_eq!(clamped_past, Span::empty(8));
}

#[test]
fn source_file_from_text_and_empty() {
    let empty = SourceFile::from_text(SourceId::new(0), "<empty>", "");
    assert_eq!(empty.id(), SourceId::new(0));
    assert_eq!(empty.name(), "<empty>");
    assert_eq!(empty.path(), None);
    assert_eq!(empty.text(), "");
    assert_eq!(empty.len(), 0);
    assert!(empty.is_empty());
    assert_eq!(empty.line_count(), 1);
    assert_eq!(empty.line_slice(0), None);
    assert_eq!(empty.line_slice(1), Some(""));
    assert_eq!(empty.line_slice(2), None);
    assert_eq!(empty.line_col(0), LineColumn { line: 1, column: 1 });
    assert_eq!(empty.line_col(99), LineColumn { line: 1, column: 1 });
    assert_eq!(empty.slice(Span::empty(0)), Some(""));
    assert_eq!(empty.slice(Span::new(0, 1)), None);
}

#[test]
fn source_file_line_endings_lf_crlf_cr() {
    let text = "one\ntwo\r\nthree\rfour";
    let file = SourceFile::from_text(SourceId::new(1), "lines.js", text);
    assert!(!file.is_empty());
    assert_eq!(file.len(), text.len());
    assert_eq!(file.text(), text);
    assert_eq!(file.line_count(), 4);
    assert_eq!(file.line_slice(1), Some("one"));
    assert_eq!(file.line_slice(2), Some("two"));
    assert_eq!(file.line_slice(3), Some("three"));
    assert_eq!(file.line_slice(4), Some("four"));
    assert_eq!(file.line_slice(5), None);

    // Line 1: "one" (0..3), '\n' at 3
    assert_eq!(file.line_col(0), LineColumn { line: 1, column: 1 });
    assert_eq!(file.line_col(3), LineColumn { line: 1, column: 4 });
    // Line 2 starts at 4 ("two")
    assert_eq!(file.line_col(4), LineColumn { line: 2, column: 1 });
    // Line 3 starts at 9 ("three") after \r\n
    assert_eq!(file.line_col(9), LineColumn { line: 3, column: 1 });
    // Line 4 starts at 15 ("four") after standalone \r
    assert_eq!(file.line_col(15), LineColumn { line: 4, column: 1 });
}

#[test]
fn source_file_unicode_and_mid_codepoint_clamping() {
    // 'é' is 2 bytes (0..2), '🦀' is 4 bytes (2..6), 'a' is 1 byte (6..7)
    let text = "é🦀a";
    let file = SourceFile::from_text(SourceId::new(0), "uni.js", text);

    assert_eq!(file.line_col(0), LineColumn { line: 1, column: 1 });
    // Offset 1 is inside 'é' -> snaps down to 0
    assert_eq!(file.line_col(1), LineColumn { line: 1, column: 1 });
    assert_eq!(file.line_col(2), LineColumn { line: 1, column: 2 });
    // Offset 5 is inside '🦀' -> snaps down to 2
    assert_eq!(file.line_col(5), LineColumn { line: 1, column: 2 });
    assert_eq!(file.line_col(6), LineColumn { line: 1, column: 3 });
    // EOF and past-EOF clamp
    assert_eq!(file.line_col(7), LineColumn { line: 1, column: 4 });
    assert_eq!(file.line_col(500), LineColumn { line: 1, column: 4 });

    // Valid slice vs mid-codepoint slice
    assert_eq!(file.slice(Span::new(2, 6)), Some("🦀"));
    assert_eq!(file.slice(Span::new(1, 6)), None);
    assert_eq!(file.slice(Span::new(0, 100)), None);
}

#[test]
fn source_file_from_path_and_read_from_path() {
    let path = temp_file_path("valid.js");
    fs::write(&path, "let x = 1;\n").expect("write temp file");

    let mut map = SourceMap::new();
    assert!(map.is_empty());
    assert_eq!(map.len(), 0);

    let id0 = map.add_text("mem.js", "const a = 1;");
    let id1 = map.add_path("explicit/path.js", "const b = 2;");
    let id2 = map.read_path(&path).expect("read valid utf8");

    assert!(!map.is_empty());
    assert_eq!(map.len(), 3);
    assert_eq!(map.get(id0).expect("id0").name(), "mem.js");
    assert_eq!(
        map.get(id1).expect("id1").path(),
        Some(Path::new("explicit/path.js"))
    );
    assert_eq!(map.get(id2).expect("id2").text(), "let x = 1;\n");
    assert!(map.get(SourceId::new(99)).is_none());

    let _ = fs::remove_file(&path);
}

#[test]
fn source_input_errors_io_and_invalid_utf8() {
    let missing = temp_file_path("does-not-exist.js");
    let mut map = SourceMap::new();
    let err = map.read_path(&missing).expect_err("missing file");
    assert!(matches!(err, SourceInputError::Io { .. }));
    assert!(err.to_string().contains("failed to read"));

    let bad_utf8 = temp_file_path("bad-utf8.js");
    fs::write(&bad_utf8, [0xff, 0xfe, 0x00]).expect("write invalid utf8");
    let err_utf8 = map.read_path(&bad_utf8).expect_err("invalid utf8");
    assert_eq!(
        err_utf8,
        SourceInputError::InvalidUtf8 {
            path: bad_utf8.clone()
        }
    );
    assert!(err_utf8.to_string().contains("not valid UTF-8"));

    let _ = fs::remove_file(&bad_utf8);
}
