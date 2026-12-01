# Day 6: ADR Closeout Verification & Panic Boundary Experiments

- **Date:** 2026-11-30
- **Author:** architecture-agent
- **Scope:** Version verification for ADR-0001/0002, `.nvmrc` validation, empirical Rust 1.100.1 (edition 2024) panic-boundary experiments for ADR-0005, and cross-ADR consistency audit.

## 1. Referenced Version Verification

| Component | ADR / File | Expected | Verified Source & Result | Date Accessed |
|---|---|---|---|---|
| **ECMA-262 2026 (17th Ed.)** | `ADR-0002` | Published June 2026 edition | Verified published at `https://ecma-international.org/publications-and-standards/standards/ecma-262/` ("ECMAScript® 2026 language specification — 17th edition, June 2026", HTML at `https://262.ecma-international.org/17.0/index.html`, PDF at `ECMA-262_17th_edition_june_2026.pdf`) and `https://tc39.es/ecma262/2026/` (`HTTP/2 200`). | 2026-11-30 |
| **Node.js `v26.13.1`** | `ADR-0002`, `.nvmrc` | `v26.13.1` | `node --version` -> `v26.13.1`. Verified in `https://nodejs.org/dist/index.json`: `version: "v26.13.1"`, `date: "2026-11-10"`, `v8: "14.6.202.34"`, `lts: "Lithium"`, `security: true`. | 2026-11-30 |
| **Rust `1.100.1`** | `ADR-0001`, `rust-toolchain.toml` | `1.100.1` | `rust-toolchain.toml` pins `channel = "1.100.1"` (`edition = "2024"`). `rustc --version` -> `rustc 1.100.1 (20ddd0171 2026-11-25)`; `cargo --version` -> `cargo 1.100.1 (3acc79c0c 2026-11-05)`. | 2026-11-30 |
| **Oxc `0.160.0`** | `ADR-0001`, `Cargo.toml`, `Cargo.lock` | `=0.160.0` | `Cargo.toml` pins `oxc_allocator`, `oxc_parser`, `oxc_span` at `=0.160.0`; `Cargo.lock` locks all three at `0.160.0`. | 2026-11-30 |
| **Inkwell `0.11.0`** | `ADR-0001`, `Cargo.toml`, `Cargo.lock` | `=0.11.0` | `Cargo.toml` pins `inkwell = "=0.11.0"` (`llvm23-1-prefer-dynamic`, `target-x86`); `Cargo.lock` locks `inkwell 0.11.0` and `llvm-sys 231.0.3`. | 2026-11-30 |
| **System LLVM / Clang** | `ADR-0001`, `ADR-0003` | `23.1.x` | `llvm-config --version` -> `23.1.5`; `clang --version` -> `clang version 23.1.5`. | 2026-11-30 |

## 2. `.nvmrc` Verification

- Created `.nvmrc` at repository root containing `v26.13.1` (with trailing newline).
- Verified parsing with `nvm-sh/nvm` (`nvm_rc_version` in `/tmp/njc-adr`):
  ```text
  Found '/tmp/njc-adr/.nvmrc' with version <v26.13.1>
  ```
- Format `v26.13.1` is valid for both `nvm` and `actions/setup-node` (`node-version-file: .nvmrc`).

## 3. Empirical Panic-Boundary Experiments (ADR-0005)

Tested in an isolated Cargo package outside the repository (`/tmp/njc-adr/panic-exp`, `edition = "2024"`, `rustc 1.100.1`):

| Case | Setup | Observed Output & Exit Code | Conclusion |
|---|---|---|---|
| **(a) Panic escaping `extern "C" fn`** | `pub unsafe extern "C" fn raw_escaping_panic() -> u32 { panic!("boom from extern C"); }` under default `panic = "unwind"` | `panic in a function that cannot unwind` / `thread caused non-unwinding panic. aborting.` -> `Aborted (core dumped)`, `exit=134` (`SIGABRT`) | In Rust 2024, panics cannot unwind across `extern "C"`; escaping panics abort immediately. |
| **(b) `catch_unwind` inside `extern "C"` wrapper** | `catch_unwind(AssertUnwindSafe(\|\| { ... panic!("boom inside catch_unwind"); }))` returning `COMPLETION_FATAL_INTERNAL` (`3`) | Panic message printed to `stderr`; returned `status=3 counter=42`; process continued cleanly to `exit=0`. | `catch_unwind` at the `extern "C"` boundary traps the panic and returns status `3` without unwinding generated frames. |
| **(c) Forced `-C panic=abort`** | Built same crate with `RUSTFLAGS="-C panic=abort"` and ran `caught` + `cargo test` (`#[should_panic]`) | `caught` aborted inside `catch_unwind` (`Aborted (core dumped)`, `exit=134`). `cargo test` failed to compile: `error: building tests with panic=abort is not supported without -Zpanic_abort_tests` (`exit=101`). | Normal runtime builds use unwind so `catch_unwind` can trap panics. With only `[profile.dev] panic = "abort"` in the manifest, the `#[should_panic]` test still passed (1/1), consistent with the [Cargo profile reference](https://doc.rust-lang.org/cargo/reference/profiles.html#panic). |
| **(d) Double-panic / panic in `Drop` during unwind** | `catch_unwind` around a guard whose `Drop::drop` panics while unwinding an initial panic | `panic in a destructor during cleanup` / `thread caused non-unwinding panic. aborting.` -> `Aborted (core dumped)`, `exit=134` | Nested panics during unwinding cannot be caught and abort the process. |
| **(e) `AssertUnwindSafe` for mutable state** | Closure capturing `state_ref: &mut State` passed directly to `catch_unwind` without `AssertUnwindSafe` | `cargo check --lib` failed with `error[E0277]: the type &mut u64 may not be safely transferred across an unwind boundary` | Borrowing `&mut` runtime state across `catch_unwind` requires `AssertUnwindSafe`; raw `*mut State` is `UnwindSafe`, but dereferencing `&mut *state` outside the wrapper requires `AssertUnwindSafe`. |

## 4. Cross-ADR Consistency Audit (0001–0008, `runtime-abi.md`, `compatibility.md`)

### Fixed in `architecture-agent`-owned files
- **Status vocabulary:** Standardized all ADRs 0001–0007 and `0000-template.md` + `docs/adr/README.md` to the four-state vocabulary (`Accepted`, `Accepted (provisional elements: ...)`, `Provisionally Accepted (contingent on: ...)`, `Proposed (Provisional)`), with `## Acceptance record` sections dated `2026-11-30`.
- **Panic policy:** Replaced `panic = "abort"`-or-`catch_unwind` ambiguity in `ADR-0005` with mandatory `catch_unwind` at potentially panicking `extern "C"` boundaries in unwind builds. Documented limits and fatal status propagation without runtime cleanup. Exact unwind linkage is part of the Week 2 spike (ADR 0003).
- **Strict-script & `GOAL.md` §3:** Updated `ADR-0002` and `GOAL.md` §3 acceptance snippet to begin with `"use strict";`.
- **NaN preservation & `JsValue` equality:** Documented raw IEEE-754 NaN bit preservation, `≤2` by-value `JsValue` parameters after `ctx`, and raw-bit `PartialEq`/`Eq` vs JS `===` in `ADR-0004`.
- **Known open issues:** Added `Known open issues` sections to `ADR-0006` and `ADR-0007`.

### Related closeout records

- [Compatibility matrix](../../compatibility.md) records the published language
  edition and strict-script requirement.
- [Runtime ABI](../../runtime-abi.md) links the accepted completion contract
  and provisional designs.
- [ADR 0008](../../adr/0008-coverage-and-ci-strategy.md) records approval of
  nightly Option A. See the [coverage measurements](day6-coverage-and-ci.md).
