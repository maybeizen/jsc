# Week 1 research: coverage tooling and CI strategy

Recorded 2026-11-30 against repository `dev` (`4e8bcc839b45239d933f3f9cfbb2e451ac49ecd9`).
All command outputs and timings in **Part 1 (Verified facts)** are copied from
actual local and GitHub Actions executions. **Part 2 (Proposed decisions and
maintainer choices)** is kept strictly separate from verified facts.

References: `GOAL.md` §11, §13, §14, §19.2, §21; `docs/testing.md`;
`.github/workflows/ci.yml`; `scripts/coverage.sh`;
`docs/research/week-01/toolchain-compat.md`.

---

> Day 6 verified pinned-nightly branch instrumentation. See the [Day 6 measurements](day6-coverage-and-ci.md) for the current toolchain and counts.

## Part 1: Verified facts

### 1.1 GitHub Actions `CI` runs on `dev`

Command:

```sh
gh run list --limit 5 --json databaseId,displayTitle,workflowName,headBranch,event,status,conclusion,createdAt,updatedAt,headSha
```

Observed runs:

| Run ID | Branch | Event | Commit | Conclusion | Total elapsed | Cache state |
|---|---|---|---|---|---|---|
| `46348318081` | `dev` | `push` | `4e8bcc839b45` | `success` | `57s` | Warm (`Swatinem/rust-cache@v2`) |
| `46347300908` | `dev` | `push` | `a8e867fda196` | `success` | `1m27s` | Cold |

Per-job and per-step timing from `gh run view <id> --json jobs`:

| Job / Step | Run `46347300908` (cold) | Run `46348318081` (warm) |
|---|---:|---:|
| **`fmt` (total)** | **22s** | **21s** |
| `actions/checkout@v5` | 4s | 4s |
| `rustup show active-toolchain \|\| rustup toolchain install` | 13s | 11s |
| `cargo fmt --all --check` | <1s | <1s |
| **`clippy + test` (total)** | **85s** | **53s** |
| `actions/checkout@v5` | 1s | <1s |
| `Install LLVM 23` | 24s | 25s |
| `rustup show active-toolchain \|\| rustup toolchain install` | 11s | 10s |
| `Swatinem/rust-cache@v2` (restore) | 1s | 5s |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 17s | 1s |
| `cargo test --workspace --locked` | 17s | 2s |
| `cargo build --workspace --release --locked` | 6s | <1s |
| `Post Run Swatinem/rust-cache@v2` (save) | 4s | 6s |

#### Verified LLVM 23 install behavior on `ubuntu-24.04`

From `gh run view 46348318081 --log`:

1. `wget -qO llvm.sh https://apt.llvm.org/llvm.sh && sudo ./llvm.sh 23` adds:
   ```text
   deb https://apt.llvm.org/noble/  llvm-toolchain-noble-23 main
   ```
   and imports `https://apt.llvm.org/llvm-snapshot.gpg.key` to
   `/etc/apt/trusted.gpg.d/apt.llvm.org.asc`.
2. `llvm.sh 23` runs:
   ```text
   apt-get install -y clang-23 lldb-23 lld-23 clangd-23
   ```
   which also pulls in `libllvm23`, `llvm-23`, `llvm-23-dev`,
   `llvm-23-linker-tools`, `llvm-23-runtime`, and `llvm-23-tools` at package
   version:
   ```text
   1:23.1.6~++20261116013850+5b10d2d74929-1~exp1~20261116133903.98
   ```
   (Host CachyOS runs `23.1.5`; both satisfy `inkwell =0.11.0` with
   `llvm23-1-prefer-dynamic`.)
3. The subsequent workflow line `sudo apt-get install -y llvm-23-dev libpolly-23-dev libzstd-dev`
   installs `libpolly-23-dev` and `libzstd-dev` (`llvm-23-dev` is already
   installed by `llvm.sh`).
4. `/usr/lib/llvm-23/bin` is appended to `$GITHUB_PATH`, exposing `llvm-config`
   and `clang` to Cargo build scripts and tests.
5. **Observed operational details:**
   - `Install LLVM 23` dominates warm CI wall time (25s of 53s total, ~47%).
   - `llvm.sh` is downloaded unpinned over HTTPS without checksum verification
     and installs `lldb-23` and `clangd-23`, which CI does not use.
   - The `apt.llvm.org` noble-23 repository tracks moving `23.1.x` snapshots.

#### Verified gaps between `.github/workflows/ci.yml` and `GOAL.md` §13 / §21.3

| Requirement (`GOAL.md`) | Current `.github/workflows/ci.yml` | Status |
|---|---|---|
| Minimal permissions (§13) | Top-level `permissions: { contents: read }` | Compliant |
| Dependency caching by toolchain and lockfile (§13) | `Swatinem/rust-cache@v2` in `clippy + test` | Compliant (Rust only; LLVM apt and rustup uncached) |
| Pin action versions (§13) | Uses mutable major tags `actions/checkout@v5` and `Swatinem/rust-cache@v2` | **Gap:** not pinned to full commit SHAs |
| Reproducible/hardened tool setup (§13) | Executes unpinned `https://apt.llvm.org/llvm.sh` | **Gap:** unverified remote script + installs unnecessary `lldb-23`/`clangd-23` |
| Coverage checks and artifacts (§21.3) | No coverage job or artifact upload | **Gap:** missing `cargo-llvm-cov` job, per-crate summary, and zero-uncovered gate |
| Branch coverage policy (§21, §21.1) | Not configured in CI | **Gap:** awaiting ADR decision (pinned nightly job vs. documented waiver) |
| Native integration / debug+release generated binary tests (§13, §21.2) | Only `cargo test` + `cargo build --release` on scaffold | Expected later (no codegen/runtime executable pipeline yet) |
| Pinned conformance subset, scheduled fuzzing/stress/sanitizers (§13, §21.2, §21.3) | Not configured yet | Expected in later milestones |

---

### 1.2 Local `cargo-llvm-cov 0.9.2` verification

#### Tool versions

```text
$ rustc --version
rustc 1.100.1 (20ddd0171 2026-11-25)
$ cargo --version
cargo 1.100.1 (3acc79c0c 2026-11-05)
$ cargo llvm-cov --version
cargo-llvm-cov 0.9.2
$ "$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-cov" --version
LLVM (http://llvm.org/):
  LLVM version 23.1.5-rust-1.100.1-stable
  Optimized build.
$ "$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-profdata" --version
LLVM (http://llvm.org/):
  LLVM version 23.1.5-rust-1.100.1-stable
```

#### Combined workspace report (`--workspace --all-targets --summary-only`)

Command:

```sh
cargo llvm-cov --workspace --all-targets --summary-only
```

Actual summary output (exit code `0`):

```text
Filename                                                                     Regions    Missed Regions     Cover   Functions  Missed Functions  Executed       Lines      Missed Lines     Cover    Branches   Missed Branches     Cover
----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------
/run/media/maybeizen/External/projects/active/jsc/crates/cli/src/main.rs           3                 0   100.00%           1                 0   100.00%           3                 0   100.00%           0                 0         -
----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------
TOTAL                                                                              3                 0   100.00%           1                 0   100.00%           3                 0   100.00%           0                 0         -
```

Notes:
- The 10 library crates currently contain only doc comments and no executable
  items, so LLVM emits zero coverage regions for them.
- `crates/cli/src/main.rs` reaches 100.00% (3/3 regions, 1/1 functions, 3/3
  lines) solely through the integration tests in `crates/cli/tests/cli.rs`,
  which spawn the `njc` binary as a subprocess.
- `Branches` is `0 / 0 (-)` because branch instrumentation is not enabled on
  stable `1.100.1`.

#### Unit-test-only report (`--workspace --lib --summary-only`)

Command:

```sh
cargo llvm-cov --workspace --lib --summary-only
```

Actual summary output (exit code `0`):

```text
Filename                      Regions    Missed Regions     Cover   Functions  Missed Functions  Executed       Lines      Missed Lines     Cover    Branches   Missed Branches     Cover
-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------
-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------
TOTAL                               0                 0         -           0                 0         -           0                 0         -           0                 0         -
```

Notes:
- `--lib` excludes binary targets (`crates/cli/src/main.rs`) and integration
  test binaries (`tests/*.rs`).
- This confirms why `GOAL.md` §21.1 requires **both** a unit-only report and a
  combined unit+integration report: `--lib` isolates library unit coverage,
  while `--workspace --all-targets` captures binary/CLI and integration paths.

#### Machine-readable JSON report (`--json --summary-only`)

Command:

```sh
cargo llvm-cov --workspace --all-targets --json --summary-only
```

Actual output (exit code `0`):

```json
{"data":[{"files":[{"filename":"/run/media/maybeizen/External/projects/active/jsc/crates/cli/src/main.rs","summary":{"branches":{"count":0,"covered":0,"notcovered":0,"percent":0.0},"mcdc":{"count":0,"covered":0,"notcovered":0,"percent":0.0},"functions":{"count":1,"covered":1,"percent":100.0},"instantiations":{"count":2,"covered":1,"percent":50.0},"lines":{"count":3,"covered":3,"percent":100.0},"regions":{"count":3,"covered":3,"notcovered":0,"percent":100.0}}}],"totals":{"branches":{"count":0,"covered":0,"notcovered":0,"percent":0},"functions":{"count":1,"covered":1,"percent":100},"instantiations":{"count":2,"covered":1,"percent":50},"lines":{"count":3,"covered":3,"percent":100},"mcdc":{"count":0,"covered":0,"notcovered":0,"percent":0},"regions":{"count":3,"covered":3,"notcovered":0,"percent":100}}}],"type":"llvm.coverage.json.export","version":"3.1.0","cargo_llvm_cov":{"version":"0.9.2","manifest_path":"/run/media/maybeizen/External/projects/active/jsc/Cargo.toml"}}
```

Notes:
- Schema is `llvm.coverage.json.export` v3.1.0, augmented with
  `cargo_llvm_cov.{version, manifest_path}`.
- Provides exact integer counts (`count`, `covered`, `notcovered`) per file and
  in `totals` for `lines`, `regions`, `functions`, `branches`, `mcdc`, and
  `instantiations`.
- Enables deterministic per-crate aggregation (grouping `filename` under
  `crates/<crate>/src/`) and exact zero-uncovered checks without floating-point
  rounding (`GOAL.md` §21: "Never round 99.99% to 100%").

#### LCOV report (`--lcov --output-path`)

Command:

```sh
cargo llvm-cov --workspace --all-targets --lcov --output-path /tmp/njc-cov-test.lcov
```

Actual generated LCOV content (exit code `0`):

```text
SF:/run/media/maybeizen/External/projects/active/jsc/crates/cli/src/main.rs
FN:13,_RNvCs2poJc3vy8DE_3njc4main
FN:13,_RNvCsb1Tp5OhFh6c_3njc4main
FNDA:3,_RNvCs2poJc3vy8DE_3njc4main
FNDA:0,_RNvCsb1Tp5OhFh6c_3njc4main
FNF:1
FNH:1
DA:13,3
DA:14,3
DA:15,3
BRF:0
BRH:0
LF:3
LH:3
end_of_record
```

#### Threshold enforcement flags (`--fail-under-*` and `--fail-uncovered-*`)

Supported threshold flags verified via `cargo llvm-cov --help`:

```text
--fail-under-functions <MIN>
--fail-under-lines <MIN>
--fail-under-file-lines <MIN>
--fail-under-regions <MIN>
--fail-uncovered-lines <MAX>
--fail-uncovered-regions <MAX>
--fail-uncovered-functions <MAX>
```

Verified behaviors on the current workspace:
- `cargo llvm-cov --workspace --all-targets --summary-only --fail-under-lines 100 --fail-under-regions 100 --fail-under-functions 100` → exit code `0`.
- `cargo llvm-cov --workspace --all-targets --summary-only --fail-uncovered-lines 0 --fail-uncovered-regions 0 --fail-uncovered-functions 0` → exit code `0`.
- **Important finding:** `cargo-llvm-cov 0.9.2` does **not** expose
  `--fail-under-branches` or `--fail-uncovered-branches`. Any branch coverage
  gate must inspect the `--json` export (`branches.notcovered == 0`).
- **Exactness finding:** `--fail-uncovered-{lines,regions,functions} 0` checks
  exact integer counts rather than rounded percentages, directly satisfying
  `GOAL.md` §21 ("Never round 99.99% to 100%").

#### Direct verification of `--branch` on pinned stable `1.100.1`

Command 1 (environment inspection):

```sh
cargo llvm-cov show-env --sh --branch
```

Actual output (exit code `0`):

```text
warning: --branch option is unstable
info: cargo-llvm-cov currently setting cfg(coverage); you can opt-out it by passing --no-cfg-coverage
warning: --branch flag requires nightly toolchain; consider using `cargo +nightly llvm-cov`
export LLVM_PROFILE_FILE='/run/media/maybeizen/External/projects/active/jsc/target/jsc-%p-%8m.profraw'
export __CARGO_LLVM_COV_RUSTC_WRAPPER=1
export __CARGO_LLVM_COV_RUSTC_WRAPPER_RUSTFLAGS='-C instrument-coverage -Z coverage-options=branch --cfg=coverage'
...
```

Command 2 (execution on pinned stable `1.100.1`):

```sh
cargo llvm-cov --workspace --all-targets --branch --summary-only
```

Actual error output (exit code `101`):

```text
warning: --branch option is unstable
warning: --branch flag requires nightly toolchain; consider using `cargo +nightly llvm-cov`
error: the option `Z` is only accepted on the nightly compiler
error: 1 nightly option was parsed
  = help: consider switching to a nightly toolchain: `rustup default nightly`
  = note: for more information about Rust's stability policy, see <https://doc.rust-lang.org/book/appendix-07-nightly-rust.html#unstable-features>
...
error: could not compile `njc-codegen` (lib)
...
error: process didn't exit successfully: `.../cargo test ...` (exit status: 101)
```

Conclusion: `--branch` injects `-Z coverage-options=branch`, which is strictly
rejected by stable `rustc 1.100.1`. Branch coverage cannot be measured on the
pinned stable toolchain.

---

### 1.3 Subprocess profile collection (`LLVM_PROFILE_FILE`) and native-code boundary

#### How `cargo-llvm-cov` collects profiles from subprocesses

From `cargo llvm-cov show-env --export-prefix` (note: `--export-prefix` emits a
deprecation warning in `0.9.2`; `--sh` is the current flag):

```sh
export LLVM_PROFILE_FILE='/run/media/maybeizen/External/projects/active/jsc/target/jsc-%p-%8m.profraw'
export __CARGO_LLVM_COV_RUSTC_WRAPPER=1
export __CARGO_LLVM_COV_RUSTC_WRAPPER_RUSTFLAGS='-C instrument-coverage --cfg=coverage'
export CARGO_LLVM_COV=1
```

Mechanism:
1. `cargo-llvm-cov` sets `LLVM_PROFILE_FILE` with `%p` (process ID) and `%8m`
   (8-slot merged profile pool per binary signature) so concurrent test
   subprocesses write non-colliding `.profraw` files into the target directory.
2. When `crates/cli/tests/cli.rs` executes `Command::new(env!("CARGO_BIN_EXE_njc"))`,
   the child `njc` binary was compiled under `RUSTC_WRAPPER=cargo-llvm-cov`
   with `-C instrument-coverage` and inherits `LLVM_PROFILE_FILE` from the test
   runner's environment.
3. On normal process exit (including `clap` exit code `2` via `std::process::exit`),
   the LLVM profile runtime's `atexit` handler flushes the child's counters to
   `LLVM_PROFILE_FILE`, and `cargo-llvm-cov` merges all `.profraw` files with
   `llvm-profdata merge` before invoking `llvm-cov`.
4. **Requirement for future tests:** Integration tests that clear or sanitize
   child environments (`Command::env_clear()`) must explicitly forward
   `LLVM_PROFILE_FILE` whenever `CARGO_LLVM_COV` is set, or subprocess coverage
   will be silently lost.

#### Future native runtime artifacts (`njc-runtime`)

Once `njc build` links `njc-runtime` into generated native executables:
- **Unit tests in `crates/runtime`:** Instrumented automatically by
  `cargo-llvm-cov` like any other workspace crate.
- **Generated executables executing `njc-runtime` as a subprocess:** To measure
  runtime code exercised through generated JS binaries (`GOAL.md` §21.1:
  "Instrument native runtime artifacts as well as Rust test binaries where
  feasible; verify profile collection from generated executable subprocesses"):
  1. During coverage runs only (e.g., when `CARGO_LLVM_COV=1`), the runtime
     static library (`libnjc_runtime.a`) linked by `njc` must be built with
     `-C instrument-coverage` and linked with the matching LLVM profile runtime.
  2. The `njc` test harness must preserve `LLVM_PROFILE_FILE` when executing
     generated binaries.
  3. Because `rustc 1.100.1` bundles `llvm-profdata` 23.1.5 and the host/CI
     clang linker uses LLVM 23.1.x, profile format versions are compatible,
     though this must be explicitly verified in the Week 2 compile-and-run spike.
  4. Generated executables that terminate via `SIGABRT`/`SIGSEGV` or `_exit`
     will not flush `.profraw` via `atexit`; crash/abort paths must be covered
     by unit tests or explicit runtime tests.
  5. Normal (non-coverage) `njc build` outputs must **never** include coverage
     instrumentation.

#### Hard boundary: Rust source coverage vs. LLVM-generated machine code (`GOAL.md` §21.1)

`cargo-llvm-cov` instruments **Rust compiler/runtime source code only**. It does
**not** instrument or measure the x86-64 machine code that `njc-codegen` emits
from user JavaScript programs.

| Artifact | Measured by `cargo-llvm-cov`? | Required verification |
|---|---|---|
| Compiler crates (`frontend`, `semantics`, `ir`, `lowering`, `optimize`, `codegen`, `diagnostics`, `cli`) | Yes (lines, regions, functions; branches only on nightly) | Unit tests + CLI/pipeline integration tests + `cargo-llvm-cov` gate |
| Runtime & ABI (`runtime`, `runtime-abi`) | Yes (unit tests + opt-in instrumented native subprocesses) | Unit tests + GC/Miri/sanitizer tests + native execution subprocesses |
| First-party harness (`test-harness`) | Yes (`GOAL.md` §21.1: "Test the harness itself") | Unit tests of harness logic + `cargo-llvm-cov` gate |
| **Generated native JS executables (LLVM-emitted machine code)** | **No** | Native integration fixtures (debug & `--release`), Node.js differential oracle (`tests/differential/`), pinned Test262 conformance (`tests/conformance/`), GC stress tests (`tests/stress/`), and ELF/disassembly native verification (`GOAL.md` §11, §21.1) |

Per `GOAL.md` §21.1 and §21.3: **never equate 100% Rust source coverage with
ECMAScript conformance or generated-code correctness.**

---

## Part 2: Proposed decisions and open maintainer choices

The items below are **proposals**, not yet accepted policy. They are formalized
for review in [`docs/adr/0008-coverage-and-ci-strategy.md`](../../adr/0008-coverage-and-ci-strategy.md).

### Open maintainer choices

1. **Branch coverage strategy (`--branch` requires nightly):**
   - **Option A (Recommended):** Add a separate CI job pinned to a specific
     nightly date (`nightly-YYYY-MM-DD`, updated explicitly alongside toolchain
     updates) that runs `cargo +nightly-... llvm-cov --workspace --all-targets --branch --json`
     and checks `branches.notcovered == 0`. Keep all primary builds, tests, and
     line/region/function gates on pinned stable `1.100.1`.
   - **Option B (Waiver fallback):** Enforce 100% line, region, and function
     coverage on pinned stable `1.100.1` only, and record an explicit
     maintainer-approved limitation under `GOAL.md` §21.1 until Rust stabilizes
     `-Z coverage-options=branch`.
2. **When to turn on the CI coverage gate:**
   - **Option A (Recommended):** Enable `--fail-uncovered-lines 0 --fail-uncovered-regions 0 --fail-uncovered-functions 0`
     in CI immediately (already verified passing on the current scaffold) so
     every PR from Week 2 onward is gated from its first line of production
     code.
   - **Option B:** Add the CI coverage job in report-only mode during Week 1 and
     flip `--fail-uncovered-* 0` on when the first Week 2 production crate lands.
3. **CI supply-chain and speed hardening:**
   - Pin `actions/checkout` and `Swatinem/rust-cache` to full 40-character commit
     SHAs (with version comments) per `GOAL.md` §13.
   - Replace `wget https://apt.llvm.org/llvm.sh` with explicit `apt.llvm.org`
     source/key configuration installing only `clang-23`, `lld-23`,
     `llvm-23-dev`, `libpolly-23-dev`, and `libzstd-dev` (dropping unused
     `lldb-23` and `clangd-23`).
4. **Per-crate reporting and artifact retention:**
   - Run tests once via `cargo llvm-cov --no-report`, then emit terminal summary,
     `--json`, and `--lcov` via `cargo llvm-cov report`, run a small checked-in
     validator script over the JSON to print per-crate line/region/function
     tables and verify zero uncovered items per crate, and upload JSON/LCOV as
     CI artifacts (`actions/upload-artifact` SHA-pinned).
5. **Runtime subprocess instrumentation timing:**
   - Verify instrumented `libnjc_runtime.a` subprocess profile collection during
     the Week 2 compile-and-run spike before locking the exact linker flags in
     `scripts/coverage.sh`.
