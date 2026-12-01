use inkwell::context::Context;

use super::*;

#[test]
fn opt_level_maps_to_expected_llvm_levels() {
    assert_eq!(OptLevel::Debug.llvm_level(), OptimizationLevel::None);
    assert_eq!(OptLevel::Release.llvm_level(), OptimizationLevel::Default);
}

#[test]
fn validate_linux_x86_64_triple_accepts_and_rejects_expected_triples() {
    for valid in [
        "x86_64-pc-linux-gnu",
        "x86_64-unknown-linux-musl",
        "x86_64-linux-gnu",
    ] {
        assert!(
            validate_linux_x86_64_triple(valid).is_ok(),
            "expected valid triple: {valid}"
        );
    }
    for invalid in [
        "",
        "aarch64-unknown-linux-gnu",
        "x86_64-apple-darwin",
        "x86_64-linux-windows-msvc",
        "x86_64-unknown-linux-gnux32",
        "x86_64bogus-unknown-linux-gnu",
        "x86_64--linux-gnu",
        "x86_64-vendor\0-linux-gnu",
        "wasm32-unknown-unknown",
    ] {
        let err = validate_linux_x86_64_triple(invalid)
            .expect_err("non-Linux x86-64 triple must be rejected");
        assert!(matches!(
            err,
            CodegenError::UnsupportedTargetTriple { ref triple } if triple == invalid
        ));
    }
}

#[test]
fn target_config_new_and_host_populate_baseline_fields() {
    let cfg =
        TargetConfig::new("x86_64-unknown-linux-gnu", OptLevel::Release).expect("valid triple");
    assert_eq!(cfg.triple, "x86_64-unknown-linux-gnu");
    assert_eq!(cfg.cpu, "x86-64");
    assert_eq!(cfg.features, "");
    assert_eq!(cfg.opt_level, OptLevel::Release);

    let host = TargetConfig::host_linux_x86_64(OptLevel::Debug).expect("host triple");
    assert!(host.triple.starts_with("x86_64"));
    assert!(host.triple.contains("linux"));
    assert_eq!(host.opt_level, OptLevel::Debug);
}

#[test]
fn create_target_machine_validates_struct_fields_and_configures_module() {
    let bypassed = TargetConfig {
        triple: "aarch64-unknown-linux-gnu".to_owned(),
        cpu: "generic".to_owned(),
        features: String::new(),
        opt_level: OptLevel::Debug,
    };
    let err = create_target_machine(&bypassed).expect_err(
        "create_target_machine must validate triple even if TargetConfig::new was bypassed",
    );
    assert!(matches!(
        err,
        CodegenError::UnsupportedTargetTriple { ref triple } if triple == "aarch64-unknown-linux-gnu"
    ));

    let host = TargetConfig::host_linux_x86_64(OptLevel::Debug).expect("host");
    let machine = create_target_machine(&host).expect("host TargetMachine");
    let context = Context::create();
    let module = context.create_module("target_unit");
    configure_module(&module, &machine);
    assert!(
        module
            .get_triple()
            .as_str()
            .to_string_lossy()
            .contains("x86_64")
    );
}

#[test]
fn target_lookup_and_machine_none_helpers_produce_structured_errors() {
    let lookup = target_lookup_error("x86_64-pc-linux-gnu", "missing target");
    assert!(matches!(
        lookup,
        CodegenError::TargetLookup { ref triple, ref message }
            if triple == "x86_64-pc-linux-gnu" && message == "missing target"
    ));

    let none_err = target_machine_or_err(None, "x86_64-pc-linux-gnu", "x86-64")
        .expect_err("None must produce TargetLookup");
    assert!(matches!(
        none_err,
        CodegenError::TargetLookup { ref triple, ref message }
            if triple == "x86_64-pc-linux-gnu" && message.contains("x86-64")
    ));

    init_x86_target_once();
    let bogus = "x86_64bogus-unknown-linux-gnu";
    let raw_lookup = Target::from_triple(&TargetTriple::create(bogus));
    let bogus_err = target_or_err(raw_lookup, bogus).expect_err("invalid LLVM target");
    assert!(matches!(
        bogus_err,
        CodegenError::TargetLookup { ref triple, .. } if triple == "x86_64bogus-unknown-linux-gnu"
    ));
}
