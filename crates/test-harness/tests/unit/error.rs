use super::*;

#[test]
fn display_and_source_cover_all_variants() {
    let workspace_err = HarnessError::WorkspaceIo {
        path: PathBuf::from("/tmp/njc-bad"),
        source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
    };
    assert!(workspace_err.to_string().contains("/tmp/njc-bad"));
    assert!(workspace_err.to_string().contains("denied"));
    assert!(workspace_err.source().is_some());

    let invalid_ws_path = HarnessError::InvalidWorkspacePath {
        path: PathBuf::from("../escape"),
        reason: "workspace-relative path must not contain `..`",
    };
    assert!(invalid_ws_path.to_string().contains("../escape"));
    assert!(invalid_ws_path.source().is_none());

    let codegen_err: HarnessError = njc_codegen::CodegenError::EmptyObjectList.into();
    assert!(codegen_err.to_string().contains("codegen failed"));
    assert!(codegen_err.source().is_some());

    let spawn_err = HarnessError::SpawnFailed {
        program: PathBuf::from("/no/such/bin"),
        source: std::io::Error::new(std::io::ErrorKind::NotFound, "not found"),
    };
    assert!(spawn_err.to_string().contains("/no/such/bin"));
    assert!(spawn_err.source().is_some());

    let wait_err = HarnessError::WaitFailed {
        program: PathBuf::from("/bin/true"),
        source: std::io::Error::other("wait failed"),
    };
    assert!(wait_err.to_string().contains("/bin/true"));
    assert!(wait_err.source().is_some());

    let timeout_err = HarnessError::Timeout {
        program: PathBuf::from("/bin/sleep"),
        timeout: Duration::from_millis(50),
        stdout: "out\n".to_string(),
        stderr: "err\n".to_string(),
    };
    let timeout_msg = timeout_err.to_string();
    assert!(timeout_msg.contains("/bin/sleep"));
    assert!(timeout_msg.contains("out"));
    assert!(timeout_msg.contains("err"));
    assert!(timeout_err.source().is_none());

    let tool_err = HarnessError::ToolFailed {
        program: "readelf".to_string(),
        status_code: Some(1),
        stderr: "bad elf\n".to_string(),
    };
    assert!(tool_err.to_string().contains("readelf"));
    assert!(tool_err.to_string().contains("bad elf"));
    assert!(tool_err.source().is_none());

    let artifact_err = HarnessError::ArtifactViolation {
        message: "linked libLLVM".to_string(),
    };
    assert!(artifact_err.to_string().contains("linked libLLVM"));
    assert!(artifact_err.source().is_none());

    let mismatch_err = HarnessError::OracleVersionMismatch {
        expected: "v25.9.0".to_string(),
        actual: "v22.0.0".to_string(),
    };
    assert!(mismatch_err.to_string().contains("v25.9.0"));
    assert!(mismatch_err.to_string().contains("v22.0.0"));
    assert!(mismatch_err.source().is_none());

    let invalid_ver_err = HarnessError::InvalidOracleVersion {
        raw: "not-a-version".to_string(),
    };
    assert!(invalid_ver_err.to_string().contains("not-a-version"));
    assert!(invalid_ver_err.source().is_none());

    let fixture_inner = crate::fixture::parse_fixture_str("invalid_line_without_equals")
        .expect_err("malformed fixture must fail");
    let fixture_err: HarnessError = fixture_inner.into();
    assert!(fixture_err.to_string().contains("fixture error"));
    assert!(fixture_err.source().is_some());
}
