//! LLVM x86-64 target initialization, configuration, and module target setup.

use std::sync::Once;

use inkwell::OptimizationLevel;
use inkwell::module::Module;
use inkwell::targets::{
    CodeModel, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple,
};

use crate::CodegenError;

static INIT_X86_TARGET: Once = Once::new();

/// Code generation optimization profile (ADR 0003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptLevel {
    /// Unoptimized debug profile (`OptimizationLevel::None`, no IR passes).
    Debug,
    /// Optimized release profile (`OptimizationLevel::Default` and `default<O2>`).
    Release,
}

impl OptLevel {
    /// Converts this profile to the corresponding Inkwell [`OptimizationLevel`].
    pub fn llvm_level(self) -> OptimizationLevel {
        match self {
            Self::Debug => OptimizationLevel::None,
            Self::Release => OptimizationLevel::Default,
        }
    }
}

/// Configuration for constructing a Linux x86-64 LLVM [`TargetMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetConfig {
    /// Target triple string (for example, `"x86_64-pc-linux-gnu"`).
    pub triple: String,
    /// Target CPU name (baseline `"x86-64"`).
    pub cpu: String,
    /// Target feature string (empty for portable x86-64-v1 SSE2 baseline).
    pub features: String,
    /// Optimization profile for LLVM target codegen and IR passes.
    pub opt_level: OptLevel,
}

/// Initializes LLVM's x86 target backend exactly once per process.
pub fn init_x86_target_once() {
    INIT_X86_TARGET.call_once(|| {
        Target::initialize_x86(&InitializationConfig::default());
    });
}

/// Validates that `triple` refers to a supported Linux x86-64 target.
pub fn validate_linux_x86_64_triple(triple: &str) -> Result<(), CodegenError> {
    if triple.starts_with("x86_64") && triple.contains("linux") {
        Ok(())
    } else {
        Err(CodegenError::UnsupportedTargetTriple {
            triple: triple.to_owned(),
        })
    }
}

impl TargetConfig {
    /// Creates a [`TargetConfig`] using LLVM's default host triple, validated as Linux x86-64.
    pub fn host_linux_x86_64(opt_level: OptLevel) -> Result<Self, CodegenError> {
        init_x86_target_once();
        let triple = TargetMachine::get_default_triple()
            .as_str()
            .to_string_lossy()
            .into_owned();
        Self::new(triple, opt_level)
    }

    /// Creates a [`TargetConfig`] for an explicit target triple, validated as Linux x86-64.
    pub fn new(triple: impl Into<String>, opt_level: OptLevel) -> Result<Self, CodegenError> {
        let triple = triple.into();
        validate_linux_x86_64_triple(&triple)?;
        Ok(Self {
            triple,
            cpu: "x86-64".to_owned(),
            features: String::new(),
            opt_level,
        })
    }
}

fn target_lookup_error(triple: &str, message: impl Into<String>) -> CodegenError {
    CodegenError::TargetLookup {
        triple: triple.to_owned(),
        message: message.into(),
    }
}

fn target_machine_or_err(
    machine: Option<TargetMachine>,
    triple: &str,
    cpu: &str,
) -> Result<TargetMachine, CodegenError> {
    machine.ok_or_else(|| {
        target_lookup_error(
            triple,
            format!("LLVM failed to construct PIC TargetMachine for cpu `{cpu}`"),
        )
    })
}

/// Constructs a PIC LLVM [`TargetMachine`] for the given [`TargetConfig`].
pub fn create_target_machine(config: &TargetConfig) -> Result<TargetMachine, CodegenError> {
    validate_linux_x86_64_triple(&config.triple)?;
    init_x86_target_once();
    let triple = TargetTriple::create(&config.triple);
    let target = Target::from_triple(&triple)
        .map_err(|err| target_lookup_error(&config.triple, err.to_string()))?;
    target_machine_or_err(
        target.create_target_machine(
            &triple,
            &config.cpu,
            &config.features,
            config.opt_level.llvm_level(),
            RelocMode::PIC,
            CodeModel::Default,
        ),
        &config.triple,
        &config.cpu,
    )
}

/// Configures `module` with the target triple and data layout from `target_machine`.
pub fn configure_module(module: &Module<'_>, target_machine: &TargetMachine) {
    module.set_triple(&target_machine.get_triple());
    let target_data = target_machine.get_target_data();
    module.set_data_layout(&target_data.get_data_layout());
}

#[cfg(test)]
mod tests {
    use inkwell::context::Context;

    use super::*;

    #[test]
    fn opt_level_maps_to_expected_llvm_levels() {
        assert_eq!(OptLevel::Debug.llvm_level(), OptimizationLevel::None);
        assert_eq!(OptLevel::Release.llvm_level(), OptimizationLevel::Default);
    }

    #[test]
    fn validate_linux_x86_64_triple_accepts_and_rejects_expected_triples() {
        for valid in ["x86_64-pc-linux-gnu", "x86_64-unknown-linux-musl"] {
            assert!(
                validate_linux_x86_64_triple(valid).is_ok(),
                "expected valid triple: {valid}"
            );
        }
        for invalid in [
            "",
            "aarch64-unknown-linux-gnu",
            "x86_64-apple-darwin",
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
            .err()
            .expect("None must produce TargetLookup");
        assert!(matches!(
            none_err,
            CodegenError::TargetLookup { ref triple, ref message }
                if triple == "x86_64-pc-linux-gnu" && message.contains("x86-64")
        ));

        let bogus = TargetConfig {
            triple: "x86_64bogus-unknown-linux-gnu".to_owned(),
            cpu: "x86-64".to_owned(),
            features: String::new(),
            opt_level: OptLevel::Debug,
        };
        let bogus_err = create_target_machine(&bogus)
            .err()
            .expect("bogus x86_64*linux triple must fail LLVM target lookup");
        assert!(matches!(
            bogus_err,
            CodegenError::TargetLookup { ref triple, .. } if triple == "x86_64bogus-unknown-linux-gnu"
        ));
    }
}
