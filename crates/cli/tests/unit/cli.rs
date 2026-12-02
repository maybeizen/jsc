use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn make_temp_dir(label: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("njc-cli-unit-{label}-{}-{n}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn help_version_no_args_and_unknown_flag_return_expected_codes() {
    let cwd = Path::new(".");

    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(run_with_io(["njc"], cwd, &mut out, &mut err), EXIT_OK);
    assert!(out.is_empty());
    assert!(err.is_empty());

    out.clear();
    err.clear();
    assert_eq!(
        run_with_io(["njc", "--version"], cwd, &mut out, &mut err),
        EXIT_OK
    );
    assert!(String::from_utf8(out.clone()).unwrap().starts_with("njc "));
    assert!(err.is_empty());

    out.clear();
    err.clear();
    assert_eq!(
        run_with_io(["njc", "--unknown"], cwd, &mut out, &mut err),
        EXIT_USAGE
    );
    assert!(out.is_empty());
    assert!(String::from_utf8(err).unwrap().contains("--unknown"));
}

#[test]
fn check_command_handles_explicit_config_implicit_config_missing_input_and_errors() {
    let dir = make_temp_dir("check");
    let js = dir.join("main.js");
    fs::write(&js, "\"use strict\";\nconsole.log(20 + 22);\n").unwrap();

    // Missing input and no njc.toml -> EXIT_USAGE.
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        run_with_io(["njc", "check"], &dir, &mut out, &mut err),
        EXIT_USAGE
    );
    assert!(
        String::from_utf8(err.clone())
            .unwrap()
            .contains("missing input")
    );

    // Explicit valid input -> EXIT_OK.
    err.clear();
    assert_eq!(
        run_with_io(["njc", "check", "main.js"], &dir, &mut out, &mut err),
        EXIT_OK
    );
    assert!(err.is_empty());

    // Explicit missing config -> EXIT_USAGE.
    err.clear();
    assert_eq!(
        run_with_io(
            ["njc", "check", "--config", "missing.toml"],
            &dir,
            &mut out,
            &mut err
        ),
        EXIT_USAGE
    );
    assert!(!err.is_empty());

    // Implicit njc.toml -> EXIT_OK.
    fs::write(dir.join("njc.toml"), "[project]\nentry = \"main.js\"\n").unwrap();
    err.clear();
    assert_eq!(
        run_with_io(["njc", "check"], &dir, &mut out, &mut err),
        EXIT_OK
    );
    assert!(err.is_empty());

    // Semantic/syntax error -> exit 1.
    let bad = dir.join("bad.js");
    fs::write(&bad, "console.log(42);\n").unwrap();
    err.clear();
    assert_eq!(
        run_with_io(["njc", "check", "bad.js"], &dir, &mut out, &mut err),
        1
    );
    assert!(String::from_utf8(err).unwrap().contains("NJC-0200"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn build_command_emits_ir_llvm_ir_obj_and_handles_config_and_usage_errors() {
    let dir = make_temp_dir("build");
    let js = dir.join("main.js");
    fs::write(&js, "\"use strict\";\nconsole.log(20 + 22);\n").unwrap();

    let mut out = Vec::new();
    let mut err = Vec::new();

    // Missing input with no config -> EXIT_USAGE.
    assert_eq!(
        run_with_io(["njc", "build"], &dir, &mut out, &mut err),
        EXIT_USAGE
    );

    // Invalid config -> EXIT_USAGE.
    err.clear();
    assert_eq!(
        run_with_io(
            ["njc", "build", "--config", "nope.toml"],
            &dir,
            &mut out,
            &mut err
        ),
        EXIT_USAGE
    );

    // --profiler-archive without --runtime-archive -> EXIT_USAGE.
    err.clear();
    assert_eq!(
        run_with_io(
            ["njc", "build", "main.js", "--profiler-archive", "p.a"],
            &dir,
            &mut out,
            &mut err
        ),
        EXIT_USAGE
    );
    assert!(
        String::from_utf8(err.clone())
            .unwrap()
            .contains("--runtime-archive")
    );

    // --emit ir to stdout.
    out.clear();
    err.clear();
    assert_eq!(
        run_with_io(
            ["njc", "build", "main.js", "--emit", "ir"],
            &dir,
            &mut out,
            &mut err
        ),
        EXIT_OK
    );
    assert!(String::from_utf8(out.clone()).unwrap().contains("add.f64"));
    assert!(err.is_empty());

    // --emit llvm-ir --release to stdout.
    out.clear();
    err.clear();
    assert_eq!(
        run_with_io(
            ["njc", "build", "main.js", "--emit", "llvm-ir", "--release"],
            &dir,
            &mut out,
            &mut err
        ),
        EXIT_OK
    );
    assert!(
        String::from_utf8(out.clone())
            .unwrap()
            .contains("@njc_rt_console_log")
    );

    // --emit obj without -o derives default `main.o` in cwd.
    out.clear();
    err.clear();
    assert_eq!(
        run_with_io(
            ["njc", "build", "main.js", "--emit", "obj"],
            &dir,
            &mut out,
            &mut err
        ),
        EXIT_OK
    );
    assert!(dir.join("main.o").is_file());

    // With njc.toml: --emit obj uses config output with `.o` extension, and --emit exe
    // with bogus --runtime-archive + --profiler-archive exercises override and driver error path.
    fs::write(
        dir.join("njc.toml"),
        "[project]\nname = \"demo\"\nentry = \"main.js\"\n[build]\noutput-dir = \"out\"\noutput-name = \"app\"\noptimization = \"2\"\n",
    )
    .unwrap();

    out.clear();
    err.clear();
    assert_eq!(
        run_with_io(["njc", "build", "--emit", "obj"], &dir, &mut out, &mut err),
        EXIT_OK
    );
    assert!(dir.join("out/app.o").is_file());

    // Explicit -o and absolute path resolution.
    let abs_out = dir.join("abs.o");
    out.clear();
    err.clear();
    assert_eq!(
        run_with_io(
            [
                "njc",
                "build",
                js.to_str().unwrap(),
                "--emit",
                "obj",
                "-o",
                abs_out.to_str().unwrap(),
            ],
            &dir,
            &mut out,
            &mut err
        ),
        EXIT_OK
    );
    assert!(abs_out.is_file());

    // Explicit --runtime-archive + --profiler-archive (invalid archive -> exit 1).
    let fake_rt = dir.join("fake_rt.a");
    let fake_prof = dir.join("fake_prof.a");
    fs::write(&fake_rt, b"not an archive").unwrap();
    fs::write(&fake_prof, b"not an archive").unwrap();

    err.clear();
    assert_eq!(
        run_with_io(
            [
                "njc",
                "build",
                "--runtime-archive",
                "fake_rt.a",
                "--profiler-archive",
                "fake_prof.a",
            ],
            &dir,
            &mut out,
            &mut err
        ),
        1
    );
    assert!(!err.is_empty());

    // Single --runtime-archive without profiler (no config -> default output from input stem).
    fs::remove_file(dir.join("njc.toml")).unwrap();
    err.clear();
    assert_eq!(
        run_with_io(
            ["njc", "build", "main.js", "--runtime-archive", "fake_rt.a"],
            &dir,
            &mut out,
            &mut err
        ),
        1
    );
    assert!(!err.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn default_output_from_input_and_cwd_fallback_work() {
    assert_eq!(
        default_output_from_input(Path::new("/tmp"), Path::new("/"), None),
        PathBuf::from("/tmp/a.out")
    );
    assert_eq!(
        resolve_cwd(Ok(PathBuf::from("/work"))),
        PathBuf::from("/work")
    );
    assert_eq!(
        resolve_cwd(Err(io::Error::other("no cwd"))),
        PathBuf::from(".")
    );
}
