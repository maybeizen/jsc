//! Isolated temporary workspace directories for native compilation and execution tests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::HarnessError;

static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);

/// An isolated temporary directory for test artifacts.
///
/// Each workspace is created with a process-unique and counter-unique directory
/// name so concurrent tests never collide. Unless [`Self::preserve_on_drop`] is
/// enabled, the directory and all its contents are removed when dropped.
#[derive(Debug)]
pub struct TestWorkspace {
    path: PathBuf,
    preserve: bool,
}

impl TestWorkspace {
    /// Creates a new isolated workspace directory under [`std::env::temp_dir()`].
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::WorkspaceIo`] if creating the directory fails.
    pub fn new(label: &str) -> Result<Self, HarnessError> {
        Self::new_in(&std::env::temp_dir(), label)
    }

    /// Creates a new isolated workspace directory inside `base`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::WorkspaceIo`] if `base` does not exist, is not a
    /// directory, or cannot be written to.
    pub fn new_in(base: &Path, label: &str) -> Result<Self, HarnessError> {
        let sanitized = sanitize_label(label);
        let pid = std::process::id();
        let seq = NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
        let dir_name = format!("njc-test-{sanitized}-{pid}-{seq}");
        let path = base.join(dir_name);

        std::fs::create_dir(&path).map_err(|source| HarnessError::WorkspaceIo {
            path: path.clone(),
            source,
        })?;

        Ok(Self {
            path,
            preserve: false,
        })
    }

    /// Returns the root path of this workspace directory.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the path to a named artifact inside this workspace.
    #[must_use]
    pub fn artifact_path(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    /// Writes `contents` to a file at `rel` inside this workspace, creating any
    /// intermediate parent subdirectories as needed.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::WorkspaceIo`] if creating parent directories or
    /// writing the file fails.
    pub fn write_file(&self, rel: &str, contents: &[u8]) -> Result<PathBuf, HarnessError> {
        let dest = self.path.join(rel);
        if let Some(rel_parent) = Path::new(rel)
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            let full_parent = self.path.join(rel_parent);
            std::fs::create_dir_all(&full_parent).map_err(|source| HarnessError::WorkspaceIo {
                path: full_parent,
                source,
            })?;
        }
        std::fs::write(&dest, contents).map_err(|source| HarnessError::WorkspaceIo {
            path: dest.clone(),
            source,
        })?;
        Ok(dest)
    }

    /// Controls whether this workspace directory is preserved on disk when dropped.
    pub fn preserve_on_drop(&mut self, preserve: bool) {
        self.preserve = preserve;
    }

    /// Returns `true` if this workspace will be preserved on disk when dropped.
    #[must_use]
    pub fn is_preserved(&self) -> bool {
        self.preserve
    }
}

impl Drop for TestWorkspace {
    fn drop(&mut self) {
        if !self.preserve {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn sanitize_label(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "workspace".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn workspace_creates_writes_and_cleans_up_on_drop() {
        let dir_path = {
            let ws = TestWorkspace::new("unit test/label!").expect("create workspace");
            assert!(ws.path().is_dir());
            assert!(!ws.is_preserved());
            assert_eq!(ws.artifact_path("out.o"), ws.path().join("out.o"));

            let top_file = ws
                .write_file("hello.txt", b"hello")
                .expect("write top file");
            assert_eq!(std::fs::read(&top_file).expect("read top file"), b"hello");

            let nested_file = ws
                .write_file("nested/dir/file.txt", b"nested")
                .expect("write nested file");
            assert_eq!(
                std::fs::read(&nested_file).expect("read nested file"),
                b"nested"
            );

            ws.path().to_path_buf()
        };

        assert!(!dir_path.exists(), "workspace should be removed on drop");
    }

    #[test]
    fn workspace_empty_label_uses_default_name() {
        let ws = TestWorkspace::new("").expect("create workspace with empty label");
        let name = ws
            .path()
            .file_name()
            .and_then(|n| n.to_str())
            .expect("valid dir name");
        assert!(name.starts_with("njc-test-workspace-"));
    }

    #[test]
    fn workspace_preserve_on_drop_keeps_directory() {
        let preserved_path = {
            let mut ws = TestWorkspace::new("preserve").expect("create workspace");
            ws.preserve_on_drop(true);
            assert!(ws.is_preserved());
            ws.write_file("keep.txt", b"keep").expect("write keep file");
            ws.path().to_path_buf()
        };

        assert!(
            preserved_path.is_dir(),
            "preserved workspace must remain on disk after drop"
        );
        std::fs::remove_dir_all(&preserved_path).expect("cleanup preserved workspace");
    }

    #[test]
    fn workspace_concurrent_creation_produces_unique_directories() {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    let ws = TestWorkspace::new("concurrent").expect("create workspace");
                    assert!(ws.path().is_dir());
                    ws.path().to_path_buf()
                })
            })
            .collect();

        let paths: HashSet<PathBuf> = handles
            .into_iter()
            .map(|h| h.join().expect("thread join"))
            .collect();
        assert_eq!(paths.len(), 8);
    }

    #[test]
    fn workspace_new_in_invalid_base_returns_workspace_io() {
        let missing_base = PathBuf::from("/nonexistent/njc-test-harness-base/path");
        let err = TestWorkspace::new_in(&missing_base, "fail").expect_err("invalid base must fail");
        assert!(matches!(err, HarnessError::WorkspaceIo { .. }));
    }

    #[test]
    fn workspace_write_file_errors_on_blocked_parent_and_directory_target() {
        let ws = TestWorkspace::new("write-errors").expect("create workspace");
        ws.write_file("blocker", b"file").expect("create blocker");

        let parent_err = ws
            .write_file("blocker/child.txt", b"data")
            .expect_err("creating dir under regular file must fail");
        assert!(matches!(parent_err, HarnessError::WorkspaceIo { .. }));

        ws.write_file("subdir/existing.txt", b"ok")
            .expect("create subdir");
        let write_err = ws
            .write_file("subdir", b"cannot overwrite dir")
            .expect_err("writing file over directory must fail");
        assert!(matches!(write_err, HarnessError::WorkspaceIo { .. }));
    }
}
