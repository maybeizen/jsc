# ADR 0005: Explicit Completion and Exception Propagation

- **Status:** Proposed
- **Date:** 2026-11-30
- **Owner:** runtime-abi owner (single owner per GOAL.md §14, §19.3)

## Context

`GOAL.md` §7.7 and §17.2 require full support for `throw`, `try/catch/finally`,
and built-in error objects (`Error`, `TypeError`, `ReferenceError`,
`RangeError`), preserving abrupt completions (`return`, `break`, `continue`,
`throw`) across calls and `finally` blocks per ECMAScript §6.2.4 and §14.15.3.
The charter mandates explicit completion/result propagation in the ABI
initially, forbids unwinding Rust panics through LLVM-generated frames, and
requires that uncaught JS exceptions produce a documented nonzero exit status
distinct from unsupported-feature errors and internal compiler/runtime errors.

Analysis is recorded in
[`docs/research/week-01/runtime-abi-gc-async.md`](../research/week-01/runtime-abi-gc-async.md).

## Alternatives

1. **Scalar `CompletionStatus` (`u32`) return + explicit `out: *mut JsValue` parameter (chosen).**
   Every fallible runtime helper and compiled JS function returns a `u32` status
   in `eax` and writes its result (normal value or thrown JS exception) to a
   caller-provided `out: *mut JsValue`. Avoids SysV AMD64 hidden `sret`
   pointers, avoids hidden mutable exception state in `RuntimeContext`, and lets
   `out` point directly to a rooted shadow-stack slot (`ADR-0006`).
2. **Return a 24-byte `#[repr(C)] struct JsCompletion { status: u64, value: JsValue }` by value.**
   Exceeds the 16-byte SysV AMD64 register-return limit, forcing hidden `sret`
   pointer lowering in `rdi` and shifting all argument registers. Fragile to
   match manually between `rustc` and Inkwell. Rejected.
3. **Return `JsValue` in `rax:rdx` with a `TAG_ABRUPT` sentinel + `ctx.pending_exception` slot.**
   Saves one parameter, but introduces hidden mutable side-channel state in
   `RuntimeContext` (risking overwritten or uncleared exceptions across nested
   `try/catch/finally`) and conflates control-flow status with `JsValue` tags.
   Rejected for v0.1; can be revisited only if profiling shows `out` is a
   bottleneck.
4. **DWARF/Itanium zero-cost unwinding (`invoke`/`landingpad`) or Rust panic unwinding.**
   Explicitly disallowed by `GOAL.md` §7.7 ("Use explicit completion/result
   propagation in the ABI initially; do not unwind Rust panics through generated
   frames"). Rejected.

## Decision

1. **Completion status codes (`crates/runtime-abi`):**
   ```rust
   pub const COMPLETION_NORMAL: u32 = 0;
   pub const COMPLETION_THROW: u32 = 1;
   pub const COMPLETION_FATAL_UNSUPPORTED: u32 = 2;
   pub const COMPLETION_FATAL_INTERNAL: u32 = 3;
   ```
   - `COMPLETION_NORMAL (0)`: `*out` holds the normal result `JsValue`.
   - `COMPLETION_THROW (1)`: `*out` holds the thrown JS value (any `JsValue`,
     not only `Error` objects). Catchable by JS `try/catch` and observable by
     `finally`.
   - `COMPLETION_FATAL_UNSUPPORTED (2)`: Runtime encountered a deferred or
     unsupported ECMAScript construct/semantic case. **Not catchable** by JS
     `try/catch` or `finally`; propagates immediately out of all frames to the
     host exit path.
   - `COMPLETION_FATAL_INTERNAL (3)`: Internal runtime invariant violation, ABI
     mismatch, or trapped Rust panic. **Not catchable** by JS `try/catch` or
     `finally`.

2. **Cross-frame calling convention:**
   Every fallible runtime helper and compiled JS function (`JsFnEntry`,
   `ADR-0006`) takes `out: *mut JsValue` and returns `u32` (`CompletionStatus`).
   - Caller passes `out` pointing to a rooted slot in its `RootFrame`.
   - Immediately after any fallible call, generated code branches on the
     returned status:
     - `0` (`NORMAL`): continue normal control flow; result is in `*out`.
     - `1` (`THROW`): jump to the innermost active `catch`/`finally` landing
       pad, or pop the function's `RootFrame` and return `COMPLETION_THROW` with
       `*caller_out = *out`.
     - `2` or `3` (`FATAL_*`): pop the function's `RootFrame` (skipping JS
       `catch`/`finally`) and return the fatal status immediately.

3. **Intra-function `try/catch/finally` lowering:**
   Within a single function body, `return`, `break`, `continue`, and `throw`
   across `finally` blocks are lowered to explicit local completion state
   (`pending_kind`, `pending_target`, `pending_val` in a rooted slot):
   - Entering `finally` saves the incoming completion `(kind, target, val)` and
     runs the `finally` body.
   - If `finally` completes normally, execution resumes the saved completion
     (re-throwing, returning, breaking, or continuing to `pending_target`).
   - If `finally` itself completes abruptly (`throw`, `return`, `break`,
     `continue`), the `finally` completion overrides the saved completion per
     ECMAScript §14.15.3.
   - Across async `await` inside `try/catch/finally`, this pending completion
     state is spilled into `AsyncFrame` (`ADR-0007`).

4. **Rust panic boundary policy:**
   - Unwinding a Rust panic across `extern "C"` into LLVM-generated code is
     strictly forbidden.
   - Runtime builds configure `panic = "abort"` (or wrap FFI entry points in
     `std::panic::catch_unwind` in debug/test builds to record a diagnostic and
     return `COMPLETION_FATAL_INTERNAL`), guaranteeing no foreign unwind ever
     enters generated frames.

5. **Process exit status contract:**

   | Exit code | Meaning |
   |---:|---|
   | `0` | Script completed normally and microtask queue drained with no unhandled rejections |
   | `1` | Uncaught JS exception or unhandled Promise rejection (`ADR-0007`) |
   | `2` | Runtime unsupported-feature error (`COMPLETION_FATAL_UNSUPPORTED`) |
   | `3` | Internal runtime error / ABI mismatch / trapped panic (`COMPLETION_FATAL_INTERNAL`) |

## Consequences

- **Positive:** Zero SysV AMD64 `sret` hazards; zero hidden exception state;
  every exit path trivially maintains balanced `RootFrame` push/pop (`ADR-0006`);
  unsupported features cannot be silently swallowed by `try { ... } catch {}`;
  distinct exit codes make differential and negative testing unambiguous.
- **Negative:** Every fallible call emits a branch on `eax` and writes its
  result through `out: *mut JsValue`. Acceptable overhead for v0.1; LLVM
  predicts the normal path cleanly.

## Migration

None (initial proposed design). If a future version adopts register-only return
or DWARF unwinding after profiling, `RUNTIME_ABI_VERSION` must be bumped and
`codegen`, `runtime`, and `docs/runtime-abi.md` updated together.

## Tests

- Unit tests in `crates/runtime-abi`: verify `CompletionStatus` constants and
  FFI signatures.
- Native integration tests (Week 8):
  - `throw` primitive and `Error` values across multiple call frames.
  - `try/catch/finally` with `return`, `break`, `continue`, and `throw` in
    `try`, `catch`, and `finally` (including `finally` overriding `return` and
    `throw`).
  - Uncaught JS exception exits with status `1`.
  - Simulated `COMPLETION_FATAL_UNSUPPORTED` inside `try { ... } catch (e) {} finally {}`
    bypasses both handlers and exits with status `2`.
  - Panic-boundary test verifying a runtime panic does not unwind through
    generated frames and exits with status `3` (or abort in abort-only builds).
