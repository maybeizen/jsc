# Week 1 Day 4 Research: Branch Coverage Feasibility, Raw-Count Gate, and CI Hardening

Recorded 2026-11-30 on the NativeJS (`njc`) workspace (`rust-toolchain.toml` pinned to stable `1.100.1`).
All command outputs below are from actual local read-only checks and `gh api` queries.

References: `GOAL.md` §13, §21; `docs/adr/0008-coverage-and-ci-strategy.md`; `docs/research/week-01/coverage-and-ci.md`; `scripts/coverage.sh`; `scripts/test-coverage-gate.sh`; `.github/workflows/ci.yml`.

---

> Day 6 implemented the pinned nightly workflow and changed the production coverage denominator. See the [Day 6 measurements](day6-coverage-and-ci.md) for the current policy and results.

## 1. Local Toolchain & Branch Coverage Feasibility (Verified Facts)

### 1.1 Installed Rust Toolchains

Command (read-only):

```sh
rustup toolchain list
```

Actual output (exit code `0`):

```text
stable-x86_64-unknown-linux-gnu (default)
1.100.1-x86_64-unknown-linux-gnu (active)
```

- **Finding:** No nightly toolchain is installed locally. `rust-toolchain.toml` remains untouched on pinned stable `1.100.1` (`components = ["rustfmt", "clippy", "llvm-tools-preview"]`), per `GOAL.md` §4 ("Use stable Rust").
- **Python runtime:** `Python 3.14.10` is installed locally; PyYAML and Ruby are not installed.

### 1.2 Stable `1.100.1` Branch Coverage Behavior

As established in [`docs/research/week-01/coverage-and-ci.md`](./coverage-and-ci.md) (§1.2):

1. `cargo llvm-cov --workspace --all-targets --branch --summary-only` injects `-C instrument-coverage -Z coverage-options=branch --cfg=coverage` and fails immediately on stable `rustc 1.100.1` with exit code `101` (`error: the option Z is only accepted on the nightly compiler`).
2. Standard stable `cargo llvm-cov --workspace --all-targets --locked --json --summary-only` emits `llvm.coverage.json.export` v3.1.0 with `branches: { "count": 0, "covered": 0, "notcovered": 0, "percent": 0.0 }`.
3. `cargo-llvm-cov 0.9.2` does not expose `--fail-under-branches` or `--fail-uncovered-branches`; branch enforcement must inspect raw integer counts from the JSON export (`branches.notcovered == 0` / `branches.count - branches.covered == 0`).

---

## 2. Pinned-Nightly CI Job Design vs. Stable-Only Limitation

| Dimension | Option A: Dedicated Pinned-Nightly CI Job (`coverage-branch`) | Option B: Stable-Only with Documented Limitation (Current Active Policy) |
|---|---|---|
| **Primary toolchain** | Stable `1.100.1` (unchanged for all builds, tests, and line/function/region gates) | Stable `1.100.1` only |
| **Branch instrumentation** | Runs `cargo +nightly-YYYY-MM-DD llvm-cov --workspace --all-targets --locked --branch --no-report` in an isolated CI job | Unavailable on stable (`-Z coverage-options=branch` is unstable) |
| **Gate mechanism** | Reuses `./scripts/coverage.sh --check-json target/llvm-cov/branch-summary.json`, which automatically enforces `branches missed == 0` whenever `branches.count > 0` | `./scripts/coverage.sh` explicitly prints `branches: unavailable (requires nightly toolchain)` and never claims 100% branch coverage |
| **Operational trade-off** | Requires periodically bumping `nightly-YYYY-MM-DD` and adding `llvm-tools-preview` for that nightly; occasional nightly ICE/crate breakage possible | Zero nightly maintenance risk; compound boolean / short-circuit branches remain unmeasured by LLVM until nightly job is enabled or `-Z coverage-options=branch` stabilizes |
| **Compliance with `GOAL.md` §21** | Full line, function, region, and branch measurement | Compliant with §21.1 ("do not invent unsupported command flags or report branch coverage when it is unavailable") |

### Ready-to-Enable Pinned-Nightly CI Job Blueprint

When the maintainer approves Option A from ADR 0008, the following isolated job can be added to `.github/workflows/ci.yml` without modifying `rust-toolchain.toml` or `scripts/coverage.sh`:

```yaml
  coverage-branch:
    name: coverage-branch (pinned nightly)
    runs-on: ubuntu-24.04
    env:
      NIGHTLY_TOOLCHAIN: "nightly-2026-11-30"
    steps:
      - uses: actions/checkout@fbc6f3992d24b796d5a048ff273f7fcc4a7b6c09 # v5.1.0
      # ... same minimal LLVM 23 apt setup ...
      - run: |
          rustup toolchain install "$NIGHTLY_TOOLCHAIN" --profile minimal --component llvm-tools-preview
      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
        with:
          key: coverage-branch-${{ env.NIGHTLY_TOOLCHAIN }}
      - uses: taiki-e/install-action@073e1fd0bc889c9aee68dbaaa927cde1b5653a83 # v2.90.11
        with:
          tool: cargo-llvm-cov@0.9.2
      - run: |
          mkdir -p target/llvm-cov
          cargo +"$NIGHTLY_TOOLCHAIN" llvm-cov --workspace --all-targets --locked --branch --no-report
          cargo +"$NIGHTLY_TOOLCHAIN" llvm-cov report --json --summary-only --output-path target/llvm-cov/branch-summary.json
          ./scripts/coverage.sh --check-json target/llvm-cov/branch-summary.json
```

`scripts/coverage.sh --check-json` already supports both modes seamlessly:
- When `branches.count == 0` (stable), it prints `branches: unavailable (requires nightly toolchain)`.
- When `branches.count > 0` (nightly `--branch`), it prints `branches: <cov>/<tot> (miss=<miss>)` and fails the gate if `miss != 0`.

---

## 3. Day 4 Coverage Gate & CI Hardening Summary

### 3.1 `scripts/coverage.sh` & `scripts/test-coverage-gate.sh`

- **Single test pass, multiple outputs:** Runs `cargo llvm-cov --workspace --all-targets --locked --no-report` once, then emits:
  - Human-readable summary table (`cargo llvm-cov report`),
  - Machine-readable JSON (`target/llvm-cov/summary.json`),
  - LCOV (`target/llvm-cov/lcov.info`).
- **Raw integer enforcement (no rounding):** Embedded `python3` verifier validates exact integer counts (`missed = count - covered`, cross-checked against `notcovered` where present) for `lines`, `functions`, and `regions` across every first-party production file in `crates/*/src/**/*.rs` (excluding `tests/` and third-party dependencies).
- **Uninstrumented production file detection:** Scans `crates/*/src/**/*.rs` (stripping line/block comments, string literals, and `#[cfg(test)]` items) for non-test `fn` definitions, plus always requiring `crates/cli/src/main.rs`, and fails if any expected production file is missing or has zero instrumented lines/functions in the JSON report.
- **Separate unit-test mode (`--unit`):** Runs `cargo llvm-cov --workspace --lib --bins --locked --no-report`, emits `target/llvm-cov/unit-summary.json`, and prints the per-crate raw integer report without failing on integration-only binary paths (per `GOAL.md` §21.1).
- **Self-test (`scripts/test-coverage-gate.sh`):** Verifies 7 synthetic scenarios via `--check-json` in a temporary directory cleaned up on exit (passing 100% + excluded test/dep files, failing `99.99%` / `9999/10000` even with `percent: 100.0`, failing missed function, failing missed region, failing missing/uninstrumented `crates/cli/src/main.rs`, passing nightly 0-missed branches, failing nightly 1-missed branch).

### 3.2 `.github/workflows/ci.yml` Hardening & Pinned Action SHAs

All third-party actions were resolved via `gh api` on 2026-11-30 and pinned to full 40-character commit SHAs:

| Action | Tag | Verified 40-char Commit SHA |
|---|---|---|
| `actions/checkout` | `v5.1.0` (`v5`) | `fbc6f3992d24b796d5a048ff273f7fcc4a7b6c09` |
| `Swatinem/rust-cache` | `v2.9.3` (`v2`, dereferenced from annotated tag `e9d7b9f1...`) | `d1527c8f67ef9af357290475d4af4b0fab8f12e0` |
| `taiki-e/install-action` | `v2.90.11` (`v2`) | `073e1fd0bc889c9aee68dbaaa927cde1b5653a83` |
| `actions/upload-artifact` | `v4.6.2` (`v4`) | `ea165f8d65b6e75b540449e92b4886f43607fa02` |

Additional CI upgrades:
- Retained minimal top-level `permissions: { contents: read }`.
- Replaced unpinned `wget https://apt.llvm.org/llvm.sh` with explicit `apt.llvm.org` noble-23 keyring/source configuration installing only `clang-23`, `lld-23`, `llvm-23-dev`, `libpolly-23-dev`, and `libzstd-dev` (dropping unused `lldb-23` and `clangd-23`).
- `check` job verifies `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo build --workspace --locked` (debug), `cargo build --workspace --release --locked` (release), and `cargo test --workspace --locked`.
- New `coverage` job installs `cargo-llvm-cov@0.9.2` via `taiki-e/install-action`, runs `./scripts/test-coverage-gate.sh`, `./scripts/coverage.sh --unit`, and `./scripts/coverage.sh`, and uploads `target/llvm-cov/{summary.json,unit-summary.json,lcov.info}` as workflow artifacts.
- Workflow validation note: no PyYAML or Ruby YAML parser is installed locally; `.github/workflows/ci.yml` was validated structurally with `python3` (zero tabs, all 7 `uses:` entries SHA-pinned to 40 hex characters, all required commands and permissions present).
