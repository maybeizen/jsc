# Day 6 coverage and CI measurements

Measured 2026-11-30 on Linux x86-64 in a detached worktree at
`5bc0b7ba7b731e5fe50b2312da3a7bb337b6107b`. See the
[Week 1 closeout](../../reviews/week-01-acceptance.md#17-day-6-closeout--2026-11-30)
for GitHub Actions evidence.

## Toolchains and instrumentation

| Component | Verified version |
|---|---|
| Stable Rust and bundled coverage tools | Rust `1.100.1` (`20ddd0171`), LLVM `23.1.5` |
| Nightly Rust and bundled coverage tools | `nightly-2026-11-25`, Rust `1.102.0-nightly` (`739adecd4`), LLVM `23.1.6` |
| System LLVM and Clang used for native ELF | `23.1.5` |
| Coverage runner | `cargo-llvm-cov 0.9.2` |
| Node.js oracle | `v26.13.1` |

The [dated manifest](https://static.rust-lang.org/dist/2026-11-25/channel-rust-nightly.toml)
listed `llvm-tools-preview` as available for `x86_64-unknown-linux-gnu`.
`cargo +nightly-2026-11-25 llvm-cov show-env --branch` showed
`-C instrument-coverage -Z coverage-options=branch --cfg=coverage --cfg=coverage_nightly`.
The same branch request under stable failed with exit `101` because stable
rejects the nightly `-Z` option. See the [cargo-llvm-cov branch option](https://github.com/taiki-e/cargo-llvm-cov/blob/v0.9.2/docs/cargo-llvm-cov.txt).

The validator sums raw LLVM export counts across production source files.
It checks zero missed lines, functions, and regions and requires a positive
workspace branch denominator and zero missed branches in nightly mode. JSON
and LCOV use coverage tools bundled with each Rust toolchain. The stable
production pin remains in `rust-toolchain.toml`.

## Raw production coverage

Counts are covered/total. Stable and nightly combined line, function, and
region counts agreed across all 11 executable production files. Other
workspace crates had no executable production source in this milestone.

| Crate | Stable unit lines | Stable unit functions | Stable unit regions | Combined lines | Combined functions | Combined regions | Nightly combined branches |
|---|---:|---:|---:|---:|---:|---:|---:|
| `cli` | 0/3 | 0/1 | 0/3 | 3/3 | 1/1 | 3/3 | 0/0 |
| `codegen` | 241/250 | 34/34 | 213/221 | 250/250 | 34/34 | 221/221 | 16/16 |
| `test-harness` | 731/731 | 73/73 | 683/683 | 731/731 | 73/73 | 683/683 | 84/84 |
| **Workspace** | **972/984** | **107/108** | **896/907** | **984/984** | **108/108** | **907/907** | **100/100** |

The CLI integration suite exercises the executable entry point and checks
output and exit behavior. The native compilation integration suite exercises
the real link driver's nonzero exit path, checks the captured diagnostics,
and verifies stale output removal. These paths account for all remaining
unit-only misses (12 lines, 1 function, and 11 regions).

The earlier implementation counted private inline unit-test bodies in
production source files. The first nightly run reported 122/142 branches,
including false paths of test assertions. Day 6 moved those child modules
under `crates/*/tests/unit/`, leaving every production source file in scope.
The Day 5 and Day 6 denominators therefore cover different sets of source
lines. The workspace retry test exercises the same implementation as the
public constructor, including the bounded collision path.

## Reproduction

```sh
./scripts/test-coverage-gate.sh
./scripts/coverage.sh --unit
./scripts/coverage.sh
./scripts/coverage.sh --branch
./scripts/coverage.sh --check-json target/llvm-cov/summary.json
./scripts/coverage.sh --branch --check-json target/llvm-cov-branch/summary.json
```

All 14 self-tests passed. Stable combined and nightly branch runs were
repeated after planting an invalid `.profraw` file in each runner's profile
directory. Both removed the planted file before measuring and produced
byte-identical JSON summaries. The unit report was repeated immediately
after combined coverage and also produced byte-identical JSON.

`actionlint` 1.7.12 passed. The CI job uses `ubuntu-24.04`, the exact Node
pin in `.nvmrc`, the dated Rust nightly and its bundled coverage component,
and SHA-pinned actions. The nightly gate is manual during Week 1.
