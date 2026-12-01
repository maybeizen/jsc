# Day 8 static inspection of native PIE executables

## Summary

The native harness requires ELF64 x86-64 with type `ET_DYN`, the `DF_1_PIE`
flag, and exactly one program interpreter at `/lib64/ld-linux-x86-64.so.2`.
It reports the verified interpreter alongside static symbols and
dynamic dependencies. The existing codegen PoC and spike tests now
assert the PIE header and interpreter using C-locale inspection.

## Rationale

Resolve the Day 7 discrepancy between tests that permitted `ET_EXEC` and
the PIE and glibc interpreter contract in ADR 0003. Checking the dynamic
flag also distinguishes PIE executables from ordinary shared objects.
The tests inspect artifacts with `readelf` and `nm`.

## Affected files

- `crates/test-harness/src/artifacts.rs`
- `crates/test-harness/tests/unit/artifacts.rs`
- `crates/codegen/tests/native_elf_poc.rs`
- `crates/codegen/tests/native_compilation_spike.rs`

## Verification

The tightened `ET_EXEC` assertion failed on the prior implementation
with `cargo test --locked -p njc-test-harness --lib artifacts::tests::validate_executable_readelf_checks_all_fields -- --exact`
(exit 101). After the change:

- `cargo test --locked -p njc-test-harness --lib artifacts::tests` passed 11 tests.
- `cargo test --locked -p njc-codegen --test native_elf_poc --test native_compilation_spike`
  passed 11 tests in debug and another 11 with `--release`.
- `LC_ALL=en_US.UTF-8 LANGUAGE=ru cargo test --locked -p njc-test-harness --test native_spike_harness`
  passed 6 tests.
- `cargo clippy --locked -p njc-codegen -p njc-test-harness --all-targets -- -D warnings`
  passed, as did the formatting and whitespace checks.
- `cargo +nightly-2026-11-25 llvm-cov -p njc-test-harness --lib --branch --json --summary-only --output-path /var/tmp/njc-day8-artifacts/artifact-coverage.json -- artifacts::tests`
  used an isolated coverage target directory. The raw totals for
  `artifacts.rs` were 184/184 lines, 25/25 functions, 189/189 regions,
  and 22/22 branches.

## Outstanding issues

The validator targets the approved dynamically linked Linux x86-64 glibc
PIE format. The runtime-specific dependency allowlist and execution checks
belong to the Day 8 runtime integration experiment.
