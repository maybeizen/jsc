# Week 1 Research: Runtime ABI, Completion Propagation, Precise GC, Closures, and Native Async Continuations

> **Status:** Proposed design (not yet implemented). Nothing in this document
> or the accompanying proposed ADRs (`ADR-0004` through `ADR-0007`) is normative
> until accepted by the maintainer and implemented in `crates/runtime-abi`.

Recorded 2026-11-30 for Week 1 of NativeJS (`njc`) per `GOAL.md` §7.3, §7.7,
§7.8, §8, §9, §12, §14, §17.2, and §19.2.

> Day 6 accepted the panic boundary in [ADR 0005](../../adr/0005-explicit-completion-propagation.md). The research below predates that decision.

## 1. Purpose and Cohesion Contract

`GOAL.md` §12 requires designing value representation, completion propagation,
precise GC rooting, closure-compatible calling conventions, and native async
continuations together in Weeks 1–2 even though their full implementations land
across Weeks 6–22. This note synthesizes the four proposed ADRs into one
conflict-free contract:

| ADR | Scope | Planned Implementation Window |
|---|---|---|
| [`ADR-0004`](../../adr/0004-value-representation-and-abi.md) | `JsValue` layout, tags, SysV AMD64 ABI, ABI versioning | Weeks 2, 6 |
| [`ADR-0005`](../../adr/0005-explicit-completion-propagation.md) | `CompletionStatus`, explicit `out` propagation, panic/exit policy | Weeks 2, 8 |
| [`ADR-0006`](../../adr/0006-precise-gc-rooting-and-environments.md) | Non-moving mark-and-sweep GC, shadow stack, `EnvFrame`, `JsFunction` | Weeks 9–14 |
| [`ADR-0007`](../../adr/0007-async-continuation-design.md) | Native async state machines, `AsyncFrame`, FIFO microtask queue | Weeks 17–22 |

All four ADRs share a single authoritative source once accepted:
`crates/runtime-abi`. Generated LLVM IR and the Rust runtime must never diverge
on struct layout, register classification, rooting invariants, or completion
codes.

## 2. Primary Sources and Toolchain Constraints

- **Host / Toolchain (pinned in `ADR-0001`):** Linux x86-64, Rust `1.100.1`,
  LLVM `23.1.5` (via Inkwell `0.11.0`), `clang 23.1.5`, Node.js `v26.13.1`
  (oracle; exact pin TBD).
- **ABI Specification:** System V Application Binary Interface, AMD64
  Architecture Processor Supplement (SysV AMD64 ABI), §3.2.3 (Parameter Passing
  and Returning Values).
- **Language Specification:** ECMAScript Language Specification (ECMA-262;
  exact edition/revision pin TBD):
  - §6.1 ECMAScript Language Types (Undefined, Null, Boolean, String, Number,
    Object; IEEE-754 binary64, UTF-16 code units)
  - §6.2.4 Completion Record Specification Type (`[[Type]]`, `[[Value]]`,
    `[[Target]]`)
  - §9.1 Environment Records & §10.2 ECMAScript Function Objects
  - §14.7.4.3 `CreatePerIterationEnvironment` (per-iteration `for (let ...)`
    captures)
  - §14.15.3 `TryStatement` runtime evaluation (`try/catch/finally` abrupt
    completion precedence)
  - §27.2 Promise Objects, §27.2.1.3 Promise Resolving Functions, §27.2.5.4
    `Promise.prototype.then`, §9.5 Jobs and Host Operations to Enqueue Jobs
  - §27.7 Async Function Definitions, §27.7.5.1 `AsyncFunctionStart`, §27.7.5.3
    `Await`
- **Rust / LLVM References:** Rust Reference (Type Layout `#[repr(C)]`,
  `extern "C"` ABI and unwinding rules), LLVM Language Reference Manual
  (pointer capture/escape, `volatile`, `sret`, `noinline`, IEEE-754 strict
  floating-point without fast-math flags).

## 3. Unified Proposed Architecture

### 3.1 Value Representation (`ADR-0004`)

```rust
pub const RUNTIME_ABI_VERSION: u32 = 1;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct JsValue {
    pub tag: u64,
    pub payload: u64,
}
```

- **Size & alignment:** 16 bytes, 8-byte aligned, zero padding bytes.
- **Tags:**
  - `0` (`TAG_UNDEFINED`, `payload = 0`) — zero-initialized memory is a valid,
    non-heap `undefined` value, preventing uninitialized shadow-stack or heap
    slots from ever masquerading as heap pointers during GC.
  - `1` (`TAG_NULL`, `payload = 0`)
  - `2` (`TAG_BOOLEAN`, `payload = 0 | 1`)
  - `3` (`TAG_NUMBER`, `payload = f64::to_bits(n)` — full binary64 bit
    preservation, including `-0.0`, `±Infinity`, and `NaN`)
  - `4` (`TAG_HEAP_OBJECT`, `payload = *mut HeapObjectHeader as u64`, non-null
    8-byte aligned managed pointer)
  - `5` (`TAG_EMPTY`, `payload = 0`) — internal sentinel for TDZ uninitialized
    bindings and sparse array holes; non-heap, never observable as a JS value.
- **Why `{ tag: u64, payload: u64 }` instead of `{ tag: u32, _pad: u32, payload: u64 }`:**
  Under SysV AMD64 §3.2.3, `rustc` coerces `{ u32, u32, u64 }` into two `i64`
  eightbytes (`{ i64, i64 }` on return; `i64, i64` as arguments) when lowering
  `extern "C"`. If `njc`'s Inkwell backend emitted `{ i32, i32, i64 }` directly
  in LLVM IR, LLVM's x86-64 backend would pass it as three scalar registers
  (`i32, i32, i64` in `rdi, rsi, rdx`), silently corrupting the ABI. Using
  `{ tag: u64, payload: u64 }` makes every field an exact 8-byte eightbyte with
  no padding and identical lowering between `rustc` and Inkwell (`{ i64, i64 }`
  in `rax:rdx` for returns; two `i64` GP registers for by-value arguments).

### 3.2 Explicit Completion Propagation (`ADR-0005`)

```rust
pub const COMPLETION_NORMAL: u32 = 0;
pub const COMPLETION_THROW: u32 = 1;
pub const COMPLETION_FATAL_UNSUPPORTED: u32 = 2;
pub const COMPLETION_FATAL_INTERNAL: u32 = 3;
```

- **Calling pattern:** Every fallible runtime helper and compiled JS function
  returns `u32` (`CompletionStatus`) in `eax` and writes its result (normal
  value or thrown JS exception) to an explicit `out: *mut JsValue` parameter.
- **Why not return a 24-byte `JsCompletion` struct by value?** Under SysV AMD64,
  structs larger than 16 bytes are classified as `MEMORY` and returned via a
  hidden `sret` pointer in `rdi`, shifting all argument registers and requiring
  fragile `sret` attribute matching between `rustc` and Inkwell.
- **Why not store exceptions in `RuntimeContext.pending_exception`?** An
  explicit `out: *mut JsValue` avoids hidden mutable side-channel state that
  could be overwritten or forgotten across nested `try/catch/finally` blocks,
  and naturally points directly into a **rooted shadow-stack slot** in the
  caller.
- **Uncatchable fatals:** `COMPLETION_FATAL_UNSUPPORTED` (exit code `2`) and
  `COMPLETION_FATAL_INTERNAL` (exit code `3`) bypass JS `catch` and `finally`
  blocks so unsupported features and internal errors never masquerade as
  catchable ECMAScript exceptions (exit code `1`).
- **No Rust unwinding:** Runtime entry points never unwind Rust panics across
  `extern "C"` into generated frames.

### 3.3 Precise GC, Shadow Stack, and Closures (`ADR-0006`)

- **Collector:** Single-threaded, non-moving, stop-the-world mark-and-sweep with
  an explicit iterative mark worklist (no recursive marking).
- **Heap object header (`16` bytes, `#[repr(C)]`):**
  `{ next: *mut HeapObjectHeader, kind: u8, mark: u8, flags: u16, size: u32 }`.
  Subtypes (`String`, `Object`, `Array`, `Function`, `EnvFrame`, `Promise`,
  `PromiseReaction`, `AsyncFrame`) share this header and dispatch tracing via
  `kind`.
- **Shadow stack (`RootFrame`):**
  Every compiled function that can reach a GC safepoint allocates a single
  `RootFrame` on its native stack: a 16-byte header
  (`{ prev: *mut RootFrame, count: u32, _pad: u32 }`) immediately followed by
  `[JsValue; N]` zero-initialized to `TAG_UNDEFINED`.
  - Pushed via opaque `noinline` `njc_rt_push_root_frame(ctx, frame)` (escaping
    `frame`'s address to LLVM alias analysis so stores to `slots` cannot be
    elided or reordered across safepoint calls).
  - Popped via `njc_rt_pop_root_frame(ctx)` on every normal, throw, and fatal
    exit path.
  - Rust runtime code uses RAII `RootGuard` over the same shadow stack.
- **Closures & Uniform Call Convention:**
  - Captured lexical bindings live in heap-allocated `EnvFrame` objects
    (`parent: *mut EnvFrame`, `slot_count: u32`, inline `[JsValue; slot_count]`).
    Per-iteration `for (let ...)` captures allocate a fresh `EnvFrame` per
    iteration.
  - Every callable is a `JsFunction` heap object containing `entry: JsFnEntry`,
    `env: *mut HeapObjectHeader`, `arity: u32`, `flags: u32`, and `name`.
  - Uniform dynamic call signature (fits all 6 parameters in SysV AMD64 GP
    registers `rdi, rsi, rdx, rcx, r8, r9`):
    ```rust
    pub type JsFnEntry = extern "C" fn(
        ctx: *mut RuntimeContext,
        env: *mut HeapObjectHeader,
        this_val: *const JsValue,
        argc: u32,
        argv: *const JsValue,
        out: *mut JsValue,
    ) -> u32;
    ```
  - Because `this_val`, `argv`, and `out` point into rooted caller slots, all
    call arguments and the return slot are GC-rooted across the entire call.

### 3.4 Native Async Continuations and Microtask Queue (`ADR-0007`)

- **No bytecode interpreter:** Every `async function` compiles to:
  1. A native `JsFnEntry` wrapper that creates `result_promise`, allocates a
     GC-traced `AsyncFrame` on the heap, runs `resume_fn` synchronously from
     `state = 0` until the first suspension or settlement, and returns
     `result_promise` normally.
  2. A native `AsyncResumeFn` state machine (`switch` on `frame.state`) whose
     states correspond to entry (`0`) and each `await` resume point (`1..=K`).
- **Heap-allocated `AsyncFrame`:** Stores `resume_fn`, `result_promise`, `env`,
  `state`, `spill_count`, `try/finally` pending completion fields
  (`pending_completion_kind`, `pending_target_id`, `pending_completion_val`),
  and inline `spill_slots: [JsValue; spill_count]` for all locals live across
  any `await`.
- **GC reachability across suspension:** Suspended `AsyncFrame`s are referenced
  by the `PromiseReaction` attached to the awaited Promise and by queued
  `MicrotaskJob` entries in `ctx.job_queue` (which is a GC root).
- **Host drain and rejection policy:** After the entry script finishes, the host
  drains `ctx.job_queue` in FIFO order until empty. Remaining unhandled
  rejections print a deterministic diagnostic to `stderr` and exit `1`; pending
  promises with no queued jobs exit `0`.

## 4. Cross-Cutting Invariants

1. **Single GC check:** A `JsValue` holds a heap pointer if and only if
   `tag == TAG_HEAP_OBJECT`. Every other tag (including `TAG_UNDEFINED = 0` and
   `TAG_EMPTY = 5`) is non-pointer.
2. **Safepoint discipline:** Any allocation, dynamic call, property access,
   coercion that may invoke user code, or promise/job operation is a GC
   safepoint. All live `JsValue`s must reside in rooted slots before any
   safepoint.
3. **Balanced shadow stack:** `ctx.shadow_stack_top` on function exit must equal
   its value on function entry on every path (normal, `Throw`, `Fatal*`).
4. **No fast-math:** Generated LLVM IR must never attach `fast`, `nnan`, `ninf`,
   `nsz`, or `reassoc` flags to JS `Number` arithmetic.
5. **No Rust layouts across FFI:** Only `#[repr(C)]` structs, primitive scalars,
   and raw pointers cross the generated-code/runtime boundary.

## 5. Verification Plan (Falsification Tests)

Each ADR specifies concrete tests; the cross-cutting integration suite must
include:

1. **Week 2 ABI layout & register spike:** Compile a Rust `extern "C"` function
   and an Inkwell-generated caller/callee exercising `JsValue`, `JsFnEntry`, and
   `CompletionStatus`; verify LLVM IR signatures, `size_of`/`align_of`/offsets,
   and native execution in both debug and `-O2`/`-O3` builds.
2. **Week 8 completion & panic tests:** Nested `try/catch/finally` with
   `return`/`break`/`continue`/`throw`; verify uncatchable `FatalUnsupported`
   exits with code `2` even inside `try { ... } catch (e) {} finally {}`.
3. **Week 9–14 GC stress tests:** Run under `NJC_GC_STRESS=1` (collect at every
   allocation) with `-O2`/`-O3` generated code, deep object graphs (100k+
   nodes), unreachable cycles, escaping/nested/per-iteration closures, and
   exceptions thrown across multiple frames.
4. **Week 17–22 Promise & async stress tests:** Multiple `await`s, nested async
   calls, `try/catch/finally` across `await`, thenable assimilation, self-
   resolution, unhandled rejection exit code `1`, and GC stress while frames
   are suspended.

## 6. Open Maintainer Decisions

1. **NaN canonicalization:** Should `TAG_NUMBER` preserve arbitrary NaN payloads
   bit-for-bit or canonicalize NaN to quiet NaN (`0x7ff8_0000_0000_0000`)?
   (ECMAScript §6.1.6.1 makes NaN bit patterns unobservable without TypedArrays,
   which are deferred, so preserving IEEE-754 bits as produced by x86-64 SSE2
   is simplest and zero-cost.)
2. **Panic handling in runtime:** Should the runtime crate rely strictly on
   `panic = "abort"` (minimal code size, zero unwind tables) or wrap FFI entry
   points in `std::panic::catch_unwind` to emit exit code `3` with a structured
   diagnostic?
3. **Unhandled rejection exit policy:** Confirm exit code `1` on unhandled
   rejections after microtask drain (matching Node.js v26 default) vs. warning
   only.
4. **Exact ECMAScript edition / Test262 commit / Node.js oracle pin:** Still
   open from `toolchain-compat.md`.
