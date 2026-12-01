# ADR 0004: Value Representation and C-Compatible ABI

- **Status:** Provisionally Accepted (Day 8 ABI verification passed, maintainer confirmation pending)
- **Date:** 2026-11-30
- **Owner:** runtime-abi owner (single owner per GOAL.md §14, §19.3)

## Context

`GOAL.md` §4, §7.1, §8.1, and §17.2 require a fixed-layout, versioned,
C-compatible value representation and ABI boundary between LLVM-generated
native code and the Rust runtime on Linux x86-64 (System V AMD64 ABI). Rust
enums, `String`, `Vec`, and trait objects must never cross this boundary;
IEEE-754 binary64 bit semantics (including `NaN`, `±Infinity`, and `-0.0`) must
be preserved; and NaN-boxing is explicitly deferred until profiling justifies
it.

Research and SysV AMD64 ABI analysis are recorded in
[`docs/research/week-01/runtime-abi-gc-async.md`](../research/week-01/runtime-abi-gc-async.md).

## Alternatives

1. **`#[repr(C)] struct JsValue { tag: u64, payload: u64 }` (chosen).**
   16 bytes, 8-byte aligned, zero padding bytes. Each field is one 8-byte
   eightbyte under SysV AMD64 §3.2.3, so both `rustc` and Inkwell lower
   `JsValue` identically: `{ i64, i64 }` in `rax:rdx` for by-value returns and
   two `i64` GP registers for by-value arguments.
2. **`#[repr(C)] struct JsValue { tag: u32, _pad: u32, payload: u64 }`.**
   Also 16 bytes, 8-byte aligned, and also classified as `{ INTEGER, INTEGER }`
   by SysV AMD64. However, `rustc` packs `tag` and `_pad` into a single `i64`
   eightbyte in LLVM IR, whereas emitting `{ i32, i32, i64 }` directly from
   Inkwell causes LLVM's x86-64 backend to pass three scalar registers instead
   of two—an ABI mismatch hazard unless codegen manually replicates Clang/rustc
   struct coercion. Rejected for unnecessary fragility.
3. **NaN-boxing (8 bytes).** Halves stack/heap value footprint, but adds bit-
   masking complexity, 48-bit canonical-address assumptions, and NaN
   canonicalization overhead before a working compiler exists. Explicitly
   deferred by `GOAL.md` §8.1 until profiling justifies it.
4. **Rust `#[repr(C, u64)] enum JsValue`.** Risks subtle Rust-specific enum
   niche/layout assumptions across FFI and violates `GOAL.md` §8.1 ("Do not
   expose Rust enum... layouts across the generated-code boundary"). Rejected.

## Decision

1. **Single authoritative source:** `crates/runtime-abi` defines all ABI types,
   tag constants, and `RUNTIME_ABI_VERSION`. Both `codegen` and `runtime` depend
   on `runtime-abi`.

2. **ABI versioning:**
   ```rust
   pub const RUNTIME_ABI_VERSION: u32 = 1;
   ```
   Generated entry points call `njc_rt_init(RUNTIME_ABI_VERSION)` at startup; a
   mismatch terminates immediately with a diagnostic error (exit code `3`, see
   `ADR-0005`).

3. **`JsValue` layout:**
   ```rust
   #[repr(C)]
   #[derive(Copy, Clone, Debug, PartialEq, Eq)]
   pub struct JsValue {
       pub tag: u64,
       pub payload: u64,
   }
   ```
   - `size_of::<JsValue>() == 16`, `align_of::<JsValue>() == 8`.
   - `offset_of!(JsValue, tag) == 0`, `offset_of!(JsValue, payload) == 8`.
   - In LLVM IR, represented as `%JsValue = type { i64, i64 }`.

4. **Tag values and payload encoding:**

   | Constant | Value | Payload encoding | GC-traced? |
   |---|---:|---|---|
   | `TAG_UNDEFINED` | `0` | `0` (must be zero) | No |
   | `TAG_NULL` | `1` | `0` (must be zero) | No |
   | `TAG_BOOLEAN` | `2` | `0` (`false`) or `1` (`true`) | No |
   | `TAG_NUMBER` | `3` | `f64::to_bits(n)` (IEEE-754 binary64) | No |
   | `TAG_HEAP_OBJECT` | `4` | Non-null, 8-byte-aligned `*mut HeapObjectHeader as u64` | Yes |
   | `TAG_EMPTY` | `5` | `0` (internal sentinel: TDZ uninitialized / array hole) | No |

   - Choosing `TAG_UNDEFINED == 0` guarantees that zero-initialized memory
     (shadow-stack slots, local slots, heap slots) is a valid non-heap
     `undefined` value and never resembles a heap pointer.
   - All managed heap types (String, Object, Array, Function, EnvFrame, Promise,
     PromiseReaction, AsyncFrame) use `TAG_HEAP_OBJECT` and are distinguished by
     `HeapObjectHeader.kind` (`ADR-0006`).
   - `TAG_EMPTY` is internal to the runtime and generated code; it must never
     escape to observable JS values.
   - `TAG_NUMBER` preserves exact IEEE-754 binary64 bit patterns (`-0.0`,
     `±Infinity`, `NaN`). LLVM codegen must never emit fast-math flags (`fast`,
     `nnan`, `ninf`, `nsz`, `reassoc`) on JS `Number` operations.
   - **Raw NaN bit preservation (no canonicalization):** `JsValue` preserves raw
     IEEE-754 `NaN` bit patterns as-is without canonicalizing to a single quiet
     `NaN` bit pattern. Because `JsValue` uses a separate `tag: u64` field rather
     than NaN-boxing, arbitrary `NaN` payloads in `payload: u64` never collide
     with pointers or other tags. ECMAScript-observable operations that inspect
     or format numbers (`ToString(NaN)` -> `"NaN"`, `===`, `SameValue` /
     `Object.is`, `Number.isNaN`) must still normalize/treat all `NaN` bit
     patterns identically per ECMAScript §6.1.6.1.
   - **Derived `PartialEq`/`Eq` semantics:** The derived `PartialEq`/`Eq` on
     `JsValue` compares raw `(tag, payload)` bits for Rust-side ABI tests and
     must **never** be used as JavaScript `===` (where `NaN !== NaN`, `-0 === +0`,
     and distinct NaN bit patterns are indistinguishable).

5. **FFI boundary rules:**
   - Only `#[repr(C)]` structs, primitive scalars (`u8`, `u32`, `u64`, `f64`,
     `usize`), and raw pointers (`*const T`, `*mut T`) cross `extern "C"`.
   - Opaque runtime state is passed as `*mut RuntimeContext` (first parameter,
     `rdi`).
   - `JsValue` may be passed by value (`{ i64, i64 }` in two GP registers) for
     small fixed-arity runtime helpers (`≤2` by-value `JsValue` parameters after
     `ctx`) and returned in `rax:rdx` for infallible helpers. Fallible
     operations and uniform dynamic JS calls follow `ADR-0005` and `ADR-0006`
     (pointer-based `this_val`, `argv`, and `out`).

## Consequences

- **Positive:** Identical LLVM IR lowering between `rustc` and Inkwell on Linux
  x86-64; zero padding bytes; trivial single-branch GC pointer test
  (`tag == TAG_HEAP_OBJECT`); zero-initialized slots are GC-safe; full
  IEEE-754 binary64 fidelity without NaN-boxing complexity.
- **Negative:** 16 bytes per value doubles memory footprint compared to 8-byte
  NaN-boxing. Acceptable for v0.1 per `GOAL.md` §8.1.
- **Safety:** `TAG_HEAP_OBJECT` with a null or unaligned payload is an
  invariant violation; debug builds assert non-null and 8-byte alignment on
  construction and dereference.

## Migration

The ABI v1 layout, constants, and startup signature live in `crates/runtime-abi`. If NaN-boxing is adopted after v0.1 profiling, `RUNTIME_ABI_VERSION` will
be bumped and `crates/runtime-abi`, `codegen`, `runtime`, and `docs/runtime-abi.md`
updated together via a superseding ADR.

## Tests

- Unit tests in `crates/runtime-abi`: assert `size_of`, `align_of`, field
  offsets, tag discriminant values, `f64` round-trip bit preservation (`-0.0`,
  `+0.0`, `NaN`, `±Infinity`, subnormals), and zero-init equals `UNDEFINED`.
- Week 2 ABI spike test: Inkwell-generated native function calling Rust
  `extern "C"` helpers (and vice versa) passing and returning `JsValue` in
  both debug and `-O2`/`-O3` builds, verifying register/value round-trips.
- Startup test verifying `njc_rt_init` rejects a mismatched ABI version.

## Acceptance record

- **Date:** 2026-11-30
- **Decision:** maintainer decision at Week 1 closeout.
- **Scope accepted:** 16-byte `#[repr(C)]` tagged `JsValue` layout (`tag: u64`, `payload: u64`), tag constants, raw IEEE-754 `NaN` bit preservation, and SysV AMD64 FFI boundary rules (`≤2` by-value `JsValue` parameters after `ctx`).
- **Provisional / contingent items:** Final acceptance is contingent on Week 2 ABI verification (Inkwell-generated native functions calling Rust `extern "C"` helpers and returning `JsValue` under both debug and `-O2`/`-O3` builds).
- **Evidence:** [`docs/research/week-01/runtime-abi-gc-async.md`](../research/week-01/runtime-abi-gc-async.md).

### Day 8 empirical update

The generated LLVM fixture called the Rust archive with scalar and tagged
arguments in debug and optimized builds. Tests checked both halves of direct
aggregate returns, caller-owned aligned result storage, and a completion
argument on the stack after the six INTEGER register slots filled. The
prototype uses the ADR layout and preserves the raw input bit patterns,
including signed zero and distinct NaNs. Recommended for formal acceptance
after maintainer review. [Day 8 evidence](../research/week-02/day8-runtime-abi-and-linking.md)
