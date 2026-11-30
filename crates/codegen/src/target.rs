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

/// Constructs a PIC LLVM [`TargetMachine`] for the given [`TargetConfig`].
pub fn create_target_machine(config: &TargetConfig) -> Result<TargetMachine, CodegenError> {
    init_x86_target_once();
    let triple = TargetTriple::create(&config.triple);
    let target = Target::from_triple(&triple).map_err(|err| CodegenError::TargetLookup {
        triple: config.triple.clone(),
        message: err.to_string(),
    })?;
    Ok(target
        .create_target_machine(
            &triple,
            &config.cpu,
            &config.features,
            config.opt_level.llvm_level(),
            RelocMode::PIC,
            CodeModel::Default,
        )
        .expect("initialized LLVM target should construct a PIC TargetMachine"))
}

/// Configures `module` with the target triple and data layout from `target_machine`.
pub fn configure_module(module: &Module<'_>, target_machine: &TargetMachine) {
    module.set_triple(&target_machine.get_triple());
    let target_data = target_machine.get_target_data();
    module.set_data_layout(&target_data.get_data_layout());
}
