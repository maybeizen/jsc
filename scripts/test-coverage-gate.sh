#!/usr/bin/env bash
# Controlled self-test of scripts/coverage.sh --check-json (GOAL.md §21).
#
# Uses temporary synthetic LLVM coverage JSON reports (cleaned up on exit)
# to verify that the raw-count coverage gate:
#   1. PASSES when all expected production files have 0 missed lines/functions/regions
#      (and ignores third-party / integration test files with uncovered lines).
#   2. FAILS on 99.99% line coverage (9999/10000, 1 missed) — no rounding to 100%.
#   3. FAILS on a missed function.
#   4. FAILS on a missed region.
#   5. FAILS when an expected production file is missing/uninstrumented.
#   6. Enforces branches when branch instrumentation is present (nightly), and
#      explicitly prints "branches: unavailable (requires nightly toolchain)" when 0.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
COVERAGE_SCRIPT="$REPO_ROOT/scripts/coverage.sh"

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/njc-coverage-gate-test.XXXXXX")"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT

# Generate all synthetic JSON fixtures dynamically against the workspace's
# current expected production files so the self-test stays valid as crates grow.
python3 - "$REPO_ROOT" "$TMP_DIR" <<'PYEOF'
import json
import re
import sys
from pathlib import Path

repo_root = Path(sys.argv[1]).resolve()
tmp_dir = Path(sys.argv[2])

# Discover all crates/*/src/**/*.rs files so synthetic passing reports include
# every active production file in the workspace.
all_prod_files = sorted(
    (repo_root / "crates").glob("*/src/**/*.rs")
)
if not all_prod_files:
    print("error: no files found under crates/*/src/**/*.rs", file=sys.stderr)
    sys.exit(1)


def make_file_entry(
    path: str,
    lines_cnt: int = 10,
    lines_cov: int = 10,
    fn_cnt: int = 2,
    fn_cov: int = 2,
    reg_cnt: int = 12,
    reg_cov: int = 12,
    reg_notcov: int | None = None,
    br_cnt: int = 0,
    br_cov: int = 0,
    br_notcov: int | None = None,
    fake_line_percent: float | None = None,
) -> dict:
    if reg_notcov is None:
        reg_notcov = reg_cnt - reg_cov
    if br_notcov is None:
        br_notcov = br_cnt - br_cov
    line_pct = (
        fake_line_percent
        if fake_line_percent is not None
        else (100.0 * lines_cov / lines_cnt if lines_cnt else 0.0)
    )
    return {
        "filename": path,
        "summary": {
            "branches": {
                "count": br_cnt,
                "covered": br_cov,
                "notcovered": br_notcov,
                "percent": (100.0 * br_cov / br_cnt) if br_cnt else 0.0,
            },
            "functions": {
                "count": fn_cnt,
                "covered": fn_cov,
                "percent": (100.0 * fn_cov / fn_cnt) if fn_cnt else 0.0,
            },
            "lines": {
                "count": lines_cnt,
                "covered": lines_cov,
                "percent": line_pct,
            },
            "regions": {
                "count": reg_cnt,
                "covered": reg_cov,
                "notcovered": reg_notcov,
                "percent": (100.0 * reg_cov / reg_cnt) if reg_cnt else 0.0,
            },
        },
    }


def write_report(name: str, files: list[dict]) -> None:
    payload = {
        "data": [{"files": files, "totals": {}}],
        "type": "llvm.coverage.json.export",
        "version": "3.1.0",
    }
    (tmp_dir / name).write_text(json.dumps(payload, indent=2), encoding="utf-8")


# 1. Passing report (0 missed lines/functions/regions + excluded test/dep files with misses).
passing_files = [make_file_entry(str(p)) for p in all_prod_files]
passing_files.append(
    make_file_entry(
        str(repo_root / "crates" / "cli" / "tests" / "cli.rs"),
        lines_cnt=10,
        lines_cov=5,
        fn_cnt=2,
        fn_cov=1,
        reg_cnt=10,
        reg_cov=5,
    )
)
passing_files.append(
    make_file_entry(
        "/home/runner/.cargo/registry/src/example-dep/src/lib.rs",
        lines_cnt=100,
        lines_cov=10,
        fn_cnt=10,
        fn_cov=1,
        reg_cnt=100,
        reg_cov=10,
    )
)
write_report("pass.json", passing_files)

# 2. Fail on 99.99% lines (9999/10000, 1 missed; even with percent=100.0 rounding).
fail_9999 = [make_file_entry(str(p)) for p in all_prod_files]
fail_9999[0] = make_file_entry(
    str(all_prod_files[0]),
    lines_cnt=10000,
    lines_cov=9999,
    fake_line_percent=100.0,
)
write_report("fail_9999_lines.json", fail_9999)

# 3. Fail on missed function (1/2 functions covered).
fail_fn = [make_file_entry(str(p)) for p in all_prod_files]
fail_fn[0] = make_file_entry(str(all_prod_files[0]), fn_cnt=2, fn_cov=1)
write_report("fail_missed_function.json", fail_fn)

# 4. Fail on missed region (99/100 regions covered).
fail_reg = [make_file_entry(str(p)) for p in all_prod_files]
fail_reg[0] = make_file_entry(str(all_prod_files[0]), reg_cnt=100, reg_cov=99)
write_report("fail_missed_region.json", fail_reg)

# 5. Fail on missing/uninstrumented expected production file (drop crates/cli/src/main.rs).
cli_main = (repo_root / "crates" / "cli" / "src" / "main.rs").resolve()
fail_missing = [
    make_file_entry(str(p))
    for p in all_prod_files
    if p.resolve() != cli_main
]
write_report("fail_missing_file.json", fail_missing)

# 6. Nightly branch coverage pass (0 missed branches) and fail (1 missed branch).
nightly_pass = [
    make_file_entry(str(p), br_cnt=4, br_cov=4, br_notcov=0)
    for p in all_prod_files
]
write_report("pass_nightly_branches.json", nightly_pass)

nightly_fail = [
    make_file_entry(str(p), br_cnt=4, br_cov=4, br_notcov=0)
    for p in all_prod_files
]
nightly_fail[0] = make_file_entry(
    str(all_prod_files[0]), br_cnt=4, br_cov=3, br_notcov=1
)
write_report("fail_nightly_branches.json", nightly_fail)

# 7. Synthetic workspace verifying Rust char/byte-char literal stripping ('"', '{', '}', '\'', '\x..', '\u{..}', b'"')
#    while preserving lifetimes ('a) and #[cfg(test)] brace balancing.
char_repo = tmp_dir / "char_lit_repo"
lexer_src = char_repo / "crates" / "lexer" / "src" / "lib.rs"
consts_src = char_repo / "crates" / "consts" / "src" / "lib.rs"
lexer_src.parent.mkdir(parents=True, exist_ok=True)
consts_src.parent.mkdir(parents=True, exist_ok=True)

lexer_src.write_text(
    """
pub const QUOTE: char = '"';
pub const LBRACE: char = '{';
pub const RBRACE: char = '}';
pub const ESC_QUOTE: char = '\\'';
pub const HEX_QUOTE: char = '\\x22';
pub const UNI_BRACE: char = '\\u{7b}';
pub const BYTE_QUOTE: u8 = b'"';

#[cfg(test)]
mod tests {
    fn test_only_helper() {
        let _ = ('"', '{', '}', '\\'', '\\x22', '\\u{7d}', b'"');
    }
}

pub fn lex<'a>(input: &'a str) -> &'a str {
    let _ = ('"', b'"');
    input
}
""",
    encoding="utf-8",
)

consts_src.write_text(
    """
pub const ONLY_QUOTE: char = '"';

#[cfg(test)]
mod tests {
    fn test_only_fn() {
        let _ = ('{', '}', '"', b'"');
    }
}
""",
    encoding="utf-8",
)

# Report including lexer (expected) and omitting consts (const-only + cfg(test)): must PASS.
write_report(
    "pass_char_literals.json",
    [make_file_entry(str(lexer_src))],
)
# Report omitting lexer (which has a real fn after char literals & cfg(test)): must FAIL.
write_report(
    "fail_char_literals_missing_lexer.json",
    [make_file_entry(str(consts_src))],
)

# Both declarations and file-level test code lack production function bodies.
signature_repo = tmp_dir / "signature_repo"
signature_sources = {
    "declarations.rs": "pub trait Clock { fn time(&self) -> u64; }\n",
    "testing.rs": "#![allow(dead_code)]\n#![cfg(test)]\nfn support() {}\n",
    "raw.rs": "pub fn r#gen() {}\n",
    "generic.rs": """
pub fn collect<T: Iterator<Item = u8>>(input: T) -> Vec<u8> {
    input.collect()
}
""",
}
signature_src = signature_repo / "crates" / "runtime" / "src"
signature_src.mkdir(parents=True)
for name, source in signature_sources.items():
    (signature_src / name).write_text(source, encoding="utf-8")
raw_entry = make_file_entry(str(signature_src / "raw.rs"))
generic_entry = make_file_entry(str(signature_src / "generic.rs"))
write_report("pass_signature_discovery.json", [raw_entry, generic_entry])
write_report("fail_missing_raw_function.json", [generic_entry])
write_report("fail_missing_nested_generics.json", [raw_entry])
PYEOF

pass_count=0

assert_pass() {
    local label="$1"
    local json_file="$2"
    local expected_substr="$3"
    local output
    if ! output="$("$COVERAGE_SCRIPT" --check-json "$json_file" 2>&1)"; then
        echo "FAIL [$label]: expected exit 0, got non-zero" >&2
        echo "$output" >&2
        exit 1
    fi
    if [[ -n "$expected_substr" ]] && [[ "$output" != *"$expected_substr"* ]]; then
        echo "FAIL [$label]: expected output to contain '$expected_substr'" >&2
        echo "$output" >&2
        exit 1
    fi
    echo "PASS [$label]"
    pass_count=$((pass_count + 1))
}

assert_fail() {
    local label="$1"
    local json_file="$2"
    local expected_substr="$3"
    local output
    set +e
    output="$("$COVERAGE_SCRIPT" --check-json "$json_file" 2>&1)"
    local rc=$?
    set -e
    if [[ "$rc" -eq 0 ]]; then
        echo "FAIL [$label]: expected non-zero exit, got 0" >&2
        echo "$output" >&2
        exit 1
    fi
    if [[ -n "$expected_substr" ]] && [[ "$output" != *"$expected_substr"* ]]; then
        echo "FAIL [$label]: expected output to contain '$expected_substr'" >&2
        echo "$output" >&2
        exit 1
    fi
    echo "PASS [$label] (correctly failed with exit $rc)"
    pass_count=$((pass_count + 1))
}

assert_pass \
    "100% raw counts + stable branches unavailable" \
    "$TMP_DIR/pass.json" \
    "branches: unavailable (requires nightly toolchain)"

assert_fail \
    "99.99% lines (9999/10000, 1 missed, no rounding)" \
    "$TMP_DIR/fail_9999_lines.json" \
    "UNCOVERED lines"

assert_fail \
    "missed function" \
    "$TMP_DIR/fail_missed_function.json" \
    "UNCOVERED functions"

assert_fail \
    "missed region" \
    "$TMP_DIR/fail_missed_region.json" \
    "UNCOVERED regions"

assert_fail \
    "uninstrumented expected production file" \
    "$TMP_DIR/fail_missing_file.json" \
    "UNINSTRUMENTED production file"

assert_pass \
    "nightly branch coverage 0 missed" \
    "$TMP_DIR/pass_nightly_branches.json" \
    "miss=0)"

assert_fail \
    "nightly branch coverage 1 missed" \
    "$TMP_DIR/fail_nightly_branches.json" \
    "UNCOVERED branches"

assert_branch_json_pass() {
    local label="$1"
    local json_file="$2"
    local expected_substr="$3"
    local output
    if ! output="$("$COVERAGE_SCRIPT" --branch --check-json "$json_file" 2>&1)"; then
        echo "FAIL [$label]: expected exit 0, got non-zero" >&2
        echo "$output" >&2
        exit 1
    fi
    if [[ -n "$expected_substr" ]] && [[ "$output" != *"$expected_substr"* ]]; then
        echo "FAIL [$label]: expected output to contain '$expected_substr'" >&2
        echo "$output" >&2
        exit 1
    fi
    echo "PASS [$label]"
    pass_count=$((pass_count + 1))
}

assert_branch_json_fail() {
    local label="$1"
    local json_file="$2"
    local expected_substr="$3"
    local output
    set +e
    output="$("$COVERAGE_SCRIPT" --branch --check-json "$json_file" 2>&1)"
    local rc=$?
    set -e
    if [[ "$rc" -eq 0 ]]; then
        echo "FAIL [$label]: expected non-zero exit, got 0" >&2
        echo "$output" >&2
        exit 1
    fi
    if [[ -n "$expected_substr" ]] && [[ "$output" != *"$expected_substr"* ]]; then
        echo "FAIL [$label]: expected output to contain '$expected_substr'" >&2
        echo "$output" >&2
        exit 1
    fi
    echo "PASS [$label] (correctly failed with exit $rc)"
    pass_count=$((pass_count + 1))
}

assert_branch_pin_fail() {
    local label="$1"
    local repo_dir="$2"
    local expected_substr="$3"
    local output
    set +e
    output="$(NJC_COVERAGE_REPO_ROOT="$repo_dir" "$COVERAGE_SCRIPT" --branch 2>&1)"
    local rc=$?
    set -e
    if [[ "$rc" -eq 0 ]]; then
        echo "FAIL [$label]: expected non-zero exit, got 0" >&2
        echo "$output" >&2
        exit 1
    fi
    if [[ -n "$expected_substr" ]] && [[ "$output" != *"$expected_substr"* ]]; then
        echo "FAIL [$label]: expected output to contain '$expected_substr'" >&2
        echo "$output" >&2
        exit 1
    fi
    echo "PASS [$label] (correctly failed with exit $rc)"
    pass_count=$((pass_count + 1))
}

assert_branch_json_pass \
    "branch mode: all branches covered" \
    "$TMP_DIR/pass_nightly_branches.json" \
    "0 missed branches"

assert_branch_json_fail \
    "branch mode: branch total 0 fails" \
    "$TMP_DIR/pass.json" \
    "UNINSTRUMENTED branches: workspace branch total is 0"

assert_branch_json_fail \
    "branch mode: missed branch fails" \
    "$TMP_DIR/fail_nightly_branches.json" \
    "UNCOVERED branches"

mkdir -p "$TMP_DIR/missing_pin_repo/scripts"
assert_branch_pin_fail \
    "branch mode: missing nightly pin fails" \
    "$TMP_DIR/missing_pin_repo" \
    "missing nightly pin file"

mkdir -p "$TMP_DIR/malformed_pin_repo/scripts"
printf 'nightly-latest\n' > "$TMP_DIR/malformed_pin_repo/scripts/coverage-nightly.pin"
assert_branch_pin_fail \
    "branch mode: malformed nightly pin fails" \
    "$TMP_DIR/malformed_pin_repo" \
    "malformed nightly pin"

NJC_COVERAGE_REPO_ROOT="$TMP_DIR/char_lit_repo" assert_pass \
    "char/byte-char literals + lifetimes + cfg(test) discovery pass" \
    "$TMP_DIR/pass_char_literals.json" \
    "expected production files checked: 1"

NJC_COVERAGE_REPO_ROOT="$TMP_DIR/char_lit_repo" assert_fail \
    "char/byte-char literals do not hide missing production file" \
    "$TMP_DIR/fail_char_literals_missing_lexer.json" \
    "UNINSTRUMENTED production file missing from coverage JSON: crates/lexer/src/lib.rs"

NJC_COVERAGE_REPO_ROOT="$TMP_DIR/signature_repo" assert_pass \
    "declarations and test-only files do not enter the gate" \
    "$TMP_DIR/pass_signature_discovery.json" \
    "expected production files checked: 2"

NJC_COVERAGE_REPO_ROOT="$TMP_DIR/signature_repo" assert_fail \
    "raw function names require production coverage" \
    "$TMP_DIR/fail_missing_raw_function.json" \
    "UNINSTRUMENTED production file missing from coverage JSON: crates/runtime/src/raw.rs"

NJC_COVERAGE_REPO_ROOT="$TMP_DIR/signature_repo" assert_fail \
    "nested generic bounds require production coverage" \
    "$TMP_DIR/fail_missing_nested_generics.json" \
    "UNINSTRUMENTED production file missing from coverage JSON: crates/runtime/src/generic.rs"

# Simulate cargo failing before report generation without compiling any crates.
mkdir -p "$TMP_DIR/failing_cargo"
printf '#!/bin/sh\nexit 73\n' > "$TMP_DIR/failing_cargo/cargo"
chmod +x "$TMP_DIR/failing_cargo/cargo"

assert_failed_run_clears_artifacts() {
    local mode="$1"
    local repo="$TMP_DIR/failed-${mode#--}"
    local stable_reports="$repo/target/llvm-cov"
    local branch_reports="$repo/target/llvm-cov-branch"
    local stable_elf="$repo/target/llvm-cov-target/debug/njc-native-coverage"
    local branch_elf="$branch_reports/llvm-cov-target/debug/njc-native-coverage"
    mkdir -p "$repo/scripts" "$stable_reports" "$branch_reports" "$stable_elf" "$branch_elf"
    cp "$REPO_ROOT/scripts/coverage-nightly.pin" "$repo/scripts/"
    touch "$stable_reports/"{unit-summary.json,summary.json,lcov.info} \
        "$branch_reports/"{summary.json,lcov.info} "$stable_elf/native_runtime_abi-a" \
        "$branch_elf/native_runtime_abi-a"

    local -a args=() removed=() preserved=()
    case "$mode" in
        --unit)
            args=(--unit)
            removed=("$stable_reports/unit-summary.json" "$stable_elf")
            preserved=("$stable_reports/"{summary.json,lcov.info} "$branch_reports/"{summary.json,lcov.info} "$branch_elf")
            ;;
        --branch)
            args=(--branch)
            removed=("$branch_reports/"{summary.json,lcov.info} "$branch_elf")
            preserved=("$stable_reports/"{unit-summary.json,summary.json,lcov.info} "$stable_elf")
            ;;
        combined)
            removed=("$stable_reports/"{summary.json,lcov.info} "$stable_elf")
            preserved=("$stable_reports/unit-summary.json" "$branch_reports/"{summary.json,lcov.info} "$branch_elf")
            ;;
    esac
    local status=0 path
    PATH="$TMP_DIR/failing_cargo:$PATH" NJC_COVERAGE_REPO_ROOT="$repo" \
        "$COVERAGE_SCRIPT" "${args[@]}" > "$repo/run.log" 2>&1 || status=$?
    if [[ "$status" -ne 73 ]]; then
        echo "FAIL [$mode cleanup]: expected simulated cargo failure, got $status" >&2
        cat "$repo/run.log" >&2
        exit 1
    fi
    for path in "${removed[@]}"; do
        if [[ -e "$path" ]]; then
            echo "FAIL [$mode cleanup]: stale artifact remains at $path" >&2
            exit 1
        fi
    done
    for path in "${preserved[@]}"; do
        if [[ ! -e "$path" ]]; then
            echo "FAIL [$mode cleanup]: removed another report mode's artifact at $path" >&2
            exit 1
        fi
    done
    echo "PASS [$mode cleanup: stale exports and ELF mappings removed before cargo]"
    pass_count=$((pass_count + 1))
}

assert_failed_run_clears_artifacts combined
assert_failed_run_clears_artifacts --unit
assert_failed_run_clears_artifacts --branch

echo ""
echo "All $pass_count coverage-gate self-tests passed."
