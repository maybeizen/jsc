# Testing

See GOAL.md §11 and §21 for the full verification and coverage policy. This
document records the commands that **currently work**.

## Quick checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

## Coverage

Requires `cargo-llvm-cov` 0.9.2 (`cargo install cargo-llvm-cov --version 0.9.2 --locked`)
and the `llvm-tools-preview` component (installed via `rust-toolchain.toml`).

```sh
scripts/coverage.sh                 # combined workspace summary table
scripts/coverage.sh --html          # HTML report in target/llvm-cov/html
cargo llvm-cov --workspace --lib --summary-only
cargo llvm-cov --workspace --all-targets --json --summary-only
cargo llvm-cov --workspace --all-targets --lcov --output-path target/llvm-cov/lcov.info
cargo llvm-cov --workspace --all-targets --summary-only \
  --fail-uncovered-lines 0 --fail-uncovered-regions 0 --fail-uncovered-functions 0
```

Verified Week 1 behavior (`docs/research/week-01/coverage-and-ci.md`):
- Combined `--workspace --all-targets` collects subprocess profiles via
  `LLVM_PROFILE_FILE` (`target/jsc-%p-%8m.profraw`), already attributing
  `crates/cli/tests/cli.rs` execution to `crates/cli/src/main.rs` (3/3 lines,
  3/3 regions, 1/1 functions).
- Exact integer `--fail-uncovered-{lines,regions,functions} 0` avoids rounding
  `99.99%` to `100%` (`GOAL.md` §21); `--json` (`llvm.coverage.json.export`
  v3.1.0) exposes exact per-file counts for per-crate aggregation.
- `cargo-llvm-cov 0.9.2` does not provide `--fail-under-branches` or
  `--fail-uncovered-branches`.

### CI status

GitHub Actions `CI` (`.github/workflows/ci.yml`) is verified green on `dev`
(`ubuntu-24.04`, LLVM 23 via `apt.llvm.org`, `fmt` + `clippy + test` jobs).
Adding the CI coverage job, artifact upload, and action SHA pinning is proposed
in `docs/adr/0008-coverage-and-ci-strategy.md`.

### Known limitations

- **Branch coverage** with `cargo-llvm-cov` (`--branch`) injects
  `-Z coverage-options=branch` and fails on pinned stable `1.100.1` with exit
  status `101` (`error: the option Z is only accepted on the nightly compiler`).
  The pinned stable toolchain reports line, function, and region coverage only.
  Remediation (a dedicated pinned-nightly `--branch` CI job vs. documented
  waiver) is proposed in `docs/adr/0008-coverage-and-ci-strategy.md`.
- No `--fail-uncovered-*` or `--fail-under-*` thresholds are enforced in CI
  yet: the library crates contain no production logic. Gates are proposed in
  `ADR-0008` and activated with the first production code (`GOAL.md` §21.3).
- Coverage of generated native code is not measured by Rust source coverage;
  native execution fixtures will cover it (`GOAL.md` §21.1).

## Test directories

| Directory | Purpose |
|---|---|
| `tests/fixtures/` | JS input programs and expected outputs |
| `tests/differential/` | Node.js oracle comparisons (pinned Node version, TBD) |
| `tests/integration/` | Compile/link/run native executables |
| `tests/conformance/` | Pinned Test262 subset and manifest |
| `tests/stress/` | GC and long-running stress tests |

All are empty at the day-1 scaffold.
