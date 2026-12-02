# CLI verification audit and compiler playground (`js-comp-test/`)

## Summary

Audited the existing `njc` CLI (`crates/cli`), expanded process-level CLI
verification tests (`crates/cli/tests/cli.rs`), established the
`js-comp-test/` compiler playground (`main.js`, `njc.toml`, `README.md`,
`out/.gitkeep`), and updated `.gitignore` to ignore generated artifacts in
`js-comp-test/out/` while preserving `.gitkeep`.

## Rationale

Verify every currently implemented `njc` CLI flag and rejection path in debug
and release builds without introducing premature Day 12 placeholder subcommands
or config parsing, and provide a dedicated manual compilation playground for
upcoming Day 12 CLI integration.

## Affected files

- `.gitignore`
- `crates/cli/tests/cli.rs`
- `js-comp-test/main.js`
- `js-comp-test/njc.toml`
- `js-comp-test/README.md`
- `js-comp-test/out/.gitkeep`

## Verification

- `cargo build -p njc-cli --locked` and `cargo build -p njc-cli --release --locked`: pass
- Direct binary checks: `./target/debug/njc --version` (`njc 0.0.0`, exit 0), `./target/release/njc --help` (usage + flags, exit 0)
- `git check-ignore -v js-comp-test/out/main` (ignored) and `js-comp-test/out/.gitkeep` (negated/tracked)
- `cargo fmt --all --check`: pass
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: pass (0 warnings)
- `cargo test -p njc-cli --locked` and `--release --locked`: 5/5 passed in both debug and release
- `./scripts/test-coverage-gate.sh`: 20/20 self-tests pass
- `./scripts/coverage.sh` & `./scripts/coverage.sh --branch` (`nightly-2026-11-25`): 2989/2989 lines, 285/285 functions, 2830/2830 regions, 388/388 branches (miss=0 across 29 files)

## Outstanding issues

- `njc build`, `njc run`, `njc check`, input/output path handling, and `njc.toml`
  configuration parsing are not yet implemented and remain assigned to Day 12.
