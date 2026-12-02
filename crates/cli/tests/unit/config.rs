use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("njc-config-test-{label}-{pid}-{id}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn parses_js_comp_test_njc_toml() {
    let raw = include_str!("../../../../js-comp-test/njc.toml");
    let cfg = parse_config_str(Path::new("js-comp-test/njc.toml"), raw)
        .expect("js-comp-test/njc.toml must parse cleanly");

    assert_eq!(cfg.name.as_deref(), Some("js-comp-test"));
    assert_eq!(cfg.entry, PathBuf::from("main.js"));
    assert_eq!(cfg.output_dir, PathBuf::from("out"));
    assert_eq!(cfg.output_name.as_deref(), Some("main"));
    assert_eq!(cfg.opt_level, OptLevel::Debug);
}

#[test]
fn applies_defaults_when_optional_keys_are_omitted() {
    let raw = r#"
[project]
entry = "src/app.js"
"#;
    let cfg = parse_config_str(Path::new("njc.toml"), raw).expect("minimal config must parse");

    assert_eq!(cfg.name, None);
    assert_eq!(cfg.entry, PathBuf::from("src/app.js"));
    assert_eq!(cfg.output_dir, PathBuf::from("out"));
    assert_eq!(cfg.output_name, None);
    assert_eq!(cfg.opt_level, OptLevel::Debug);
}

#[test]
fn parses_all_supported_optimization_levels() {
    for (raw_opt, expected) in [
        ("0", OptLevel::Debug),
        ("debug", OptLevel::Debug),
        ("2", OptLevel::Release),
        ("release", OptLevel::Release),
    ] {
        let text =
            format!("[project]\nentry = \"main.js\"\n[build]\noptimization = \"{raw_opt}\"\n");
        let cfg = parse_config_str(Path::new("njc.toml"), &text)
            .expect("valid optimization profile must parse");
        assert_eq!(cfg.opt_level, expected, "optimization = {raw_opt}");
    }
}

#[test]
fn handles_comments_whitespace_and_string_escapes() {
    let raw = concat!(
        "# leading comment\r\n",
        "   # indented comment\r\n",
        "\r\n",
        "  [ project ]  # section inline comment\r\n",
        "name = \"app #1 \\\"quoted\\\" \\\\ \\n\\r\\t\"\t# trailing comment\r\n",
        "entry = \"src/main.js\"#immediate comment\r\n",
        "[build] # build section\r\n",
        "output-dir = \"dist/bin\"\r\n",
        "output-name = \"my-app\"   \r\n",
        "optimization = \"release\"\r\n",
    );
    let cfg = parse_config_str(Path::new("njc.toml"), raw).expect("config with escapes must parse");

    assert_eq!(cfg.name.as_deref(), Some("app #1 \"quoted\" \\ \n\r\t"));
    assert_eq!(cfg.entry, PathBuf::from("src/main.js"));
    assert_eq!(cfg.output_dir, PathBuf::from("dist/bin"));
    assert_eq!(cfg.output_name.as_deref(), Some("my-app"));
    assert_eq!(cfg.opt_level, OptLevel::Release);
}

#[test]
fn resolves_entry_and_output_paths() {
    let explicit_name = LoadedConfig {
        config_path: PathBuf::from("/workspace/app/njc.toml"),
        config_dir: PathBuf::from("/workspace/app"),
        config: ProjectConfig {
            name: Some("app".to_owned()),
            entry: PathBuf::from("src/entry.js"),
            output_dir: PathBuf::from("build"),
            output_name: Some("custom-bin".to_owned()),
            opt_level: OptLevel::Release,
        },
    };
    assert_eq!(
        explicit_name.resolve_entry(),
        PathBuf::from("/workspace/app/src/entry.js")
    );
    assert_eq!(
        explicit_name.resolve_output(),
        PathBuf::from("/workspace/app/build/custom-bin")
    );

    let stem_fallback = LoadedConfig {
        config_path: PathBuf::from("/workspace/app/njc.toml"),
        config_dir: PathBuf::from("/workspace/app"),
        config: ProjectConfig {
            name: None,
            entry: PathBuf::from("src/hello.js"),
            output_dir: PathBuf::from("out"),
            output_name: None,
            opt_level: OptLevel::Debug,
        },
    };
    assert_eq!(
        stem_fallback.resolve_output(),
        PathBuf::from("/workspace/app/out/hello")
    );

    let main_fallback = LoadedConfig {
        config_path: PathBuf::from("/workspace/app/njc.toml"),
        config_dir: PathBuf::from("/workspace/app"),
        config: ProjectConfig {
            name: None,
            entry: PathBuf::from(".."),
            output_dir: PathBuf::from("out"),
            output_name: None,
            opt_level: OptLevel::Debug,
        },
    };
    assert_eq!(
        main_fallback.resolve_output(),
        PathBuf::from("/workspace/app/out/main")
    );

    assert_eq!(
        config_dir_for(Path::new("/a/b/njc.toml"), Path::new("/fallback")),
        PathBuf::from("/a/b")
    );
    assert_eq!(
        config_dir_for(Path::new("njc.toml"), Path::new("/fallback")),
        PathBuf::from("/fallback")
    );
    assert_eq!(
        config_dir_for(Path::new("/"), Path::new("/fallback")),
        PathBuf::from("/fallback")
    );
}

#[test]
fn rejects_section_parse_errors() {
    let path = Path::new("bad.toml");

    let cases: &[(&str, usize, &str)] = &[
        ("[project", 1, "unclosed"),
        ("[project] trailing", 1, "trailing"),
        ("[unknown]\nentry = \"a.js\"", 1, "unknown section"),
        ("[]\nentry = \"a.js\"", 1, "unknown section"),
        (
            "[project]\nentry = \"a.js\"\n[project]\nname = \"x\"",
            3,
            "duplicate section `[project]`",
        ),
        (
            "[project]\nentry = \"a.js\"\n[build]\n[build]",
            4,
            "duplicate section `[build]`",
        ),
        ("entry = \"a.js\"", 1, "before any section"),
    ];

    for &(input, expected_line, expected_substr) in cases {
        let err = parse_config_str(path, input).expect_err("invalid section input must fail");
        assert!(
            matches!(
                &err,
                ConfigError::Parse { path: p, line, message }
                    if p == path && *line == expected_line && message.contains(expected_substr)
            ),
            "unexpected error for `{input}`: {err:?}"
        );
    }
}

#[test]
fn rejects_key_and_value_parse_errors() {
    let path = Path::new("bad.toml");

    let cases: &[(&str, usize, &str)] = &[
        ("[project]\nmissing_equals", 2, "expected `key = \"value\"`"),
        ("[project]\nentry = main.js", 2, "double-quoted"),
        ("[project]\nentry = ", 2, "double-quoted"),
        (
            "[project]\nentry = \"unterminated",
            2,
            "unterminated string",
        ),
        ("[project]\nentry = \"bad\\", 2, "unterminated escape"),
        ("[project]\nentry = \"bad\\x\"", 2, "unsupported escape"),
        (
            "[project]\nentry = \"main.js\" extra",
            2,
            "unexpected trailing characters",
        ),
        (
            "[project]\nunknown = \"x\"",
            2,
            "unknown key `unknown` in [project]",
        ),
        (
            "[project]\nentry = \"a.js\"\n[build]\nunknown = \"x\"",
            4,
            "unknown key `unknown` in [build]",
        ),
        (
            "[project]\nname = \"a\"\nname = \"b\"\nentry = \"a.js\"",
            3,
            "duplicate key `name`",
        ),
        (
            "[project]\nentry = \"a.js\"\nentry = \"b.js\"",
            3,
            "duplicate key `entry`",
        ),
        (
            "[project]\nentry = \"a.js\"\n[build]\noutput-dir = \"a\"\noutput-dir = \"b\"",
            5,
            "duplicate key `output-dir`",
        ),
        (
            "[project]\nentry = \"a.js\"\n[build]\noutput-name = \"a\"\noutput-name = \"b\"",
            5,
            "duplicate key `output-name`",
        ),
        (
            "[project]\nentry = \"a.js\"\n[build]\noptimization = \"0\"\noptimization = \"2\"",
            5,
            "duplicate key `optimization`",
        ),
        (
            "[project]\nentry = \"a.js\"\n[build]\noptimization = \"3\"",
            4,
            "invalid `build.optimization` value `3`",
        ),
    ];

    for &(input, expected_line, expected_substr) in cases {
        let err = parse_config_str(path, input).expect_err("invalid key/value input must fail");
        assert!(
            matches!(
                &err,
                ConfigError::Parse { path: p, line, message }
                    if p == path && *line == expected_line && message.contains(expected_substr)
            ),
            "unexpected error for `{input}`: {err:?}"
        );
    }
}

#[test]
fn rejects_validation_errors() {
    let path = Path::new("invalid.toml");

    let cases: &[(&str, &str)] = &[
        ("", "missing required key `project.entry`"),
        (
            "[project]\nname = \"only-name\"",
            "missing required key `project.entry`",
        ),
        (
            "[project]\nentry = \"\"",
            "`project.entry` must not be empty",
        ),
        (
            "[project]\nentry = \"   \"",
            "`project.entry` must not be empty",
        ),
        (
            "[project]\nentry = \"main.js\"\n[build]\noutput-dir = \"\"",
            "`build.output-dir` must not be empty",
        ),
        (
            "[project]\nentry = \"main.js\"\n[build]\noutput-dir = \"  \"",
            "`build.output-dir` must not be empty",
        ),
        (
            "[project]\nentry = \"main.js\"\n[build]\noutput-name = \"\"",
            "`build.output-name` must not be empty",
        ),
        (
            "[project]\nentry = \"main.js\"\n[build]\noutput-name = \"   \"",
            "`build.output-name` must not be empty",
        ),
        (
            "[project]\nentry = \"main.js\"\n[build]\noutput-name = \"sub/bin\"",
            "must not contain `/` or `..`",
        ),
        (
            "[project]\nentry = \"main.js\"\n[build]\noutput-name = \"..\"",
            "must not contain `/` or `..`",
        ),
        (
            "[project]\nentry = \"main.js\"\n[build]\noutput-name = \"foo..bar\"",
            "must not contain `/` or `..`",
        ),
    ];

    for &(input, expected_substr) in cases {
        let err = parse_config_str(path, input).expect_err("invalid config must fail validation");
        assert!(
            matches!(
                &err,
                ConfigError::Validation { path: p, message }
                    if p == path && message.contains(expected_substr)
            ),
            "unexpected error for `{input}`: {err:?}"
        );
    }
}

#[test]
fn load_config_handles_explicit_and_implicit_discovery() {
    let root = TempDir::new("discover");
    let sub = root.path().join("nested");
    fs::create_dir_all(&sub).expect("create nested dir");

    // Implicit discovery returns Ok(None) when njc.toml is absent.
    let absent = load_config(None, root.path()).expect("absent implicit config must be Ok(None)");
    assert_eq!(absent, None);

    // Explicit missing file returns ConfigError::Io.
    let missing = load_config(Some(Path::new("missing.toml")), root.path())
        .expect_err("missing explicit config must fail");
    assert!(matches!(
        missing,
        ConfigError::Io { ref path, .. } if path == &root.path().join("missing.toml")
    ));

    // Write valid explicit config in nested directory.
    let nested_cfg_path = sub.join("custom.toml");
    fs::write(
        &nested_cfg_path,
        "[project]\nname = \"demo\"\nentry = \"index.js\"\n[build]\noutput-dir = \"bin\"\n",
    )
    .expect("write nested config");

    // Explicit relative path resolves against cwd, config_dir is nested/.
    let loaded_rel = load_config(Some(Path::new("nested/custom.toml")), root.path())
        .expect("load explicit relative config")
        .expect("explicit config must be Some");
    assert_eq!(loaded_rel.config_path, nested_cfg_path);
    assert_eq!(loaded_rel.config_dir, sub);
    assert_eq!(loaded_rel.resolve_entry(), sub.join("index.js"));
    assert_eq!(loaded_rel.resolve_output(), sub.join("bin/index"));

    // Explicit absolute path also works directly.
    let loaded_abs = load_config(Some(&nested_cfg_path), Path::new("/irrelevant"))
        .expect("load explicit absolute config")
        .expect("explicit absolute config must be Some");
    assert_eq!(loaded_abs, loaded_rel);

    // Explicit invalid config propagates parse error.
    let broken_path = root.path().join("broken.toml");
    fs::write(&broken_path, "[project]\nentry = unquoted\n").expect("write broken config");
    let broken_err = load_config(Some(Path::new("broken.toml")), root.path())
        .expect_err("broken explicit config must fail");
    assert!(matches!(
        broken_err,
        ConfigError::Parse { ref path, line: 2, .. } if path == &broken_path
    ));

    // Implicit njc.toml in cwd is discovered and loaded.
    let implicit_path = root.path().join(DEFAULT_CONFIG_FILENAME);
    fs::write(&implicit_path, "[project]\nentry = \"main.js\"\n").expect("write njc.toml");
    let loaded_implicit = load_config(None, root.path())
        .expect("load implicit njc.toml")
        .expect("implicit config must be Some");
    assert_eq!(loaded_implicit.config_path, implicit_path);
    assert_eq!(loaded_implicit.config_dir, root.path());
    assert_eq!(loaded_implicit.resolve_entry(), root.path().join("main.js"));

    // Implicit invalid njc.toml propagates validation error.
    fs::write(&implicit_path, "[project]\nentry = \"\"\n").expect("write invalid njc.toml");
    let invalid_implicit =
        load_config(None, root.path()).expect_err("invalid implicit njc.toml must fail");
    assert!(matches!(
        invalid_implicit,
        ConfigError::Validation { ref path, .. } if path == &implicit_path
    ));

    // Implicit non-NotFound I/O error (directory named njc.toml) returns ConfigError::Io.
    let dir_case = TempDir::new("dir-as-config");
    fs::create_dir_all(dir_case.path().join(DEFAULT_CONFIG_FILENAME))
        .expect("create directory named njc.toml");
    let dir_err =
        load_config(None, dir_case.path()).expect_err("directory named njc.toml must fail with Io");
    assert!(matches!(
        dir_err,
        ConfigError::Io { ref path, .. } if path == &dir_case.path().join(DEFAULT_CONFIG_FILENAME)
    ));
}

#[test]
fn config_error_display_and_type_traits_cover_all_variants() {
    let io_err = ConfigError::Io {
        path: PathBuf::from("a.toml"),
        message: "permission denied".to_owned(),
    };
    let parse_err = ConfigError::Parse {
        path: PathBuf::from("b.toml"),
        line: 7,
        message: "bad syntax".to_owned(),
    };
    let val_err = ConfigError::Validation {
        path: PathBuf::from("c.toml"),
        message: "missing entry".to_owned(),
    };

    assert_eq!(
        io_err.to_string(),
        "failed to read config `a.toml`: permission denied"
    );
    assert_eq!(
        parse_err.to_string(),
        "invalid config `b.toml` at line 7: bad syntax"
    );
    assert_eq!(
        val_err.to_string(),
        "invalid config `c.toml`: missing entry"
    );

    let as_dyn: &dyn StdError = &parse_err;
    assert!(as_dyn.source().is_none());

    // Exercise Clone, Debug, and PartialEq branches across variants and struct fields.
    assert_eq!(io_err.clone(), io_err);
    assert_eq!(parse_err.clone(), parse_err);
    assert_eq!(val_err.clone(), val_err);
    assert_ne!(io_err, parse_err);
    assert_ne!(
        io_err,
        ConfigError::Io {
            path: PathBuf::from("other.toml"),
            message: "permission denied".to_owned(),
        }
    );
    assert_ne!(
        io_err,
        ConfigError::Io {
            path: PathBuf::from("a.toml"),
            message: "other".to_owned(),
        }
    );
    assert_ne!(
        parse_err,
        ConfigError::Parse {
            path: PathBuf::from("other.toml"),
            line: 7,
            message: "bad syntax".to_owned(),
        }
    );
    assert_ne!(
        parse_err,
        ConfigError::Parse {
            path: PathBuf::from("b.toml"),
            line: 8,
            message: "bad syntax".to_owned(),
        }
    );
    assert_ne!(
        parse_err,
        ConfigError::Parse {
            path: PathBuf::from("b.toml"),
            line: 7,
            message: "other".to_owned(),
        }
    );
    assert_ne!(
        val_err,
        ConfigError::Validation {
            path: PathBuf::from("other.toml"),
            message: "missing entry".to_owned(),
        }
    );
    assert_ne!(
        val_err,
        ConfigError::Validation {
            path: PathBuf::from("c.toml"),
            message: "other".to_owned(),
        }
    );
    assert!(!format!("{io_err:?}").is_empty());

    let cfg = ProjectConfig {
        name: Some("demo".to_owned()),
        entry: PathBuf::from("main.js"),
        output_dir: PathBuf::from("out"),
        output_name: Some("app".to_owned()),
        opt_level: OptLevel::Debug,
    };
    assert_eq!(cfg.clone(), cfg);
    assert_ne!(
        cfg,
        ProjectConfig {
            name: None,
            ..cfg.clone()
        }
    );
    assert_ne!(
        cfg,
        ProjectConfig {
            entry: PathBuf::from("other.js"),
            ..cfg.clone()
        }
    );
    assert_ne!(
        cfg,
        ProjectConfig {
            output_dir: PathBuf::from("dist"),
            ..cfg.clone()
        }
    );
    assert_ne!(
        cfg,
        ProjectConfig {
            output_name: None,
            ..cfg.clone()
        }
    );
    assert_ne!(
        cfg,
        ProjectConfig {
            opt_level: OptLevel::Release,
            ..cfg.clone()
        }
    );
    assert!(!format!("{cfg:?}").is_empty());

    let loaded = LoadedConfig {
        config_path: PathBuf::from("/p/njc.toml"),
        config_dir: PathBuf::from("/p"),
        config: cfg.clone(),
    };
    assert_eq!(loaded.clone(), loaded);
    assert_ne!(
        loaded,
        LoadedConfig {
            config_path: PathBuf::from("/q/njc.toml"),
            ..loaded.clone()
        }
    );
    assert_ne!(
        loaded,
        LoadedConfig {
            config_dir: PathBuf::from("/q"),
            ..loaded.clone()
        }
    );
    assert_ne!(
        loaded,
        LoadedConfig {
            config: ProjectConfig { name: None, ..cfg },
            ..loaded.clone()
        }
    );
    assert!(!format!("{loaded:?}").is_empty());
}
