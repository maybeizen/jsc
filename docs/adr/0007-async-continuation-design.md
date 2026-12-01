# ADR 0007: Native Async Continuation Design

- **Status:** Proposed (Provisional)
- **Date:** 2026-11-30
- **Owner:** runtime-abi / async owner (single owner per GOAL.md §14, §19.3)

## Context

`GOAL.md` §2, §7.8, and §17.2 require single-threaded `Promise` support and
`async`/`await` lowered into **native resumable state machines** with
heap-allocated, GC-traced continuation frames — never an AST or bytecode
interpreter, never OS threads, and never blocking `await`. Async functions must:
- Always return a `Promise`.
- Execute synchronously up to the first `await` (or `return`/`throw`), per
  ECMAScript §27.7.5.1 `AsyncFunctionStart`.
- Suspend at `await` and resume asynchronously via a FIFO microtask job queue,
  even for already-settled promises or non-promise values, per ECMAScript
  §27.7.5.3 `Await`.
- Preserve live locals, captured environments, and `try/catch/finally` abrupt
  completions across multiple `await` points and nested async calls.
- Define deterministic host draining, unhandled-rejection handling, and
  pending-promise exit behavior.

Design synthesis is in
[`docs/research/week-01/runtime-abi-gc-async.md`](../research/week-01/runtime-abi-gc-async.md).

## Alternatives

1. **Compiler-lowered native state machine (`switch` on `frame.state`) with heap-allocated GC-traced `AsyncFrame` (chosen).**
   Every async function compiles to native x86-64 code (entry wrapper +
   `AsyncResumeFn`), integrates directly with `ADR-0004`/`ADR-0005`/`ADR-0006`,
   requires no stackful coroutines or assembly context switching, and keeps
   stack frames completely ordinary for LLVM and the shadow stack.
2. **Stackful coroutines / green-thread fibers (saving native stack segments).**
   Requires platform-specific assembly context switching, large per-task stack
   allocations, and complex shadow-stack splicing across suspended stacks.
   Rejected.
3. **Bytecode interpreter for async functions.**
   Explicitly forbidden by `GOAL.md` §2 and §7.8 ("Each state resumes through
   a compiled native entry point; no bytecode interpreter"). Rejected.
4. **Blocking `await` or synchronous reaction execution.**
   Violates ECMAScript microtask ordering and is explicitly forbidden by
   `GOAL.md` §20 (Month 5 gate). Rejected.

## Decision

### 1. Native Two-Part Lowering for `async function`

Every `async function` is compiled to two native x86-64 functions:

1. **Entry wrapper (standard `JsFnEntry`, `ADR-0006`):**
   - Allocates `result_promise` (`Promise` heap object, pending).
   - Allocates a heap-managed `AsyncFrame` (`kind = AsyncFrame`) with
     `state = 0`, `resume_fn`, `result_promise`, `env`, and `spill_count` slots
     zero-initialized to `TAG_UNDEFINED`.
   - Copies formal parameters (and lexical/receiver `this_val` if needed) into
     `AsyncFrame` spill slots.
   - Calls `resume_fn(ctx, frame, COMPLETION_NORMAL, &UNDEFINED)` synchronously
     so the body runs up to the first `await`, `return`, or `throw`.
   - If `resume_fn` returns `COMPLETION_FATAL_*`, propagates the fatal status
     immediately (`ADR-0005`). Otherwise returns `COMPLETION_NORMAL` with
     `*out = result_promise` (synchronous JS throws inside the async body
     reject `result_promise` rather than throwing to the caller).

2. **Native state-machine resume function (`AsyncResumeFn`):**
   ```rust
   pub type AsyncResumeFn = extern "C" fn(
       ctx: *mut RuntimeContext,
       frame: *mut HeapObjectHeader, // *mut AsyncFrameHeader
       resume_status: u32,           // COMPLETION_NORMAL (fulfilled) | COMPLETION_THROW (rejected)
       resume_val: *const JsValue,   // rooted fulfilled value or rejection reason
   ) -> u32;                         // COMPLETION_NORMAL | COMPLETION_FATAL_*
   ```
   - Pushes a standard `RootFrame` (`ADR-0006`) rooting `frame` and active
     locals during the turn, and pops it on every exit.
   - Dispatches via a native `switch` (LLVM jump table) on `frame.state`:
     - `0`: initial execution from function entry.
     - `1..=K`: resume points immediately after each `await` site.
     - `ASYNC_STATE_DONE` (`u32::MAX`): unreachable guard (debug assertion /
       `COMPLETION_FATAL_INTERNAL` if ever resumed twice).

### 2. Heap-Allocated, GC-Traced `AsyncFrame`

```rust
pub const ASYNC_STATE_DONE: u32 = u32::MAX;

#[repr(C)]
pub struct AsyncFrameHeader {
    pub header: HeapObjectHeader,              // kind = AsyncFrame (16B)
    pub resume_fn: AsyncResumeFn,              // native code pointer (8B, not traced)
    pub result_promise: *mut HeapObjectHeader, // GC-traced (8B)
    pub env: *mut HeapObjectHeader,            // nullable *mut EnvFrameHeader, GC-traced (8B)
    pub state: u32,                            // current suspension state (4B)
    pub spill_count: u32,                      // number of inline JsValue spill slots (4B)
    pub pending_completion_kind: u32,          // 0=None, 1=Return, 2=Break, 3=Continue, 4=Throw (4B)
    pub pending_target_id: u32,                // CFG target ID for break/continue across finally (4B)
    pub pending_completion_val: JsValue,       // GC-traced (16B)
    // followed inline by [JsValue; spill_count], all GC-traced
}
```

- **Suspension at `await expr`:**
  1. Evaluate `expr` to `awaited_val`.
  2. Spill all locals live across this `await` (and any active `try/finally`
     pending completion) into `frame.spill_slots` and `frame.pending_*`; set
     `frame.state = next_state`.
  3. Call `njc_rt_async_await(ctx, frame, &awaited_val)`:
     - Performs `PromiseResolve(%Promise%, awaited_val)` per ECMAScript
       §27.7.5.3 (supporting pending/settled promises, thenables, and primitive
       values).
     - Attaches internal fulfill and reject `PromiseReaction` records holding a
       reference to `frame`.
  4. Pop `RootFrame` and return `COMPLETION_NORMAL`.
- **Resumption:**
  1. Restore live locals from `frame.spill_slots` into the local `RootFrame`.
  2. Inspect `resume_status`:
     - `COMPLETION_NORMAL`: `await` yields `*resume_val`.
     - `COMPLETION_THROW`: enter the innermost `catch`/`finally` landing pad
       with `*resume_val` (or reject `result_promise` if uncaught).
- **Completion (`return val` or uncaught `throw err`):**
  - Set `frame.state = ASYNC_STATE_DONE`, zero `spill_slots` and
    `pending_completion_val` (releasing dead references for GC), and settle
    `frame.result_promise` via `njc_rt_promise_resolve` or
    `njc_rt_promise_reject`.

### 3. FIFO Microtask Queue and Host Drain Policy

- **Job queue:** `RuntimeContext.job_queue` is a single-threaded FIFO queue
  (`VecDeque<MicrotaskJob>`) traced as a GC root (`ADR-0006`).
  - Jobs include Promise reaction jobs (`PromiseReactionJob`), thenable
    resolution jobs (`PromiseResolveThenableJob`), and async continuation
    resumption jobs.
- **Host drain loop:**
  1. Execute the entry script to completion. If it exits with
     `COMPLETION_THROW` or `COMPLETION_FATAL_*`, exit immediately with the
     corresponding status (`1`, `2`, or `3` per `ADR-0005`).
  2. Otherwise, pop jobs from the front of `ctx.job_queue` and execute them
     until the queue is empty. Any job returning `COMPLETION_FATAL_*` aborts
     draining immediately and exits with that fatal status.
- **Deterministic unhandled-rejection and pending-promise policy (v0.1):**
  - Every `Promise` tracks `is_handled: bool`. Rejecting a promise with
    `is_handled == false` adds it to `ctx.unhandled_rejections` (a GC-rooted
    list); attaching a reaction via `.then`/`.catch` sets `is_handled = true`
    and removes it from the list.
  - Once `ctx.job_queue` is empty:
    - If `ctx.unhandled_rejections` is non-empty: write a deterministic
      diagnostic to `stderr` and exit with status `1` (matching modern Node.js
      default behavior for differential testing).
    - If unsettled (pending) promises remain with no queued jobs: exit cleanly
      with status `0` (matching Node.js when no open handles remain).

## Consequences

- **Positive:** Pure native execution with zero interpreter; standard C/LLVM
  stack frames; full `try/catch/finally` across `await`; GC-safe across
  arbitrary suspension lifetimes; deterministic exit behavior aligned with the
  Node.js differential oracle.
- **Negative:** Requires live-variable analysis across `await` points in the IR
  lowering pass (Week 20) and an extra heap allocation per `async` call.
- **Scope boundary:** Top-level `await`, async generators (`async function*`),
  `Promise` subclassing/species, cancellation, and host I/O event loops remain
  explicitly deferred (`GOAL.md` §7.8, §15).

## Migration

None (initial proposed design). Promise records, resolving functions, and the
FIFO job queue land in Weeks 17–19 independently of async syntax; `AsyncFrame`
and state-machine lowering land in Weeks 20–22 without changing `ADR-0004`,
`ADR-0005`, or `ADR-0006`.

## Tests

- Unit tests: `AsyncFrameHeader` layout/offset checks; GC tracing of suspended
  `AsyncFrame`s and queued `MicrotaskJob`s; FIFO ordering of `ctx.job_queue`.
- Native integration & differential tests (Weeks 17–22):
  - Synchronous execution before first `await`, asynchronous resumption even
    for `await 42` and `await Promise.resolve(42)`.
  - Multiple sequential `await`s, nested `async` calls, and the `GOAL.md` §3
    acceptance program (`makeCounter` + `async function main()` -> `answer 42`).
  - `try/catch/finally` across `await` (rejected `await`, `return` in `try`
    with `await` in `finally`, `throw` in `finally`).
  - Unhandled rejection exits with status `1`; pending promise with no jobs
    exits with status `0`.
  - GC stress (`NJC_GC_STRESS=1`, `-O2`/`-O3`) while multiple async frames are
    suspended, verifying live locals and captured closures survive collection.

## Known open issues

- **OM2:** Nested `try/finally` pending-completion state across multiple `await` points requires explicit spill-slot representation in `AsyncFrame` (single `pending_completion_*` fields only hold one level).
- **OL2:** `njc_rt_async_await` must return `CompletionStatus` (`u32`) per `ADR-0005` rather than `void`, so allocation or internal errors during reaction registration propagate cleanly.

## Acceptance record

- **Date:** 2026-11-30
- **Decision:** maintainer decision at Week 1 closeout.
- **Scope accepted:** Not yet accepted (`Proposed (Provisional)`).
- **Provisional / contingent items:** Entire async continuation design remains provisional until the Week 17–22 Promise and async/await milestones.
- **Evidence:** [`docs/research/week-01/runtime-abi-gc-async.md`](../research/week-01/runtime-abi-gc-async.md).
