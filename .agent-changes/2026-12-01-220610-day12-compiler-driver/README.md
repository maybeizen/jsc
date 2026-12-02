# Day 12: Production Compiler Driver and Failure-Safe Artifact Publication (`njc-cli`)

## Summary

- Implemented the `clap`-free, zero-`unsafe` production compiler driver in `crates/cli/src/driver.rs`:
  - Public API types: `EmitKind` (`Executable`, `Ir`, `LlvmIr`, `Object`), `CompileRequest`, `CompileOutput`, and `DriverError` (`Display`, `Error::source`, and `exit_code()` mapping internal compiler errors—`DiagnosticCategory::InternalError`, `CodegenError::IrVerification`, and `CodegenError::ModuleVerification`—to exit code `3` and all other driver failures to `1`).
  - Runtime archive discovery (`discover_runtime_archive` and `discover_runtime_archive_from_env`) following the explicit override → `NJC_RUNTIME_ARCHIVE` (+ optional `NJC_PROFILER_ARCHIVE`) → executable sibling `libnjc_runtime.a` priority order without hardcoding build paths.
  - Front-to-IR source validation (`check_source`) running `SourceMap::read_path`, `njc_frontend::parse_and_validate`, `njc_semantics::analyze`, and verified `njc_lowering::lower_program`.
  - Failure-safe compilation and publication (`compile`) supporting `EmitKind::Ir`, `EmitKind::LlvmIr`, `EmitKind::Object`, and `EmitKind::Executable` across `OptLevel::Debug` and `OptLevel::Release` without double-optimizing LLVM modules:
    - Pre-compilation output-path validation rejecting missing required paths, empty paths, directories, and collisions (including canonicalized/symlinked paths) with `input_path` or `protected_paths` without deleting protected files.
    - Per-invocation RAII temporary build directory (`TempBuildDir`, PID + atomic sequence) and same-parent RAII staging files (`StagingFile`) committed via atomic `rename`, cleaning up uncommitted staging artifacts on failure.
    - Automatic stale output removal (`GOAL.md` §6) whenever compilation, linking, or publication fails after output-path validation.
- Added comprehensive unit tests in `crates/cli/tests/unit/driver.rs` covering `check_source`, runtime archive discovery, all four `EmitKind` outputs (including compiling and executing standalone Debug and Release ELF64 binaries), path collision protection, stale output removal, staging cleanup, `DriverError` formatting/exit codes, and internal helpers.

## Rationale

Separates compiler orchestration and failure-safe artifact publication (`crates/cli/src/driver.rs`) from CLI argument parsing (`clap`) and project configuration (`njc.toml`), fulfilling Week 2 Day 12 requirements (`GOAL.md` §§ 5, 6, 10, 16, 19.2, 21; `docs/research/week-02/day12-compiler-driver-and-cli.md`) with deterministic diagnostics, zero `unsafe` code, and 100% branch coverage.

## Affected files

- `crates/cli/src/driver.rs` (modified: implemented production compiler driver and failure-safe artifact publication)
- `crates/cli/tests/unit/driver.rs` (created: 8 unit tests covering all driver paths and error variants)
- `.agent-changes/2026-12-01-220610-day12-compiler-driver/README.md` (created: this change log)

## Verification

- `cargo fmt -p njc-cli --check`: passed (exit 0).
- `cargo clippy -p njc-cli --lib --tests --locked -- -D warnings`: passed with 0 warnings (exit 0).
- `cargo test -p njc-cli --lib driver::tests --locked`: 8 passed, 0 failed (exit 0).
- `cargo +nightly-2026-11-25 llvm-cov -p njc-cli --lib --branch --json --summary-only -- driver::tests`:
  - `crates/cli/src/driver.rs`:
    - Lines: `336/336` (**100.0%**)
    - Functions: `64/64` (**100.0%**)
    - Instantiations: `64/64` (**100.0%**)
    - Regions: `360/360` (**100.0%**)
    - Branches: `36/36` (**100.0%**)

## Outstanding issues

- CLI flag wiring (`main.rs` / `cli.rs`) and `njc.toml` parsing (`config.rs`) are owned by sibling agents and integrated separately.
