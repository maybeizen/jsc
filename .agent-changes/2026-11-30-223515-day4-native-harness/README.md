# Day 4 Native Execution Test Harness (`njc-test-harness`)

## Summary

Implemented the core native execution, isolated temporary workspace, structured error, and ELF artifact verification modules in `crates/test-harness` per the Day 4 frozen interface contract:

- **`crates/test-harness/Cargo.toml`**: Added acyclic workspace dependency `njc-codegen = { path = "../codegen" }` and dev-dependency `inkwell.workspace = true` (zero new external crates).
- **`crates/test-harness/src/lib.rs`**: Exposed and documented all `njc-test-harness` modules (`artifacts`, `error`, `fixture`, `oracle`, `runner`, `workspace`) and public re-exports.
- **`crates/test-harness/src/error.rs`**: Implemented `HarnessError` with `Display`, `std::error::Error::source`, and `From` conversions for `njc_codegen::CodegenError` and `crate::fixture::FixtureError`.
- **`crates/test-harness/src/workspace.rs`**: Implemented `TestWorkspace` with process- and counter-unique temporary directories (`AtomicU64` + PID), `new`/`new_in`, `path`/`artifact_path`/`write_file`, `preserve_on_drop`/`is_preserved`, and automatic cleanup on `Drop`.
- **`crates/test-harness/src/runner.rs`**: Implemented direct (non-shell) `run_executable` using `CommandExt::process_group(0)` (zero `unsafe`), `EnvMode::Clean`/`Inherit` with `extra_env`, concurrent `std::thread::scope` stdout/stderr pipe draining, `Termination::{Exited, Signaled}`, and timeout cleanup that kills the entire child process group (`kill -KILL -<pid>`) and reaps the child.
- **`crates/test-harness/src/artifacts.rs`**: Implemented `inspect_object_file` (`readelf -h` verifying `ELF64`, `X86-64`, `REL`) and `inspect_native_executable` (`file`, `readelf -h`, `nm -n --defined-only`, `ldd` verifying `ELF64`, `X86-64`, `DYN`/`EXEC`, expected defined `T` symbols, and zero LLVM/JS-engine dynamic library dependencies).

## Rationale

`GOAL.md` §11 and §17 require a native execution and ELF verification harness before expanding compiler syntax, with isolated temporary directories, clean-environment execution (`env -i` semantics), reliable subprocess/descendant timeout cleanup, and mandatory 100.00% coverage (`GOAL.md` §21).

## Affected files

- Modified:
  - `crates/test-harness/Cargo.toml`
  - `crates/test-harness/src/lib.rs`
- Created:
  - `crates/test-harness/src/error.rs`
  - `crates/test-harness/src/workspace.rs`
  - `crates/test-harness/src/runner.rs`
  - `crates/test-harness/src/artifacts.rs`
  - `.agent-changes/2026-11-30-223515-day4-native-harness/README.md`

## Verification

- `rustfmt --edition 2024 --check crates/test-harness/src/lib.rs crates/test-harness/src/error.rs crates/test-harness/src/workspace.rs crates/test-harness/src/runner.rs crates/test-harness/src/artifacts.rs`: **PASS** (exit 0)
- `cargo clippy -p njc-test-harness --all-targets -- -D warnings`: **PASS** (0 warnings)
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p njc-test-harness`: **PASS** (0 warnings)
- Zero `unsafe` blocks check (`grep -rn 'unsafe' ...`): **PASS** (0 matches)
- `cargo test -p njc-test-harness`: **PASS** — 35/35 unit tests (including 23/23 tests across `error.rs`, `workspace.rs`, `runner.rs`, `artifacts.rs`) and 6/6 integration tests (`tests/native_spike_harness.rs`).
- `cargo llvm-cov -p njc-test-harness --summary-only`: **PASS** — **100.00%** lines, functions, and regions (0 missed) across every owned file:
  - `artifacts.rs`: 347/347 regions (100.00%), 29/29 functions (100.00%), 317/317 lines (100.00%)
  - `error.rs`: 127/127 regions (100.00%), 5/5 functions (100.00%), 104/104 lines (100.00%)
  - `runner.rs`: 238/238 regions (100.00%), 22/22 functions (100.00%), 235/235 lines (100.00%)
  - `workspace.rs`: 156/156 regions (100.00%), 24/24 functions (100.00%), 138/138 lines (100.00%)
  - Crate total (`njc-test-harness`): 1513/1513 regions (100.00%), 112/112 functions (100.00%), 1416/1416 lines (100.00%); branches: unavailable on stable toolchain (`0/0`).

## Outstanding issues

- Branch coverage is unavailable on the pinned stable Rust `1.100.1` toolchain (`cargo-llvm-cov` reports `0/0` branches); tracked by `coverage-ci-agent`.
- Edits remain unstaged per Day 4 swarm coordination instructions for Phase 2 review and commit.
