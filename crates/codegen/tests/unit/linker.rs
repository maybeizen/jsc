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

#[test]
fn runtime_archives_follow_objects_and_select_the_matching_profiler_explicitly() {
    let config = LinkConfig::with_clang(vec!["startup.o".into()], "out".into());
    let normal = RuntimeArchive::new("build path/libnjc_runtime.a".into());
    let instrumented = RuntimeArchive::instrumented(
        "coverage path/libnjc_runtime.a".into(),
        "toolchain path/libprofiler_builtins.rlib".into(),
    );
    let arguments = |runtime| {
        linker_command(&config, runtime)
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    };
    let plain = arguments(Some(&normal));
    assert!(plain.contains(&"-pie".to_owned()));
    assert!(plain.contains(&format!("-Wl,--dynamic-linker={LINUX_X86_64_INTERPRETER}")));
    assert!(plain.contains(&format!(
        "-Wl,--require-defined={}",
        njc_runtime_abi::RUNTIME_ABI_MARKER_SYMBOL
    )));
    assert!(
        plain
            .windows(3)
            .any(|args| args == ["startup.o", "./build path/libnjc_runtime.a", "-lgcc_s"])
    );
    assert!(
        !plain
            .iter()
            .any(|arg| arg.contains("__llvm_profile_runtime"))
    );

    let coverage = arguments(Some(&instrumented));
    assert!(coverage.windows(3).any(|args| args
        == [
            "startup.o",
            "./coverage path/libnjc_runtime.a",
            "./toolchain path/libprofiler_builtins.rlib",
        ]));
    assert!(coverage.contains(&"-Wl,--require-defined=__llvm_profile_runtime".to_owned()));
}
