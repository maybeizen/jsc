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
scripts/coverage.sh                 # summary table
scripts/coverage.sh --html          # HTML report in target/llvm-cov/html
```

### Known limitations

- **Branch coverage** with cargo-llvm-cov requires a nightly toolchain
  (`--branch`). The pinned stable toolchain reports line, function and region
  coverage only. Remediation (e.g. a separate nightly coverage job) is to be
  decided in an ADR before the first coverage gate.
- No `--fail-under` thresholds are set yet: the crates contain no production
  logic, so percentages are not meaningful. Gates are introduced with the first
  production code (GOAL.md §21.3).
- Coverage of generated native code is not measured by Rust source coverage;
  native execution fixtures will cover it (GOAL.md §21.1).

## Test directories

| Directory | Purpose |
|---|---|
| `tests/fixtures/` | JS input programs and expected outputs |
| `tests/differential/` | Node.js oracle comparisons (pinned Node version, TBD) |
| `tests/integration/` | Compile/link/run native executables |
| `tests/conformance/` | Pinned Test262 subset and manifest |
| `tests/stress/` | GC and long-running stress tests |

All are empty at the day-1 scaffold.
