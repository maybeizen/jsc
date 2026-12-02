# Week 2 Day 12: Project Configuration (`njc.toml`) Parsing and Discovery

## Summary

Implemented strict, zero-dependency `njc.toml` project configuration parsing, validation, and discovery in `crates/cli/src/config.rs`, together with unit tests in `crates/cli/tests/unit/config.rs`:

- **`crates/cli/src/config.rs`**:
  - Added `DEFAULT_CONFIG_FILENAME` (`"njc.toml"`), `ConfigError` (`Io`, `Parse`, `Validation` with `Display` and `std::error::Error`), `ProjectConfig` (`name`, `entry`, `output_dir`, `output_name`, `opt_level`), and `LoadedConfig` (`config_path`, `config_dir`, `config`, `resolve_entry()`, `resolve_output()`).
  - Implemented `parse_config_str(path: &Path, text: &str) -> Result<ProjectConfig, ConfigError>`:
    - Ignores blank lines and `#` comments outside double-quoted strings (including inline `#` comments after section headers and string values).
    - Supports `[project]` (`name`, `entry`) and `[build]` (`output-dir`, `output-name`, `optimization`) with strict 1-based line diagnostics for unclosed headers, trailing tokens, unknown/duplicate sections, keys before any section, missing `=`, unquoted/unterminated strings, unsupported/unterminated escapes (`\"`, `\\`, `\n`, `\r`, `\t` supported), unknown/duplicate keys, and invalid optimization values (`"0"` / `"debug"` -> `OptLevel::Debug`, `"2"` / `"release"` -> `OptLevel::Release`).
    - Validates that `project.entry` is present and non-empty, `build.output-dir` (when set) is non-empty (defaults to `out`), and `build.output-name` (when set) is non-empty and contains neither `/` nor `..`.
  - Implemented `load_config(explicit: Option<&Path>, cwd: &Path) -> Result<Option<LoadedConfig>, ConfigError>`:
    - Explicit paths resolve relative to `cwd` and require the file to exist and parse cleanly (`ConfigError::Io` on read failure).
    - Implicit discovery checks `cwd.join(DEFAULT_CONFIG_FILENAME)`, returning `Ok(None)` on `ErrorKind::NotFound` and `ConfigError::Io` on non-`NotFound` read errors.
- **`crates/cli/tests/unit/config.rs`**:
  - Added 10 unit tests covering `js-comp-test/njc.toml` via `include_str!`, default values, all 4 optimization profile spellings, comments/whitespace/escapes, entry/output path resolution (explicit name, entry file stem fallback, `"main"` fallback), explicit and implicit discovery, all `Io`/`Parse`/`Validation` error paths, and `Display`/`Error`/`Debug`/`Clone`/`PartialEq` implementations.

## Rationale

`Cargo.lock` intentionally includes no third-party TOML parser crate (`docs/research/week-02/day12-compiler-driver-and-cli.md` §2). A strict, zero-dependency parser for the Week 2 `njc.toml` schema keeps dependencies minimal while reporting exact 1-based line numbers for syntax and schema errors and resolving project paths cleanly relative to the directory containing `njc.toml`.

## Affected files

- Modified:
  - `crates/cli/src/config.rs`
- Created:
  - `crates/cli/tests/unit/config.rs`
  - `.agent-changes/2026-12-01-220600-day12-project-config/README.md`

## Verification

- `cargo test -p njc-cli --lib config::tests --locked`: **PASS** (`10 passed; 0 failed; 0 ignored`).
- `cargo clippy -p njc-cli --lib --tests --locked -- -D warnings`: **PASS** (0 warnings, 0 errors).
- `cargo fmt -p njc-cli --check`: **PASS** (no formatting diffs).
- `cargo +nightly-2026-11-25 llvm-cov -p njc-cli --lib --branch --json --summary-only -- config::tests`: **PASS — 100.0% coverage across all metrics on `crates/cli/src/config.rs`**:
  - Lines: `255 / 255` (`100.0%`)
  - Functions: `14 / 14` (`100.0%`)
  - Instantiations: `16 / 16` (`100.0%`)
  - Regions: `272 / 272` (`100.0%`)
  - Branches: `52 / 52` (`100.0%`)

## Outstanding issues

- None within `crates/cli/src/config.rs`. Integration with the compiler driver and public CLI flags is owned by other Week 2 Day 12 agents.
