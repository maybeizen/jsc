//! Source file storage, spans, and deterministic line/column mapping.

use std::error::Error;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Opaque identifier for a source file stored in a [`SourceMap`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceId(u32);

impl SourceId {
    /// Creates a new [`SourceId`] from a raw `u32` index.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns the underlying `u32` value of this source identifier.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// Half-open 0-based UTF-8 byte offset range `[start, end)` within a [`SourceFile`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    /// Inclusive start byte offset.
    pub start: u32,
    /// Exclusive end byte offset (`end >= start`).
    pub end: u32,
}

impl Span {
    /// Creates a new [`Span`], clamping `end` to at least `start`.
    #[must_use]
    pub fn new(start: u32, end: u32) -> Self {
        Self {
            start,
            end: end.max(start),
        }
    }

    /// Creates a zero-length [`Span`] at the given byte offset.
    #[must_use]
    pub const fn empty(offset: u32) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    /// Returns the byte length of this span.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end - self.start
    }

    /// Returns `true` if the span covers zero bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Clamps both `start` and `end` to at most `len` (saturated to `u32::MAX`).
    #[must_use]
    pub fn clamp_to(self, len: usize) -> Self {
        let max = u32::try_from(len).unwrap_or(u32::MAX);
        Self {
            start: self.start.min(max),
            end: self.end.min(max),
        }
    }
}

/// 1-based line and column position within a [`SourceFile`].
///
/// `line` is 1-based and `column` is 1-based, counted in **Unicode scalar
/// values (`char`s)** from the start of the line.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LineColumn {
    /// 1-based line number.
    pub line: usize,
    /// 1-based column number counted in Unicode scalar values (`char`s).
    pub column: usize,
}

/// Error returned when reading or decoding a source file fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceInputError {
    /// Reading the source file from disk failed.
    Io {
        /// Path that failed to read.
        path: PathBuf,
        /// Human-readable I/O error message.
        message: String,
    },
    /// The file contents were not valid UTF-8.
    InvalidUtf8 {
        /// Path containing invalid UTF-8 bytes.
        path: PathBuf,
    },
}

impl fmt::Display for SourceInputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(f, "failed to read `{}`: {message}", path.display())
            }
            Self::InvalidUtf8 { path } => {
                write!(f, "source file `{}` is not valid UTF-8", path.display())
            }
        }
    }
}

impl Error for SourceInputError {}

/// An immutable UTF-8 source file with precomputed line-start offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    id: SourceId,
    name: String,
    path: Option<PathBuf>,
    text: String,
    line_starts: Vec<u32>,
}

impl SourceFile {
    /// Creates a [`SourceFile`] from an in-memory buffer and display name.
    #[must_use]
    pub fn from_text(id: SourceId, name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let line_starts = compute_line_starts(&text);
        Self {
            id,
            name: name.into(),
            path: None,
            text,
            line_starts,
        }
    }

    /// Creates a [`SourceFile`] associated with a filesystem path and already-loaded text.
    #[must_use]
    pub fn from_path(id: SourceId, path: impl Into<PathBuf>, text: impl Into<String>) -> Self {
        let path = path.into();
        let name = path.to_string_lossy().into_owned();
        let text = text.into();
        let line_starts = compute_line_starts(&text);
        Self {
            id,
            name,
            path: Some(path),
            text,
            line_starts,
        }
    }

    /// Reads a UTF-8 [`SourceFile`] from `path`, returning [`SourceInputError`] on
    /// I/O failure or invalid UTF-8.
    pub fn read_from_path(id: SourceId, path: impl AsRef<Path>) -> Result<Self, SourceInputError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|err| SourceInputError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
        let text = String::from_utf8(bytes).map_err(|_| SourceInputError::InvalidUtf8 {
            path: path.to_path_buf(),
        })?;
        Ok(Self::from_path(id, path.to_path_buf(), text))
    }

    /// Returns this file's [`SourceId`].
    #[must_use]
    pub const fn id(&self) -> SourceId {
        self.id
    }

    /// Returns the display name (or lossy path) of this source file.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the filesystem path if this source file was created from a path.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Returns the full UTF-8 source text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the byte length of the source text.
    #[must_use]
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// Returns `true` if the source text is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Returns the number of lines in the source text (at least 1).
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Maps a 0-based byte offset to a 1-based [`LineColumn`].
    ///
    /// Out-of-range offsets are clamped to EOF, and mid-codepoint offsets are
    /// snapped down to the nearest valid UTF-8 character boundary. Never panics.
    #[must_use]
    pub fn line_col(&self, offset: u32) -> LineColumn {
        let mut byte_offset = (offset as usize).min(self.text.len());
        while !self.text.is_char_boundary(byte_offset) {
            byte_offset -= 1;
        }
        let line_idx = self
            .line_starts
            .partition_point(|&start| (start as usize) <= byte_offset)
            - 1;
        let line_start = self.line_starts[line_idx] as usize;
        let column = self.text[line_start..byte_offset].chars().count() + 1;
        LineColumn {
            line: line_idx + 1,
            column,
        }
    }

    /// Returns the 1-based line text with trailing `\r\n`, `\n`, or `\r` stripped,
    /// or `None` if `line_1_based` is out of range.
    #[must_use]
    pub fn line_slice(&self, line_1_based: usize) -> Option<&str> {
        if line_1_based == 0 || line_1_based > self.line_starts.len() {
            return None;
        }
        let idx = line_1_based - 1;
        let start = self.line_starts[idx] as usize;
        let end = self
            .line_starts
            .get(idx + 1)
            .map_or(self.text.len(), |&next| next as usize);
        let raw = &self.text[start..end];
        let trimmed = raw
            .strip_suffix("\r\n")
            .or_else(|| raw.strip_suffix('\n'))
            .or_else(|| raw.strip_suffix('\r'))
            .unwrap_or(raw);
        Some(trimmed)
    }

    /// Returns the UTF-8 substring covered by `span`, or `None` if `span` is out
    /// of bounds or either endpoint does not lie on a UTF-8 character boundary.
    #[must_use]
    pub fn slice(&self, span: Span) -> Option<&str> {
        self.text.get(span.start as usize..span.end as usize)
    }
}

fn compute_line_starts(text: &str) -> Vec<u32> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            if bytes.get(i + 1) == Some(&b'\n') {
                i += 2;
            } else {
                i += 1;
            }
            starts.push(i as u32);
        } else if bytes[i] == b'\n' {
            i += 1;
            starts.push(i as u32);
        } else {
            i += 1;
        }
    }
    starts
}

/// Collection of [`SourceFile`]s indexed by [`SourceId`].
#[derive(Default, Debug)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    /// Creates an empty [`SourceMap`].
    #[must_use]
    pub fn new() -> Self {
        Self { files: Vec::new() }
    }

    /// Adds an in-memory source buffer and returns its assigned [`SourceId`].
    pub fn add_text(&mut self, name: impl Into<String>, text: impl Into<String>) -> SourceId {
        let id = SourceId::new(self.files.len() as u32);
        self.files.push(SourceFile::from_text(id, name, text));
        id
    }

    /// Adds a source buffer associated with `path` and returns its [`SourceId`].
    pub fn add_path(&mut self, path: impl Into<PathBuf>, text: impl Into<String>) -> SourceId {
        let id = SourceId::new(self.files.len() as u32);
        self.files.push(SourceFile::from_path(id, path, text));
        id
    }

    /// Reads a UTF-8 source file from `path`, adds it to the map, and returns its [`SourceId`].
    pub fn read_path(&mut self, path: impl AsRef<Path>) -> Result<SourceId, SourceInputError> {
        let id = SourceId::new(self.files.len() as u32);
        let file = SourceFile::read_from_path(id, path)?;
        self.files.push(file);
        Ok(id)
    }

    /// Looks up a [`SourceFile`] by its [`SourceId`].
    #[must_use]
    pub fn get(&self, id: SourceId) -> Option<&SourceFile> {
        self.files.get(id.as_u32() as usize)
    }

    /// Returns the number of source files stored in this map.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Returns `true` if no source files have been added.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

#[cfg(test)]
#[path = "../tests/unit/source.rs"]
mod tests;
