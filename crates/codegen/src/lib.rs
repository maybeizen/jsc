//! LLVM code generation, object emission, and ELF linking for NativeJS (`njc`).
//!
//! Configures the Linux x86-64 LLVM target machine, verifies and optimizes LLVM
//! modules without fast-math flags, emits PIC ELF64 relocatable object files,
//! and links standalone native executables via the system linker driver
//! (ADR 0003).

pub mod emit;
pub mod error;
pub mod linker;
pub mod lower;
pub mod target;

pub use emit::{
    compile_module_to_object, emit_object_bytes, emit_object_file, optimize_module,
    run_pass_pipeline, verify_module,
};
pub use error::CodegenError;
pub use linker::{LinkConfig, RuntimeArchive, link_executable, link_runtime_executable};
pub use lower::lower_ir_to_module;
pub use target::{
    OptLevel, TargetConfig, configure_module, create_target_machine, init_x86_target_once,
    validate_linux_x86_64_triple,
};
