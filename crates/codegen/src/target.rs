//! LLVM x86-64 target initialization, configuration, and module target setup.

use std::sync::Once;

use inkwell::OptimizationLevel;
use inkwell::module::Module;
use inkwell::support::LLVMString;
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
    let mut parts = triple.split('-');
    let arch = parts.next();
    let vendor_or_os = parts.next();
    let os_or_env = parts.next();
    let env = parts.next();
    let extra = parts.next();
    let supported = match (arch, vendor_or_os, os_or_env, env, extra) {
        (Some("x86_64"), Some("linux"), Some("gnu" | "musl") | None, None, None) => true,
        (Some("x86_64"), Some(vendor), Some("linux"), Some("gnu" | "musl") | None, None) => {
            !vendor.is_empty() && !vendor.as_bytes().contains(&0)
        }
        _ => false,
    };
    if supported {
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

fn target_or_err(target: Result<Target, LLVMString>, triple: &str) -> Result<Target, CodegenError> {
    target.map_err(|err| target_lookup_error(triple, err.to_string()))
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
    target_or_err(Target::from_triple(&triple), &config.triple).and_then(|target| {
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
    })
}

/// Configures `module` with the target triple and data layout from `target_machine`.
pub fn configure_module(module: &Module<'_>, target_machine: &TargetMachine) {
    module.set_triple(&target_machine.get_triple());
    let target_data = target_machine.get_target_data();
    module.set_data_layout(&target_data.get_data_layout());
}

#[cfg(test)]
#[path = "../tests/unit/target.rs"]
mod tests;
