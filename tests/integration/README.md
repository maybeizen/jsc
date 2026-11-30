# Integration Tests (`tests/integration/`)

## Responsibility

End-to-end compilation, linking, ELF artifact verification, and native executable execution tests covering the full compiler pipeline from input through native x86-64 ELF64 binary execution across both `Debug` and `Release` optimization profiles.

## Naming Conventions

- Suite directories or fixture specs grouped by compiler phase or language feature (lowercase `snake_case`), e.g. `arithmetic/`, `control_flow/`, `closures/`.
- Rust integration test entry points live in the corresponding workspace crate's `tests/` directory (e.g. `crates/test-harness/tests/native_spike_harness.rs`, `crates/codegen/tests/native_compilation_spike.rs`).

## Current Status

- **Active (Week 1 / Day 4):** Native codegen + test-harness integration tests live in `crates/test-harness/tests/native_spike_harness.rs` and `crates/codegen/tests/native_compilation_spike.rs`, validating isolated workspaces, ELF64 inspection, clean-environment execution, concurrent compilation, and failure-artifact preservation.
- **Deferred:** End-to-end `.js` CLI compilation/execution suites will be added here once the `njc` frontend, IR, lowering, and runtime pipeline land in Week 2+.
