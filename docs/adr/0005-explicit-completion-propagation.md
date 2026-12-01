# ADR 0005: Explicit Completion and Exception Propagation

- **Status:** Accepted (Day 8 generated-frame panic boundary verified)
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
     - `2` (`FATAL_UNSUPPORTED`): pop the function's `RootFrame` and propagate
       the status directly, bypassing JS `catch` and `finally`.
     - `3` (`FATAL_INTERNAL`): propagate the status directly to the host exit
       path, bypassing JS handlers and runtime cleanup, including root pops.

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
     strictly forbidden (`GOAL.md` §7.7).
   - **Workspace profile:** Normal runtime builds use `panic = "unwind"` so
     `catch_unwind` can catch Rust panics. Cargo's test harness ignores the
     profile panic setting. Forcing `-C panic=abort` on the test compiler
     requires unstable `-Zpanic_abort_tests`.
   - **Mandatory `extern "C"` boundary wrapper:** Potentially panicking
     runtime entry points must return `CompletionStatus` and guard their
     bodies with `std::panic::catch_unwind`. Justify each use of
     `std::panic::AssertUnwindSafe` around borrowed mutable state. Helpers
     with another return signature must be shown to be non-panicking or gain
     a completion status channel during ABI verification. On a caught panic,
     emit a best-effort diagnostic without panicking and return
     `COMPLETION_FATAL_INTERNAL` (`3`). Keep arbitrary panic payloads out of
     the fatal cleanup path because their destructors can panic.
   - **No `extern "C-unwind"` / LLVM `nounwind`:** `extern "C-unwind"` is
     deliberately **not** used. Generated LLVM functions and runtime ABI
     function declarations carry LLVM `nounwind`, and generated frames must
     never be unwound through.
   - **Unwind library requirements:** Because the runtime static library
     (`libnjc_runtime.a`) requires unwind support, the Week 2 linking spike
     will verify the exact native dependencies. `-lgcc_s` was observed via
     `rustc --print native-static-libs` in
     [`docs/research/week-01/llvm-object-and-elf.md`](../research/week-01/llvm-object-and-elf.md)
     §1.5. Static-library linkage flags are tracked in `ADR-0003`.
   - **Runtime-state safety after a caught panic:** Once a Rust panic is caught
     at an `extern "C"` boundary, the runtime heap, shadow stack, root frames,
     microtask job queue, and pending-completion state may be partially mutated
     or inconsistent. Therefore, a caught panic is **strictly fatal**:
     - Print a diagnostic and propagate `COMPLETION_FATAL_INTERNAL` (`3`)
       through generated frames (skipping all JS `catch` and `finally` blocks)
       to the host entry point, which terminates with `std::process::exit(3)`
       without unwinding generated frames.
     - Bypass further JavaScript, GC cycles, microtask jobs, and all
       runtime-dependent cleanup, including shadow-stack operations.
     - Any custom panic hook installed by the runtime or CLI MUST NOT re-enter
       the runtime or allocate on the JS/GC heap.
     - Nested panics during unwinding (e.g., a panic inside `Drop` while
       unwinding) cannot be caught by `catch_unwind` and abort the process
       immediately (`SIGABRT`, exit `134`).
   - **Honest limitations:** `std::panic::catch_unwind` does **not** catch
     stack overflow, out-of-memory / allocation aborts, direct
     `std::process::abort` / `exit` calls, `Drop`-during-unwind double panics,
     or dependencies compiled with `panic = "abort"`.
   - **Empirical verification (`rustc 1.100.1`, edition 2024):** Verified in an
     isolated outside-repo experiment
     ([`docs/research/week-01/day6-adr-closeout.md`](../research/week-01/day6-adr-closeout.md)
     §3):
     - (a) Panic escaping an unguarded `extern "C" fn` aborts (`panic in a function that cannot unwind`, exit `134`).
     - (b) `catch_unwind(AssertUnwindSafe(...))` inside `extern "C"` converts
       the panic to `COMPLETION_FATAL_INTERNAL` (`3`) and returns cleanly (`exit=0`).
     - (c) Forcing `RUSTFLAGS="-C panic=abort"` made the catch probe abort
       (`exit=134`) and the test build fail (`exit=101`). Setting only
       `[profile.dev] panic = "abort"` left the `#[should_panic]` test passing.
     - (d) Panic in `Drop` during unwind aborts (`panic in a destructor during cleanup`, exit `134`).
     - (e) Borrowing `&mut` state across `catch_unwind` requires
       `AssertUnwindSafe` (`E0277`).
   - **Day 8 verification:** A test-only C ABI function catches a Rust panic
     in its Rust body. The native LLVM caller receives status 3 and returns
     it to the host, without unwinding across the C ABI. Both generated
     codegen profiles exit 3 and produce the expected diagnostic. The
     production archive exports no verification trigger.
     [Day 8 evidence](../research/week-02/day8-runtime-abi-and-linking.md)


5. **Process exit status contract:**

   | Exit code | Meaning |
   |---:|---|
   | `0` | Script completed normally and microtask queue drained with no unhandled rejections |
   | `1` | Uncaught JS exception or unhandled Promise rejection (`ADR-0007`) |
   | `2` | Runtime unsupported-feature error (`COMPLETION_FATAL_UNSUPPORTED`) |
   | `3` | Internal runtime error / ABI mismatch / trapped panic (`COMPLETION_FATAL_INTERNAL`) |

## Consequences

- **Positive:** Explicit returns avoid SysV AMD64 `sret` hazards and hidden
  exception state. Root frames remain balanced on normal, throw, and
  unsupported exits. A fatal internal exit bypasses the shadow stack.
  Distinct exit codes make differential and negative testing unambiguous.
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
  - Panic-boundary test (Week 2 test-only FFI panic hook + Week 8 integration):
    verifies a runtime panic inside `extern "C"` does not unwind through
    generated frames, skips JS `catch`/`finally`, and exits with status `3`.

## Acceptance record

- **Date:** 2026-11-30
- **Decision:** maintainer decision at Week 1 closeout.
- **Scope accepted:** `CompletionStatus` codes (`0`–`3`), explicit `out: *mut JsValue` propagation, intra-function `finally` completion state, exit status contract (`0`–`3`), and mandatory `std::panic::catch_unwind` at potentially panicking `extern "C"` boundaries on a `panic = "unwind"` workspace.
- **Provisional / contingent items:** Week 2 test-only FFI panic hook verification (confirming exit status `3` and no unwind through an Inkwell-generated frame).
- **Evidence:** [`docs/research/week-01/runtime-abi-gc-async.md`](../research/week-01/runtime-abi-gc-async.md), [`docs/research/week-01/day6-adr-closeout.md`](../research/week-01/day6-adr-closeout.md) §3, [`docs/research/week-01/llvm-object-and-elf.md`](../research/week-01/llvm-object-and-elf.md) §1.5.
