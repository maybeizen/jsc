# Add stage-by-stage progress logging and success summaries to `njc`

## Summary

Added Cargo-style stage-by-stage compilation progress logging (`Parsing`,
`Analyzing`, `Lowering`, `Codegen`, `Emitting`, `Linking`), elapsed-time
success messages (`Finished ... in X.XXs` / `Checked ... in X.XXs`), and a
`-q` / `--quiet` flag to `njc build` and `njc check`. Exposed `CompileStage`,
`compile_with_observer`, and `check_source_with_observer` from `njc_cli::driver`
so driver progress reporting stays decoupled from terminal I/O.

## Rationale

Give developers clear, real-time visibility into each compiler stage and final
artifact status on stderr without polluting stdout for `--emit ir` / `--emit llvm-ir`.

## Affected files

- `crates/cli/src/driver.rs`
- `crates/cli/src/lib.rs`
- `crates/cli/src/cli.rs`
- `crates/cli/tests/unit/cli.rs`
- `crates/cli/tests/cli_e2e.rs`

## Verification

- Live playground runs (`njc build`, `njc build --release`, `njc check`) confirmed stage output and elapsed-time summaries.
- `cargo fmt --all --check`: pass
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: pass (0 warnings)
- `cargo build --workspace --locked` & `cargo build --workspace --release --locked`: pass
- `./scripts/coverage.sh` & `./scripts/coverage.sh --branch` (`nightly-2026-11-25`): 3868/3868 lines, 388/388 functions, 3780/3780 regions, 504/504 branches (miss=0 across 32 files).

## Outstanding issues

None.
