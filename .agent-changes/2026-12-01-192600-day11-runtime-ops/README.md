# Week 2 Day 11: Minimal Production Runtime Operations (`njc-runtime`)

## Summary

Implemented the minimal Week 2 production runtime operations in `crates/runtime/` with zero external dependencies:

- **`crates/runtime/src/number.rs`**:
  - `format_ecmascript_number(value: f64) -> String` implementing exact ECMA-262 §6.1.6.1.20 (`Number::toString(value, 10)`) using Rust's shortest-round-trip `format!("{value:e}")` and ECMA-262's four decimal/scientific formatting rules.
  - `#[unsafe(no_mangle)] pub extern "C" fn njc_rt_number_exp(base: f64, exp: f64) -> f64` implementing exact ECMA-262 §6.1.6.1.3 (`Number::exponentiate`), handling `exp == 0.0`, `NaN`, and `|base| == 1 && exp.is_infinite()`.
- **`crates/runtime/src/console.rs`**:
  - `write_console_log<W: Write>(args: &[JsValue], writer: &mut W) -> CompletionStatus` with atomic line formatting for `TAG_NUMBER` and `TAG_UNDEFINED`, returning `COMPLETION_FATAL_UNSUPPORTED` (2) before writing any bytes on unsupported tags, and `COMPLETION_FATAL_INTERNAL` (3) on write/flush I/O errors.
  - `#[unsafe(no_mangle)] pub unsafe extern "C" fn njc_rt_console_log(args: *const JsValue, count: usize) -> CompletionStatus` wrapped in `catch_runtime_panic`, handling `count == 0` without dereferencing `args`, rejecting null `args` with `count > 0` (`COMPLETION_FATAL_INTERNAL`), and reading valid argument slices via a documented `unsafe` `std::slice::from_raw_parts` call.
- **`crates/runtime/src/lib.rs`**:
  - Exported `console` and `number` modules and re-exported `format_ecmascript_number`, `njc_rt_number_exp`, `write_console_log`, and `njc_rt_console_log`.
- **`crates/runtime/tests/unit/number.rs` & `crates/runtime/tests/unit/console.rs`**:
  - Added comprehensive unit tests covering all ECMA-262 formatting and exponentiation edge cases, `console.log` formatting, unsupported tags, writer/flush failures, and C ABI entry-point contracts.

## Rationale

NativeJS's Week 2 LLVM backend lowers `**` to `njc_rt_number_exp` (since C99/libm `pow` diverges from ECMA-262 §6.1.6.1.3 on `1 ** NaN` and `±1 ** ±Infinity`) and host `console.log` calls to `njc_rt_console_log` with exact ECMA-262 §6.1.6.1.20 `Number::toString` formatting to match the Node.js differential oracle (`crates/test-harness/src/oracle.rs`).

## Affected Files

- Created:
  - `crates/runtime/src/number.rs`
  - `crates/runtime/src/console.rs`
  - `crates/runtime/tests/unit/number.rs`
  - `crates/runtime/tests/unit/console.rs`
  - `.agent-changes/2026-12-01-192600-day11-runtime-ops/README.md`
- Modified:
  - `crates/runtime/src/lib.rs`

## Verification

- `cargo test -p njc-runtime -p njc-runtime-abi --locked`: **PASS** (`njc-runtime`: 9 passed, 0 failed; `njc-runtime-abi`: 3 passed, 0 failed; doc-tests: 0 failed).
- `cargo clippy -p njc-runtime -p njc-runtime-abi --all-targets --locked -- -D warnings`: **PASS** (0 warnings, 0 errors).
- `cargo fmt -p njc-runtime -p njc-runtime-abi --check`: **PASS** (note: `cargo fmt --all --check` failed solely because another concurrent agent had not yet created `crates/codegen/src/lower.rs`).
- `cargo +nightly-2026-11-25 llvm-cov -p njc-runtime --lib --branch --json --summary-only`: **PASS — 100% coverage across all metrics**:
  - `crates/runtime/src/console.rs`: lines 45/45 (100%), functions 5/5 (100%), regions 47/47 (100%), branches 6/6 (100%)
  - `crates/runtime/src/lib.rs`: lines 23/23 (100%), functions 4/4 (100%), regions 20/20 (100%), branches 2/2 (100%)
  - `crates/runtime/src/number.rs`: lines 48/48 (100%), functions 2/2 (100%), regions 61/61 (100%), branches 32/32 (100%)
  - **Total (`njc-runtime`)**: lines 116/116 (100%), functions 11/11 (100%), regions 128/128 (100%), branches 40/40 (100%).

## Outstanding Issues

- None in `crates/runtime/`. Workspace-wide `cargo fmt --all --check` should be re-run after concurrent Week 2 Day 11 codegen edits settle.
