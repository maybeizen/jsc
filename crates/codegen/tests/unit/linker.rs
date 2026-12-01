use super::*;

#[test]
fn with_clang_sets_default_driver_and_derives_work() {
    let config = LinkConfig::with_clang(vec![PathBuf::from("a.o")], PathBuf::from("a.out"));
    assert_eq!(config.linker, PathBuf::from("clang"));
    assert_eq!(config.object_paths, vec![PathBuf::from("a.o")]);
    assert_eq!(config.output_path, PathBuf::from("a.out"));

    let cloned = config.clone();
    assert_eq!(config, cloned);
    assert!(format!("{config:?}").contains("clang"));
}

#[test]
fn rejects_empty_object_list() {
    let config = LinkConfig::with_clang(Vec::new(), PathBuf::from("out"));
    let err = link_executable(&config).unwrap_err();
    assert!(matches!(err, CodegenError::EmptyObjectList));
}

#[test]
fn rejects_empty_output_path() {
    let config = LinkConfig::with_clang(vec![PathBuf::from("a.o")], PathBuf::new());
    let err = link_executable(&config).unwrap_err();
    assert!(matches!(
        err,
        CodegenError::InvalidOutputPath {
            reason: "output path must not be empty",
            ..
        }
    ));
}

#[test]
fn rejects_directory_output_path() {
    let config = LinkConfig::with_clang(vec![PathBuf::from("a.o")], std::env::temp_dir());
    let err = link_executable(&config).unwrap_err();
    assert!(matches!(
        err,
        CodegenError::InvalidOutputPath {
            reason: "output path is a directory",
            ..
        }
    ));
}

#[test]
fn reports_linker_spawn_failure() {
    let config = LinkConfig {
        linker: PathBuf::from("njc-nonexistent-linker-for-unit-test"),
        object_paths: vec![PathBuf::from("a.o")],
        output_path: std::env::temp_dir().join("njc-linker-spawn-test-out"),
    };
    let err = link_executable(&config).unwrap_err();
    assert!(matches!(err, CodegenError::LinkerSpawn { .. }));
}
