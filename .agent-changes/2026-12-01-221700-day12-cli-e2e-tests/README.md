# Day 12 Independent Public CLI End-to-End Verification (`cli_e2e.rs`)

## Summary

Added an independent end-to-end integration test suite at `crates/cli/tests/cli_e2e.rs` that exercises the compiled `njc` binary (`env!("CARGO_BIN_EXE_njc")`) strictly through `std::process::Command` across all Week 2 Day 12 public CLI acceptance scenarios:

1. **Primary public CLI acceptance (`"use strict";\nconsole.log(20 + 22);\n`):**
   - Verifies explicit `njc build main.js -o out/main` (debug and `--release`) and `njc.toml`-driven `njc build` (`optimization = "0"`, `optimization = "2"`, and `optimization = "0"` overridden by `--release`), covering both `--runtime-archive`/`--profiler-archive` flags and `NJC_RUNTIME_ARCHIVE`/`NJC_PROFILER_ARCHIVE` environment overrides.
   - Copies each emitted binary to an isolated launch workspace, deletes the build/source/config/archive directory before inspection or launch, verifies ELF64 x86-64 `ET_DYN` PIE + `DF_1_PIE` + `/lib64/ld-linux-x86-64.so.2` + zero forbidden LLVM/Node/JS-engine `DT_NEEDED` + static runtime symbols (`main`, `njc_rt_init`, `njc_rt_console_log`, `njc_rt_abi_v1`), executes in `EnvMode::Clean`, and asserts exit `0`, stdout `"42\n"`, and empty stderr.
2. **Differential verification against pinned Node.js `v26.13.1` (`NodeOracle`):**
   - Compiles and executes 6 distinct strict-mode JavaScript programs (arithmetic precedence/remainder, `0.1 + 0.2`, infinities/`NaN`, exponentiation edge cases including static `njc_rt_number_exp` symbol inspection, multi-statement `console.log()` + `console.log(1, 2, 3)`, and `-0`/scientific notation boundaries) via `njc build` in both debug and `--release` modes, matching `NodeOracle` stdout byte-for-byte.
3. **Invalid/unsupported input rejection & stale output cleanup (`GOAL.md` §6):**
   - Verifies clean rejection of malformed JS (exit `1`, `NJC-0100`), missing `"use strict";` (exit `1`, `NJC-0200`), unsupported JS `let x = 1;` (exit `1`, `NJC-0300`), missing source file (exit `1`), and invalid `njc.toml` `[unknown]` (exit `2`), with no output created.
   - Verifies a failed rebuild after an initial successful build removes the stale output binary while leaving source files and unrelated sibling files intact with no leftover staging files.
4. **Concurrency & paths with spaces:**
   - Synchronizes 3 threads via a `Barrier` to concurrently run `njc build` on distinct JS files in directories containing spaces (`dir with spaces N/my app.js` -> `dir with spaces N/out dir/my bin`), verifies ELF invariants and `EnvMode::Clean` execution outputs (`10\n`, `20\n`, `30\n`).
5. **Coverage compatibility:**
   - Builds isolated `dev` and `release` `libnjc_runtime.a` archives (cached via `OnceLock`) with `-C instrument-coverage` (and `-Z coverage-options=branch` under `cfg!(coverage_nightly)`), passes the matching `libprofiler_builtins-*.rlib` archive when `cfg!(coverage)` is enabled, forwards `LLVM_PROFILE_FILE` to `EnvMode::Clean` executions when collecting coverage, and exports instrumented native executables and `.profraw` files to `debug/njc-native-coverage` matching `native_js_execution.rs`.

## Rationale

Provides independent black-box verification of the public `njc` CLI binary and generated native executables without bypassing CLI parsing, configuration loading, driver orchestration, or runtime linking, while remaining compatible with workspace LLVM coverage collection.

## Affected files

- Created: `crates/cli/tests/cli_e2e.rs`
- Created: `.agent-changes/2026-12-01-221700-day12-cli-e2e-tests/README.md`

## Verification

- `cargo test -p njc-cli --test cli_e2e --locked` — **PASS** (`4 passed; 0 failed; 0 ignored; finished in 2.66s`):
  - `invalid_and_unsupported_inputs_rejected_and_stale_output_removed ... ok`
  - `concurrent_builds_and_paths_with_spaces_succeed_independently ... ok`
  - `primary_cli_acceptance_explicit_and_config_debug_and_release ... ok`
  - `differential_cli_programs_match_node_oracle_debug_and_release ... ok`
- `cargo clippy -p njc-cli --all-targets --locked -- -D warnings` — **PASS** (0 warnings, exit code `0`).
- `cargo fmt --all --check` — **PASS** (0 diffs, exit code `0`).

## Outstanding issues

None. Workspace-wide coverage gate verification (`scripts/coverage.sh`) is left to the coordinator after all Day 12 parallel changes are integrated.
