use std::collections::HashSet;

use super::*;

#[test]
fn workspace_creates_writes_and_cleans_up_on_drop() {
    let dir_path = {
        let ws = TestWorkspace::new("unit_test/label!").expect("create workspace");
        assert!(ws.path().is_dir());
        assert!(!ws.is_preserved());
        let name = ws.path().file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("njc-test-unit_test_label_-"));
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

#[test]
fn workspace_rejects_escaping_and_invalid_relative_paths() {
    let ws = TestWorkspace::new("path-validation").expect("create workspace");

    for (bad_path, expected_reason) in [
        ("", "workspace-relative path must not be empty"),
        (
            "/etc/passwd",
            "workspace-relative path must not be absolute",
        ),
        ("../escape", "workspace-relative path must not contain `..`"),
        (
            "nested/../../escape",
            "workspace-relative path must not contain `..`",
        ),
        ("./dot", "workspace-relative path must not contain `.`"),
    ] {
        let artifact_err = ws
            .try_artifact_path(bad_path)
            .expect_err("invalid artifact path must be rejected");
        assert!(
            matches!(
                artifact_err,
                HarnessError::InvalidWorkspacePath { reason, .. } if reason == expected_reason
            ),
            "unexpected error for `{bad_path}`: {artifact_err:?}"
        );

        let write_err = ws
            .write_file(bad_path, b"nope")
            .expect_err("invalid write_file path must be rejected");
        assert!(matches!(
            write_err,
            HarnessError::InvalidWorkspacePath { reason, .. } if reason == expected_reason
        ));
    }
}

#[test]
fn workspace_new_in_retries_on_already_exists_and_bounds_retries() {
    let parent = TestWorkspace::new("collision-parent").expect("create parent");
    let pid = std::process::id();
    let colliding_name = workspace_dir_name("retry", pid, 0);
    assert_eq!(colliding_name, format!("njc-test-retry-{pid}-0"));
    std::fs::create_dir(parent.path().join(&colliding_name)).expect("precreate colliding dir");

    let mut seqs = [0_u64, 1_u64].into_iter();
    let ws = TestWorkspace::new_in_with_seq(parent.path(), "retry", &mut || {
        seqs.next().expect("two sequence numbers")
    })
    .expect("collision should retry with next sequence");
    assert_eq!(
        ws.path().file_name().and_then(|n| n.to_str()),
        Some(workspace_dir_name("retry", pid, 1).as_str())
    );

    let exhausted = TestWorkspace::new_in_with_seq(parent.path(), "retry", &mut || 0)
        .expect_err("exhausting retries must return WorkspaceIo");
    assert!(matches!(
        exhausted,
        HarnessError::WorkspaceIo { ref source, .. }
            if source.kind() == std::io::ErrorKind::AlreadyExists
    ));
}
