# Week 2 Day 11 Research: LLVM Lowering from `njc-ir` & Minimal Runtime Operations (`njc-runtime`)

Recorded 2026-12-01. Supports `GOAL.md` §§ 7.1, 8.1, 8.3, 9, 19.2, 21, [`docs/runtime-abi.md`](../../runtime-abi.md), [`ADR 0002`](../../adr/0002-strict-script-scope-and-conformance.md), [`ADR 0003`](../../adr/0003-llvm-backend-and-elf-linking.md), [`ADR 0004`](../../adr/0004-value-representation-and-abi.md), [`ADR 0005`](../../adr/0005-explicit-completion-propagation.md), and [`day10-semantics-and-ir.md`](./day10-semantics-and-ir.md).

## Pinned Toolchain & Normative References

- **Normative specification:** ECMA-262, 17th Edition (ECMAScript 2026) — §§ 6.1.6.1.3 (`Number::exponentiate`), 6.1.6.1.15 (`Number::remainder`), 6.1.6.1.20 (`Number::toString`).
- **Rust toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)` (edition 2024).
- **LLVM / Clang / Inkwell:** `clang version 23.1.5`, `inkwell 0.11.0` (`llvm23-1-prefer-dynamic`, `target-x86`).
- **Differential oracle:** Node.js `v26.13.1` (`crates/test-harness/src/oracle.rs`).

---

## 1. Inkwell `0.11.0` / LLVM `23.1` Floating-Point Lowering

### 1.1 Materializing `f64` Constants (`-0.0`, `NaN` Payloads, `±Infinity`, Subnormals)

- **API pitfall in `inkwell 0.11.0`:** `IntValue::const_bit_cast(self, int_type: IntType) -> IntValue<'ctx>` (`src/values/int_value.rs:297`) only accepts `IntType`, not `FloatType`.
- **Bit-exact alternative:** `builder.build_bit_cast(i64_type.const_int(value.to_bits(), false), f64_type, "")?.into_float_value()` invokes `LLVMBuildBitCast`, which LLVM's `IRBuilder` constant-folds directly to a bit-exact `ConstantFP` without passing a float across C FFI.

### 1.2 Strict IEEE-754 Binary Arithmetic (`+`, `-`, `*`, `/`, `%`)

| `BinaryArithOp` | Inkwell Builder Call | Emitted LLVM IR | x86-64 Baseline Lowering |
|---|---|---|---|
| `Add` | `build_float_add` | `fadd double` | `addsd` |
| `Sub` | `build_float_sub` | `fsub double` | `subsd` |
| `Mul` | `build_float_mul` | `fmul double` | `mulsd` |
| `Div` | `build_float_div` | `fdiv double` | `divsd` |
| `Rem` | `build_float_rem` | `frem double` | `call fmod@PLT` (`libm.so.6`) |

- Zero fast-math flags (`fast`, `nnan`, `ninf`, `nsz`, `reassoc`, `arcp`, `contract`, `afn`) and no FP contraction on baseline `"x86-64"` SSE2.
- `frem double` lowers to glibc `fmod`, matching ECMA-262 §6.1.6.1.15 (`Number::remainder`).

### 1.3 Why `BinaryArithOp::Exp` (`**`) Requires `njc_rt_number_exp`

Per ECMA-262 §6.1.6.1.3, `1 ** NaN === NaN` and `±1 ** ±Infinity === NaN` (whereas C99/libm `pow` returns `1.0`), while `NaN ** ±0 === 1`. Therefore `BinaryArithOp::Exp` lowers to `njc_rt_number_exp(base: f64, exp: f64) -> f64` (pure, non-panicking, direct `xmm0` return).

---

## 2. ECMAScript `Number::toString` vs Host `console.log` Formatting

- `crates/test-harness/src/oracle.rs` (`VM_SCRIPT_WRAPPER`) defines the differential oracle's `console.log` via `args.map((v) => String(v)).join(' ') + '\n'`.
- `njc_rt_console_log` formats every `Number` using exact ECMA-262 §6.1.6.1.20 `Number::toString(x, 10)` (so `-0` formats as `"0"`, `Infinity` as `"Infinity"`, `-Infinity` as `"-Infinity"`, `NaN` as `"NaN"`, `1e21` as `"1e+21"`, `1e-7` as `"1e-7"`, `1e-6` as `"0.000001"`).
- Implemented with zero external crates by converting Rust's shortest-round-trip `format!("{abs:e}")` into ECMA-262 §6.1.6.1.20's four decimal/scientific cases.

---

## 3. Runtime ABI, LLVM Lowering & Completion Propagation

| Constant | Symbol Name | Rust FFI Type | LLVM IR Declaration |
|---|---|---|---|
| `RUNTIME_INIT_SYMBOL` | `njc_rt_init` | `extern "C" fn(u32) -> CompletionStatus` | `declare i32 @njc_rt_init(i32) nounwind` |
| `RUNTIME_CONSOLE_LOG_SYMBOL` | `njc_rt_console_log` | `unsafe extern "C" fn(*const JsValue, usize) -> CompletionStatus` | `declare i32 @njc_rt_console_log(ptr, i64) nounwind` |
| `RUNTIME_NUMBER_EXP_SYMBOL` | `njc_rt_number_exp` | `extern "C" fn(f64, f64) -> f64` | `declare double @njc_rt_number_exp(double, double) nounwind` |

- `njc_rt_console_log` is wrapped in `catch_runtime_panic`, handles `count == 0` without dereferencing `args`, returns `COMPLETION_FATAL_INTERNAL` (3) on null `args` with `count > 0` or stdout write/flush I/O error, and returns `COMPLETION_FATAL_UNSUPPORTED` (2) for tags other than `TAG_NUMBER` and `TAG_UNDEFINED` before writing any bytes.
- Generated `main() -> i32` calls `njc_rt_init(RUNTIME_ABI_VERSION)` and checks `!= COMPLETION_NORMAL` after every fallible runtime call, returning non-zero status directly as the process exit code.
