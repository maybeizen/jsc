# Day 11 Native JS Execution & Differential Verification Tests

## Summary

Added end-to-end native JavaScript execution and differential verification integration tests in `crates/test-harness/tests/native_js_execution.rs` exercising the full compilation pipeline (`njc-frontend` -> `njc-semantics` -> `njc-lowering` -> `njc-codegen` -> system linker with `libnjc_runtime.a`) in both `OptLevel::Debug` (`dev` runtime profile) and `OptLevel::Release` (`release` runtime profile).

- **Week 2 target program (`"use strict";\nconsole.log(20 + 22);\n`):** Verifies NativeJS IR retains `add.f64` (`Instruction::NumberBinary { op: BinaryArithOp::Add, .. }`) without constant folding, links a standalone ELF64 x86-64 `ET_DYN` PIE binary (`DF_1_PIE`, `/lib64/ld-linux-x86-64.so.2`, zero LLVM/Node/JS-engine `DT_NEEDED`, static runtime symbols `njc_rt_init`, `njc_rt_console_log`, `njc_rt_abi_v1`, and `main`), deletes the entire build/archive workspace prior to execution, and executes in `EnvMode::Clean` with exact stdout `"42\n"`, empty stderr, and exit status `0`.
- **Differential numeric & host-output suite against pinned Node.js `v26.13.1` (`NodeOracle`):** Verifies exact stdout, empty stderr, and exit status `0` parity across 8 strict-mode JavaScript scripts covering precedence/remainder (`(1 + 2) * (10 - 4) / 3 % 5`), IEEE-754 addition (`0.1 + 0.2`), infinities and `NaN` (`1 / 0`, `(0 - 1) / 0`, `0 / 0`), negative zero formatting (`(0 - 1) * 0` -> `"0\n"`), ECMA-262 `Number::exponentiate` edge cases (`2 ** 10`, `(0 / 0) ** 0`, `1 ** (1 / 0)`, `(0 - 1) ** (1 / 0)`, also verifying `njc_rt_number_exp` linkage), scientific notation boundaries (`1e20`, `1e21`, `1e-6`, `1e-7`), and 0-arg / multi-arg / multi-statement `console.log` ordering.
- **Direct IR edge-case native execution test:** Hand-constructs an `IrProgram` containing `-0.0`, `f64::MIN_POSITIVE`, `5e-324`, `f64::MAX`, `f64::INFINITY`, `f64::NEG_INFINITY`, and `f64::NAN`, lowers via `lower_ir_to_module`, links, deletes the build/archive directory, inspects ELF invariants, and executes natively in `EnvMode::Clean`, asserting exact stdout `"0 2.2250738585072014e-308 5e-324 1.7976931348623157e+308 Infinity -Infinity NaN\n"`, empty stderr, and exit status `0`.
- **Coverage instrumentation compatibility:** Mirrors `native_runtime_abi.rs` for `cfg!(coverage)` / `cfg!(coverage_nightly)` archive builds (`libprofiler_builtins-*.rlib`) and `LLVM_PROFILE_FILE` subprocess profile export to `debug/njc-native-coverage`.

## Rationale

Provides independent end-to-end verification of the Week 2 Day 11 LLVM lowering and native runtime implementation against real ELF64 native execution in a clean environment and against the pinned Node.js `v26.13.1` differential oracle.

## Affected files

- Created: `crates/test-harness/tests/native_js_execution.rs`
- Created: `.agent-changes/2026-12-01-193100-day11-native-execution-tests/README.md`

## Verification

All commands ran on Linux x86-64 with pinned Node.js `v26.13.1`:

- `cargo test -p njc-test-harness --test native_js_execution --locked`: **PASS** (`2 passed; 0 failed` — `debug_native_js_execution_and_differential_suite`, `release_native_js_execution_and_differential_suite` in 1.52s).
- `cargo test -p njc-test-harness --test native_js_execution --release --locked`: **PASS** (`2 passed; 0 failed` in 1.51s).
- `cargo clippy -p njc-test-harness --all-targets --locked -- -D warnings`: **PASS** (0 warnings).
- `cargo fmt --all --check`: **PASS** (0 diffs).

## Outstanding issues

None.
