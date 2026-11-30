# Test Fixtures (`tests/fixtures/`)

## Responsibility

Stores declarative `.njc-fixture` specification files parsed by `njc_test_harness::fixture` (`parse_fixture_file` / `parse_fixture_str`). Fixtures declare expected compile-time or run-time outcomes, required feature tags, timeout limits, optimization profiles (`debug`, `release`, or `both`), and optional differential oracle configuration (`none` or `node`).

## Format & Naming Conventions

- File extension: `.njc-fixture`
- Naming: `<milestone-or-feature>_<scenario>.njc-fixture` (lowercase `snake_case`), e.g. `day3_exit_42.njc-fixture`.
- Header syntax: line-oriented `key = value` pairs; blank lines and `#` comments are ignored.
- Optional source body: separated from metadata by a `--- source ---` line.
- Supported keys:
  - `name` (required): unique fixture identifier
  - `expected_exit` (optional `i32`, default `0` when `expect_compile_error = false`)
  - `expected_stdout` / `expected_stderr` (optional strings supporting `\n`, `\t`, `\\`)
  - `expect_compile_error` (`true` | `false`, default `false`)
  - `expected_diagnostic` (optional diagnostic code/substring)
  - `features` (comma-separated feature tags)
  - `timeout_ms` (optional positive `u64`, default `5000`)
  - `opt_level` (`debug` | `release` | `both`, default `both`)
  - `oracle` (`none` | `node`, default `none`)

## Current Status

- **Active (Week 1 / Day 4):** Contains the three Day 3 native LLVM spike fixtures (`day3_exit_42.njc-fixture`, `day3_arithmetic.njc-fixture`, `day3_branching.njc-fixture`), exercised by `crates/test-harness/tests/native_spike_harness.rs`.
- **Deferred:** JavaScript source fixtures will be added starting in Week 2+ as the parser, IR, lowering, and runtime milestones land.
