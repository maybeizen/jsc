//! Isolated temporary workspace directories for native compilation and execution tests.

use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::HarnessError;

static NEXT_WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);
const MAX_CREATE_ATTEMPTS: usize = 64;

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
    /// Retries with the next sequence number if a stale preserved directory
    /// collides with a reused PID/sequence name.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::WorkspaceIo`] if `base` does not exist, is not a
    /// directory, cannot be written to, or all retry attempts collide.
    pub fn new_in(base: &Path, label: &str) -> Result<Self, HarnessError> {
        Self::new_in_with_seq(base, label, &mut || {
            NEXT_WORKSPACE_ID.fetch_add(1, Ordering::Relaxed)
        })
    }

    fn new_in_with_seq(
        base: &Path,
        label: &str,
        next_seq: &mut dyn FnMut() -> u64,
    ) -> Result<Self, HarnessError> {
        let sanitized = sanitize_label(label);
        let pid = std::process::id();
        let mut attempts = 0usize;

        loop {
            attempts += 1;
            let seq = next_seq();
            let path = base.join(workspace_dir_name(&sanitized, pid, seq));
            match std::fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        preserve: false,
                    });
                }
                Err(source)
                    if source.kind() == std::io::ErrorKind::AlreadyExists
                        && attempts < MAX_CREATE_ATTEMPTS => {}
                Err(source) => {
                    return Err(HarnessError::WorkspaceIo { path, source });
                }
            }
        }
    }

    /// Returns the root path of this workspace directory.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Joins a lexically validated relative artifact path to the workspace root.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::InvalidWorkspacePath`] for empty or absolute
    /// paths, leading `.` components, and `..` components.
    pub fn try_artifact_path(&self, rel: &str) -> Result<PathBuf, HarnessError> {
        let rel_path = validate_relative_path(rel)?;
        Ok(self.path.join(rel_path))
    }

    /// Returns the path to a named artifact inside this workspace.
    ///
    /// Prefer [`Self::try_artifact_path`] when `name` is caller-controlled.
    ///
    /// # Panics
    ///
    /// Panics if `name` is not a valid workspace-relative path.
    #[must_use]
    pub fn artifact_path(&self, name: &str) -> PathBuf {
        self.try_artifact_path(name)
            .expect("artifact_path requires a valid workspace-relative path")
    }

    /// Writes `contents` to a file at `rel` inside this workspace, creating any
    /// intermediate parent subdirectories as needed.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::InvalidWorkspacePath`] for rejected paths
    /// documented by [`Self::try_artifact_path`], or
    /// [`HarnessError::WorkspaceIo`] if creating parent directories or writing
    /// the file fails.
    pub fn write_file(&self, rel: &str, contents: &[u8]) -> Result<PathBuf, HarnessError> {
        let dest = self.try_artifact_path(rel)?;
        if let Some(parent) = dest.parent().filter(|parent| *parent != self.path) {
            std::fs::create_dir_all(parent).map_err(|source| HarnessError::WorkspaceIo {
                path: parent.to_path_buf(),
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

fn workspace_dir_name(sanitized_label: &str, pid: u32, seq: u64) -> String {
    format!("njc-test-{sanitized_label}-{pid}-{seq}")
}

fn validate_relative_path(rel: &str) -> Result<&Path, HarnessError> {
    let path = Path::new(rel);
    let mut has_components = false;
    for component in path.components() {
        match component {
            Component::Normal(_) => has_components = true,
            Component::Prefix(_) | Component::RootDir => {
                return Err(HarnessError::InvalidWorkspacePath {
                    path: path.to_path_buf(),
                    reason: "workspace-relative path must not be absolute",
                });
            }
            Component::ParentDir => {
                return Err(HarnessError::InvalidWorkspacePath {
                    path: path.to_path_buf(),
                    reason: "workspace-relative path must not contain `..`",
                });
            }
            Component::CurDir => {
                return Err(HarnessError::InvalidWorkspacePath {
                    path: path.to_path_buf(),
                    reason: "workspace-relative path must not contain `.`",
                });
            }
        }
    }
    if !has_components {
        return Err(HarnessError::InvalidWorkspacePath {
            path: path.to_path_buf(),
            reason: "workspace-relative path must not be empty",
        });
    }
    Ok(path)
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
#[path = "../tests/unit/workspace.rs"]
mod tests;
