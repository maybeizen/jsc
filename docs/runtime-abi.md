# Runtime ABI

The ABI prototype targets Linux x86-64 System V. The version, signatures, tags,
and completion codes live in [`crates/runtime-abi`](../crates/runtime-abi/src/lib.rs).
[`crates/runtime`](../crates/runtime/src/lib.rs) builds as a Rust library and as
the `libnjc_runtime.a` native archive. The prototype implements the value
layout, startup check, and Rust panic boundary. Its design is recorded in
[ADR 0004](adr/0004-value-representation-and-abi.md) and
[ADR 0005](adr/0005-explicit-completion-propagation.md).

## Version checks

The expected ABI version is `RUNTIME_ABI_VERSION = 1`. A matching runtime
archive defines the versioned C symbol `njc_rt_abi_v1`. Linkers check that the
marker is defined. Callers leave the marker byte unread.

Before executing generated code, the native entry point calls
`extern "C" fn njc_rt_init(expected_version: u32) -> u32` with its expected
version. The call takes no runtime context and allocates no JavaScript state.
It returns status 0 on a match or emits a best-effort diagnostic and returns
status 3 on a mismatch. The native entry point exits with status 3 on failure.
An incompatible ABI change requires updating the version, exported marker,
and generated callers together.

## Tagged values

`JsValue` is a `#[repr(C)]` pair of `u64` fields. It occupies 16 bytes with
8-byte alignment. The tag is at offset 0 and the payload at offset 8. The
matching LLVM layout is `{ i64, i64 }`. By-value C ABI calls and returns must
follow the System V register and stack rules for the complete signature.

| Tag | Value | Payload |
|---|---:|---|
| `TAG_UNDEFINED` | 0 | Zero. All-zero value storage represents `undefined`. |
| `TAG_NULL` | 1 | Zero. |
| `TAG_BOOLEAN` | 2 | Zero for false, one for true. |
| `TAG_NUMBER` | 3 | Raw IEEE-754 binary64 bits, including signed zero and NaN payloads. |
| `TAG_HEAP_OBJECT` | 4 | Non-null, 8-byte-aligned heap pointer. Heap ownership is part of the provisional GC design. |
| `TAG_EMPTY` | 5 | Zero. Internal sentinel for an uninitialized binding or array hole. |

`JsValue::from_number` and `as_number` preserve raw bits. `as_number` checks
the tag without coercion. Rust's derived equality compares the two raw fields.
ECMAScript equality needs its own semantic operation.

## Completion and panic propagation

| Status | Meaning |
|---:|---|
| 0 | Normal completion. |
| 1 | JavaScript throw. |
| 2 | Fatal unsupported behavior. |
| 3 | Fatal internal failure, including a version mismatch or a caught Rust panic. |

Fallible value-producing calls use caller-owned result storage and return a
scalar completion status, as specified in ADR 0005. The startup check returns
only a status. A potentially panicking C ABI entry point uses
`catch_runtime_panic` on its Rust body and must let status 3 reach host exit
without further JavaScript, runtime cleanup, or shadow-stack access. The
boundary writes a best-effort diagnostic and leaves arbitrary panic payloads
for process exit because their destructors can panic. It requires Rust unwind
builds and does not intercept process aborts. The archive exports no
test-only panic entry point.

## Build and link

Build `cargo build --locked -p njc-runtime --target x86_64-unknown-linux-gnu`.
Add `--release` when selecting the release profile. The archive is the
`libnjc_runtime.a` under the selected target/profile directory. Supply its
path explicitly to `RuntimeArchive::new`. For an instrumented build,
`RuntimeArchive::instrumented` also takes the profiler archive from the same
Rust target sysroot. See the linked research note for profile reproduction.

The compiler link driver uses Clang with GNU BFD, requires the versioned
marker among the inputs, and puts the archive after the generated objects.
Artifact inspection requires ELF64 x86-64, `ET_DYN`, `DF_1_PIE`, and the glibc
interpreter `/lib64/ld-linux-x86-64.so.2`. The generated program carries the
runtime code in the ELF. It can execute after the archive and original build
directory have been removed.

## Runtime operations (Week 2 Day 11)

- `unsafe extern "C" fn njc_rt_console_log(args: *const JsValue, count: usize) -> CompletionStatus`:
  Formats `TAG_NUMBER` (ECMA-262 §6.1.6.1.20 `Number::toString(x, 10)`, so `-0`
  formats as `"0"`) and `TAG_UNDEFINED` (`"undefined"`) as space-separated
  values with a trailing newline to stdout. Returns `COMPLETION_NORMAL` (0) on
  success, `COMPLETION_FATAL_UNSUPPORTED` (2) for unsupported tags before
  writing any bytes, or `COMPLETION_FATAL_INTERNAL` (3) on null `args` with
  `count > 0`, stdout write/flush failure, or a caught Rust panic.
- `extern "C" fn njc_rt_number_exp(base: f64, exp: f64) -> f64`:
  Pure, non-panicking ECMA-262 §6.1.6.1.3 `Number::exponentiate` helper
  handling `NaN ** ±0 === 1`, `1 ** NaN === NaN`, and `±1 ** ±Infinity === NaN`.

## Verification

The six runtime and ABI unit tests cover layout, tag and status constants,
signed zero and NaN payloads, version acceptance and rejection, and panic
containment. The native LLVM integration tests exercise integer and floating
scalar arguments, two tagged arguments, direct aggregate returns, aligned
result storage, stack-passed status, and byte-exact payloads. They also verify
version mismatch, invalid completion mapping, and caught panic exit status 3.
The non-normal cases are separate subprocess executions.

The same fixture links instrumented archives on stable and pinned nightly,
produces four distinct profiles per ELF, and verifies runtime startup counters
with the matching `llvm-profdata` and `llvm-cov`.
[Day 8 research and verified results](research/week-02/day8-runtime-abi-and-linking.md)

[GC roots and closure layouts](adr/0006-precise-gc-rooting-and-environments.md)
and [async continuation layouts](adr/0007-async-continuation-design.md) remain
provisional.
