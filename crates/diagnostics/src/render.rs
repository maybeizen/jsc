//! Deterministic, color-free, panic-free diagnostic text rendering.
//!
//! Caret alignment counts Unicode scalar values (`char`s) and treats tabs as
//! 1 column; terminal display width and tab stops are not modeled.

use std::fmt::Write as _;

use crate::diagnostic::Diagnostic;
use crate::source::{SourceFile, SourceMap, Span};

const MAX_SNIPPET_CHARS: usize = 120;
const CONTEXT_BEFORE_CARET: usize = 40;

/// Renders a single [`Diagnostic`] into a deterministic, color-free string.
///
/// Caret alignment counts Unicode scalar values (`char`s) and treats tabs as
/// 1 column (terminal display width and tab stops are not modeled). Missing
/// [`SourceId`](crate::SourceId) entries or out-of-range spans are handled
/// gracefully without panicking.
#[must_use]
pub fn render_diagnostic(diag: &Diagnostic, sources: &SourceMap) -> String {
    let mut out = String::new();
    let _ = write!(out, "{}[{}]: {}", diag.severity, diag.code, diag.message);

    if let Some(source_id) = diag.source_id
        && let Some(file) = sources.get(source_id)
    {
        if let Some(span) = diag.primary_span {
            render_location_and_snippet(&mut out, file, span, '^', None);
        } else {
            let _ = write!(out, "\n --> {}", file.name());
        }
    }

    for label in &diag.labels {
        if let Some(file) = sources.get(label.source_id) {
            let marker = if label.is_primary { '^' } else { '-' };
            render_location_and_snippet(
                &mut out,
                file,
                label.span,
                marker,
                label.message.as_deref(),
            );
        }
    }

    for note in &diag.notes {
        let _ = write!(out, "\n = note: {note}");
    }

    if let Some(help) = &diag.help {
        let _ = write!(out, "\n = help: {help}");
    }

    out
}

/// Renders a slice of [`Diagnostic`]s separated by blank lines.
#[must_use]
pub fn render_diagnostics(diags: &[Diagnostic], sources: &SourceMap) -> String {
    let mut out = String::new();
    for (idx, diag) in diags.iter().enumerate() {
        if idx > 0 {
            out.push_str("\n\n");
        }
        out.push_str(&render_diagnostic(diag, sources));
    }
    out
}

fn render_location_and_snippet(
    out: &mut String,
    file: &SourceFile,
    span: Span,
    marker: char,
    label_msg: Option<&str>,
) {
    let clamped = span.clamp_to(file.len());
    let start_lc = file.line_col(clamped.start);
    let _ = write!(
        out,
        "\n --> {}:{}:{}",
        file.name(),
        start_lc.line,
        start_lc.column
    );

    let line_text = file.line_slice(start_lc.line).unwrap_or("");
    let total_chars = line_text.chars().count();
    let caret_start_0 = start_lc.column - 1;

    let end_lc = file.line_col(clamped.end);
    let raw_caret_len = if clamped.is_empty() {
        1
    } else if end_lc.line > start_lc.line {
        (total_chars + 1).saturating_sub(start_lc.column).max(1)
    } else {
        end_lc.column.saturating_sub(start_lc.column).max(1)
    };

    let (displayed, caret_offset, caret_len) =
        window_line(line_text, total_chars, caret_start_0, raw_caret_len);

    let line_num = start_lc.line.to_string();
    let gutter_pad = " ".repeat(line_num.len());
    let caret_pad = " ".repeat(caret_offset);
    let carets: String = std::iter::repeat_n(marker, caret_len).collect();

    let _ = write!(out, "\n {gutter_pad} |");
    let _ = write!(out, "\n {line_num} | {displayed}");
    let _ = write!(out, "\n {gutter_pad} | {caret_pad}{carets}");
    if let Some(msg) = label_msg {
        let _ = write!(out, " {msg}");
    }
}

fn window_line(
    line_text: &str,
    total_chars: usize,
    caret_start_0: usize,
    raw_caret_len: usize,
) -> (String, usize, usize) {
    if total_chars <= MAX_SNIPPET_CHARS {
        return (line_text.to_owned(), caret_start_0, raw_caret_len);
    }

    let max_start = total_chars - MAX_SNIPPET_CHARS;
    let window_start = caret_start_0
        .saturating_sub(CONTEXT_BEFORE_CARET)
        .min(max_start);
    let window_end = window_start + MAX_SNIPPET_CHARS;

    let mut displayed = String::new();
    let prefix_len = if window_start > 0 {
        displayed.push_str("...");
        3
    } else {
        0
    };

    for ch in line_text.chars().skip(window_start).take(MAX_SNIPPET_CHARS) {
        displayed.push(ch);
    }

    if window_end < total_chars {
        displayed.push_str("...");
    }

    let rel_start = caret_start_0 - window_start;
    let available = MAX_SNIPPET_CHARS.saturating_sub(rel_start).max(1);
    let caret_len = raw_caret_len.min(available);

    (displayed, prefix_len + rel_start, caret_len)
}

#[cfg(test)]
#[path = "../tests/unit/render.rs"]
mod tests;
