#!/usr/bin/env bash
# Mandatory workspace coverage runner and raw-count enforcement gate (GOAL.md §21, ADR 0008).
#
# Usage:
#   scripts/coverage.sh                    Run combined (--workspace --all-targets) coverage + strict gate
#   scripts/coverage.sh --unit             Run unit-test-only (--workspace --lib --bins) coverage report
#   scripts/coverage.sh --branch           Run pinned-nightly (--branch) coverage + strict branch gate
#   scripts/coverage.sh --check-json PATH  Verify an existing llvm-cov JSON report without running cargo
#   scripts/coverage.sh --help             Show this help message
#
# Policy (GOAL.md §21):
#   - Enforces exact raw integer missed == 0 for lines, functions, and regions across
#     every first-party production file in crates/*/src/** (never rounded percentages).
#   - In --branch mode, reads scripts/coverage-nightly.pin, runs in target/llvm-cov-branch/,
#     and additionally requires non-zero workspace branches total with missed == 0.
#   - Detects unexpectedly uninstrumented production files with executable code.
#   - Explicitly reports `branches: unavailable (requires nightly toolchain)` when
#     branch total is 0 on stable rustc, rather than claiming 100%.

set -euo pipefail

REPO_ROOT="${NJC_COVERAGE_REPO_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
cd "$REPO_ROOT"
REPO_ROOT="$PWD"

MODE="combined"
BRANCH_MODE=0
CHECK_JSON_PATH=""

usage() {
    cat <<'EOF'
Usage: scripts/coverage.sh [OPTIONS]

Options:
  --unit               Run unit-test-only coverage (--workspace --lib --bins)
  --branch             Run pinned-nightly branch coverage (enforces branches missed == 0 and total > 0)
  --check-json <PATH>  Verify an existing llvm-cov JSON report without running cargo
  -h, --help           Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --unit)
            if [[ "$MODE" != "combined" || "$BRANCH_MODE" -eq 1 ]]; then
                echo "error: --unit cannot be combined with --check-json or --branch" >&2
                exit 2
            fi
            MODE="unit"
            shift
            ;;
        --branch)
            if [[ "$MODE" == "unit" ]]; then
                echo "error: --branch cannot be combined with --unit" >&2
                exit 2
            fi
            BRANCH_MODE=1
            shift
            ;;
        --check-json)
            if [[ "$MODE" != "combined" ]]; then
                echo "error: --check-json cannot be combined with --unit" >&2
                exit 2
            fi
            if [[ $# -lt 2 || -z "$2" ]]; then
                echo "error: --check-json requires a file path argument" >&2
                exit 2
            fi
            MODE="check-json"
            CHECK_JSON_PATH="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

read_nightly_pin() {
    local pin_file="$REPO_ROOT/scripts/coverage-nightly.pin"
    if [[ ! -f "$pin_file" ]]; then
        echo "COVERAGE GATE ERROR: missing nightly pin file: $pin_file" >&2
        return 1
    fi
    local line_count
    line_count="$(wc -l < "$pin_file" | tr -d '[:space:]')"
    local pin
    pin="$(tr -d '\r' < "$pin_file" | sed -e 's/[[:space:]]*$//')"
    if [[ -z "$pin" || "$line_count" -gt 1 || ! "$pin" =~ ^nightly-[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then
        echo "COVERAGE GATE ERROR: malformed nightly pin in $pin_file (expected single line 'nightly-YYYY-MM-DD', got: '$pin')" >&2
        return 1
    fi
    printf '%s\n' "$pin"
}

verify_coverage_json() {
    local json_path="$1"
    local enforce_mode="$2" # "enforce" or "report-only"
    local require_branches="${3:-0}" # "1" in --branch mode, "0" otherwise

    python3 - "$REPO_ROOT" "$json_path" "$enforce_mode" "$require_branches" <<'PYEOF'
import json
import os
import re
import sys
from collections import defaultdict
from pathlib import Path

repo_root = Path(sys.argv[1]).resolve()
json_path = Path(sys.argv[2])
enforce_mode = sys.argv[3]
require_branches = sys.argv[4] == "1"

if not json_path.is_file():
    print(f"COVERAGE GATE ERROR: JSON report not found: {json_path}", file=sys.stderr)
    sys.exit(1)

try:
    with json_path.open("r", encoding="utf-8") as fh:
        report = json.load(fh)
except (OSError, json.JSONDecodeError) as exc:
    print(f"COVERAGE GATE ERROR: Failed to parse JSON report {json_path}: {exc}", file=sys.stderr)
    sys.exit(1)

data = report.get("data")
if not isinstance(data, list) or not data:
    print("COVERAGE GATE ERROR: LLVM coverage JSON missing non-empty 'data' array.", file=sys.stderr)
    sys.exit(1)


CHAR_LITERAL_RE = re.compile(
    r"'(?:\\(?:x[0-9A-Fa-f]{2}|u\{[0-9A-Fa-f_]+\}|.)|[^'\\\n\r])'"
)


def strip_rust_comments_and_strings(src: str) -> str:
    """Strip Rust line/block comments (with nesting) and string/char literals."""
    out = []
    i = 0
    n = len(src)
    while i < n:
        ch = src[i]
        nxt = src[i + 1] if i + 1 < n else ""
        # Line comment
        if ch == "/" and nxt == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue
        # Block comment (supports nesting)
        if ch == "/" and nxt == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if src[i] == "/" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    i += 1
            out.append(" ")
            continue
        # Raw string literal: r"..." or r#"..."# (and br"...")
        if (ch == "r" or (ch == "b" and nxt == "r")) and (
            i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")
        ):
            j = i + (2 if ch == "b" else 1)
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                j += 1
                end_seq = '"' + ("#" * hashes)
                end_pos = src.find(end_seq, j)
                if end_pos == -1:
                    i = n
                else:
                    i = end_pos + len(end_seq)
                out.append('""')
                continue
        # Byte-char literal: b'c', b'"', b'\'', b'\x7f' (preserving identifiers ending in b)
        if (
            ch == "b"
            and nxt == "'"
            and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_"))
        ):
            m = CHAR_LITERAL_RE.match(src, i + 1)
            if m:
                out.append("''")
                i = m.end()
                continue
        # Char literal: 'c', '"', '{', '}', '\'', '\x22', '\u{7b}' (preserving lifetimes like 'a)
        if ch == "'":
            m = CHAR_LITERAL_RE.match(src, i)
            if m:
                out.append("''")
                i = m.end()
                continue
        # Normal string literal
        if ch == '"':
            i += 1
            while i < n:
                if src[i] == "\\":
                    i += 2
                elif src[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
            out.append('""')
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def strip_cfg_test_items(cleaned: str) -> str:
    """Remove items gated by #[cfg(test)] so test-only functions are not counted as production."""
    pattern = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
    result = []
    pos = 0
    n = len(cleaned)
    while pos < n:
        match = pattern.search(cleaned, pos)
        if not match:
            result.append(cleaned[pos:])
            break
        result.append(cleaned[pos : match.start()])
        i = match.end()
        # Skip any stacked attributes before the gated item.
        while i < n:
            while i < n and cleaned[i].isspace():
                i += 1
            if i < n and cleaned[i] == "#":
                bracket = cleaned.find("[", i)
                if bracket == -1:
                    break
                depth = 1
                j = bracket + 1
                while j < n and depth > 0:
                    if cleaned[j] == "[":
                        depth += 1
                    elif cleaned[j] == "]":
                        depth -= 1
                    j += 1
                i = j
            else:
                break
        # Skip until the end of the gated item (either ';' or balanced '{...}').
        while i < n and cleaned[i] not in "{;":
            i += 1
        if i < n and cleaned[i] == ";":
            i += 1
        elif i < n and cleaned[i] == "{":
            depth = 1
            i += 1
            while i < n and depth > 0:
                if cleaned[i] == "{":
                    depth += 1
                elif cleaned[i] == "}":
                    depth -= 1
                i += 1
        pos = i
    return "".join(result)


FN_NAME_RE = re.compile(r"\bfn\s+(?:r#)?[^\W\d]\w*\s*(?=[<(])")
SIGNATURE_TOKEN_RE = re.compile(r"->|[<>(){}\[\];]")
SIGNATURE_CLOSERS = {"<": ">", "(": ")", "[": "]", "{": "}"}
FILE_CFG_TEST_RE = re.compile(r"\A(?:\s*#!\[[^\]]*\])*\s*#!\[\s*cfg\s*\(\s*test\s*\)\s*\]")


def has_executable_function(src: str) -> bool:
    """Recognize named functions with bodies, including raw names and nested generic bounds."""
    for name in FN_NAME_RE.finditer(src):
        pending = []
        for match in SIGNATURE_TOKEN_RE.finditer(src, name.end()):
            token = match.group()
            if not pending and token in ("{", ";"):
                if token == "{":
                    return True
                break
            # Ignore '<' comparisons inside const-generic expression blocks.
            if pending and token == pending[-1]:
                pending.pop()
            elif token in SIGNATURE_CLOSERS and not (token == "<" and "}" in pending):
                pending.append(SIGNATURE_CLOSERS[token])
    return False


def discover_expected_production_files(root: Path) -> set[str]:
    """Find first-party crates/*/src/**/*.rs files containing non-test executable functions."""
    expected: set[str] = set()
    crates_dir = root / "crates"
    if not crates_dir.is_dir():
        return expected

    for rs_file in sorted(crates_dir.glob("*/src/**/*.rs")):
        rel = rs_file.relative_to(root).as_posix()
        try:
            text = rs_file.read_text(encoding="utf-8")
        except OSError:
            continue
        cleaned = strip_rust_comments_and_strings(text)
        if FILE_CFG_TEST_RE.search(cleaned):
            continue
        prod_only = strip_cfg_test_items(cleaned)
        if has_executable_function(prod_only):
            expected.add(rel)

    # Always require the CLI entry point if it exists in the workspace.
    cli_main = crates_dir / "cli" / "src" / "main.rs"
    if cli_main.is_file():
        expected.add("crates/cli/src/main.rs")

    return expected


def normalize_rel_path(filename: str, root: Path) -> str | None:
    """Convert an LLVM coverage filename to a workspace-relative POSIX path if first-party."""
    p = Path(filename)
    candidates = [p]
    try:
        candidates.append(p.resolve())
    except OSError:
        pass

    root_variants = [root]
    root_str = root.as_posix().rstrip("/") + "/"
    for cand in candidates:
        try:
            rel = cand.relative_to(root).as_posix()
            return rel
        except ValueError:
            pass
        cand_str = cand.as_posix()
        if cand_str.startswith(root_str):
            return cand_str[len(root_str) :]

    # Allow already-relative paths in synthetic tests.
    if not p.is_absolute():
        return p.as_posix().lstrip("./")
    return None


PROD_FILE_RE = re.compile(r"^crates/([^/]+)/src/.+\.rs$")


def read_metric(summary: dict, metric: str, rel_path: str) -> tuple[int, int, int]:
    """Return (count, covered, missed) using strict raw integer validation."""
    m = summary.get(metric)
    if not isinstance(m, dict):
        raise ValueError(f"{rel_path}: missing summary.{metric}")
    count = m.get("count")
    covered = m.get("covered")
    if (
        not isinstance(count, int)
        or isinstance(count, bool)
        or not isinstance(covered, int)
        or isinstance(covered, bool)
    ):
        raise ValueError(f"{rel_path}: non-integer counts in summary.{metric}: {m}")
    if count < 0 or covered < 0 or covered > count:
        raise ValueError(f"{rel_path}: invalid counts in summary.{metric}: covered={covered}, count={count}")
    missed = count - covered
    if "notcovered" in m:
        notcovered = m["notcovered"]
        if not isinstance(notcovered, int) or isinstance(notcovered, bool) or notcovered < 0:
            raise ValueError(f"{rel_path}: invalid notcovered in summary.{metric}: {notcovered}")
        missed = max(missed, notcovered)
    return count, covered, missed


raw_files = []
for entry in data:
    if isinstance(entry, dict) and isinstance(entry.get("files"), list):
        raw_files.extend(entry["files"])

prod_files: dict[str, dict[str, tuple[int, int, int]]] = {}
crate_totals: dict[str, dict[str, list[int]]] = defaultdict(
    lambda: {
        "lines": [0, 0, 0],
        "functions": [0, 0, 0],
        "regions": [0, 0, 0],
        "branches": [0, 0, 0],
    }
)
workspace_totals = {
    "lines": [0, 0, 0],
    "functions": [0, 0, 0],
    "regions": [0, 0, 0],
    "branches": [0, 0, 0],
}

failures: list[str] = []

for file_entry in raw_files:
    if not isinstance(file_entry, dict):
        continue
    filename = file_entry.get("filename", "")
    if not isinstance(filename, str):
        continue
    rel_path = normalize_rel_path(filename, repo_root)
    if rel_path is None:
        continue
    match = PROD_FILE_RE.match(rel_path)
    if not match:
        continue
    crate_name = match.group(1)
    summary = file_entry.get("summary")
    if not isinstance(summary, dict):
        failures.append(f"{rel_path}: missing 'summary' object in coverage JSON")
        continue

    if rel_path in prod_files:
        failures.append(f"{rel_path}: duplicate entry in coverage JSON")
        continue

    try:
        lines = read_metric(summary, "lines", rel_path)
        functions = read_metric(summary, "functions", rel_path)
        regions = read_metric(summary, "regions", rel_path)
        branches = read_metric(summary, "branches", rel_path)
    except ValueError as exc:
        failures.append(str(exc))
        continue

    metrics = {
        "lines": lines,
        "functions": functions,
        "regions": regions,
        "branches": branches,
    }
    prod_files[rel_path] = metrics

    for metric_name, (cnt, cov, mis) in metrics.items():
        crate_totals[crate_name][metric_name][0] += cnt
        crate_totals[crate_name][metric_name][1] += cov
        crate_totals[crate_name][metric_name][2] += mis
        workspace_totals[metric_name][0] += cnt
        workspace_totals[metric_name][1] += cov
        workspace_totals[metric_name][2] += mis

    for required_metric in ("lines", "functions", "regions"):
        cnt, cov, mis = metrics[required_metric]
        if mis != 0:
            failures.append(
                f"UNCOVERED {required_metric} in {rel_path}: {cov}/{cnt} (missed={mis})"
            )

    b_cnt, b_cov, b_mis = branches
    if b_cnt > 0 and b_mis != 0:
        failures.append(
            f"UNCOVERED branches in {rel_path}: {b_cov}/{b_cnt} (missed={b_mis})"
        )

expected_files = discover_expected_production_files(repo_root)
if not prod_files:
    failures.append("No first-party production files (crates/*/src/**) found in coverage JSON.")

for exp in sorted(expected_files):
    if exp not in prod_files:
        failures.append(f"UNINSTRUMENTED production file missing from coverage JSON: {exp}")
    else:
        l_cnt = prod_files[exp]["lines"][0]
        f_cnt = prod_files[exp]["functions"][0]
        if l_cnt == 0 or f_cnt == 0:
            failures.append(
                f"UNINSTRUMENTED production file has zero counts in coverage JSON: {exp} (lines={l_cnt}, functions={f_cnt})"
            )

# Print per-crate and workspace raw integer summary (never rounded percentages).
print("")
print("=== First-Party Production Coverage (Raw Integer Counts) ===")
header = f"{'Crate':<16} {'Lines (cov/tot, miss)':<24} {'Functions (cov/tot, miss)':<26} {'Regions (cov/tot, miss)':<24}"
print(header)
print("-" * len(header))
for crate_name in sorted(crate_totals.keys()):
    ct = crate_totals[crate_name]
    l_s = f"{ct['lines'][1]}/{ct['lines'][0]} (miss={ct['lines'][2]})"
    f_s = f"{ct['functions'][1]}/{ct['functions'][0]} (miss={ct['functions'][2]})"
    r_s = f"{ct['regions'][1]}/{ct['regions'][0]} (miss={ct['regions'][2]})"
    print(f"{crate_name:<16} {l_s:<24} {f_s:<26} {r_s:<24}")
print("-" * len(header))
wl = f"{workspace_totals['lines'][1]}/{workspace_totals['lines'][0]} (miss={workspace_totals['lines'][2]})"
wf = f"{workspace_totals['functions'][1]}/{workspace_totals['functions'][0]} (miss={workspace_totals['functions'][2]})"
wr = f"{workspace_totals['regions'][1]}/{workspace_totals['regions'][0]} (miss={workspace_totals['regions'][2]})"
print(f"{'WORKSPACE':<16} {wl:<24} {wf:<26} {wr:<24}")

wb_cnt, wb_cov, wb_mis = workspace_totals["branches"]
if wb_cnt == 0:
    print("branches: unavailable (requires nightly toolchain)")
    if require_branches:
        failures.append(
            "UNINSTRUMENTED branches: workspace branch total is 0 in --branch mode"
        )
else:
    for crate_name in sorted(crate_totals):
        count, covered, missed = crate_totals[crate_name]["branches"]
        print(f"{crate_name} branches: {covered}/{count} (miss={missed})")
    print(f"branches: {wb_cov}/{wb_cnt} (miss={wb_mis})")

print(f"expected production files checked: {len(expected_files)} (instrumented in report: {len(prod_files)})")

if enforce_mode == "report-only":
    print("Mode: unit-test report-only (combined coverage is the hard release gate per GOAL.md §21.1).")
    sys.exit(0)

if failures:
    print("", file=sys.stderr)
    print(f"COVERAGE GATE FAILED ({len(failures)} violation(s)):", file=sys.stderr)
    for item in failures:
        print(f"  - {item}", file=sys.stderr)
    sys.exit(1)

if require_branches or wb_cnt > 0:
    print("COVERAGE GATE PASSED: 0 missed lines, 0 missed functions, 0 missed regions, 0 missed branches across all expected first-party production files.")
else:
    print("COVERAGE GATE PASSED: 0 missed lines, 0 missed functions, 0 missed regions across all expected first-party production files.")
sys.exit(0)
PYEOF
}

if [[ "$MODE" == "check-json" ]]; then
    verify_coverage_json "$CHECK_JSON_PATH" "enforce" "$BRANCH_MODE"
    exit $?
fi

# Keep generated ELF coverage maps in the same toolchain/profile tree as the
# Rust test binaries. cargo-llvm-cov discovers the maps by integration target name.
if [[ "$BRANCH_MODE" -eq 1 ]]; then
    mkdir -p target/llvm-cov-branch
    rm -f -- target/llvm-cov-branch/summary.json target/llvm-cov-branch/lcov.info
    export CARGO_TARGET_DIR="$REPO_ROOT/target/llvm-cov-branch"
    export CARGO_LLVM_COV_TARGET_DIR="$CARGO_TARGET_DIR/llvm-cov-target"
else
    mkdir -p target/llvm-cov
    export CARGO_LLVM_COV_TARGET_DIR="$REPO_ROOT/target/llvm-cov-target"
    if [[ "$MODE" == "unit" ]]; then
        rm -f -- target/llvm-cov/unit-summary.json
    else
        rm -f -- target/llvm-cov/summary.json target/llvm-cov/lcov.info
    fi
fi
export CARGO_LLVM_COV_BUILD_DIR="$CARGO_LLVM_COV_TARGET_DIR"
rm -rf -- "$CARGO_LLVM_COV_TARGET_DIR/debug/njc-native-coverage"

if [[ "$BRANCH_MODE" -eq 1 ]]; then
    NIGHTLY_PIN="$(read_nightly_pin)"
    echo "Running pinned-nightly branch coverage ($NIGHTLY_PIN, --workspace --all-targets --locked --branch)..."
    cargo "+$NIGHTLY_PIN" llvm-cov clean --workspace --locked
    cargo "+$NIGHTLY_PIN" llvm-cov --workspace --all-targets --locked --branch --no-report
    cargo "+$NIGHTLY_PIN" llvm-cov report --branch
    cargo "+$NIGHTLY_PIN" llvm-cov report --branch --json --summary-only --output-path target/llvm-cov-branch/summary.json
    cargo "+$NIGHTLY_PIN" llvm-cov report --branch --lcov --output-path target/llvm-cov-branch/lcov.info
    verify_coverage_json target/llvm-cov-branch/summary.json "enforce" "1"
    exit $?
fi

if [[ "$MODE" == "unit" ]]; then
    echo "Running unit-test-only coverage (--workspace --lib --bins --locked)..."
    cargo llvm-cov clean --workspace --locked
    cargo llvm-cov --workspace --lib --bins --locked --no-report
    cargo llvm-cov report
    cargo llvm-cov report --json --summary-only --output-path target/llvm-cov/unit-summary.json
    verify_coverage_json target/llvm-cov/unit-summary.json "report-only" "0"
    exit $?
fi

echo "Running combined workspace coverage (--workspace --all-targets --locked)..."
cargo llvm-cov clean --workspace --locked
cargo llvm-cov --workspace --all-targets --locked --no-report
cargo llvm-cov report
cargo llvm-cov report --json --summary-only --output-path target/llvm-cov/summary.json
cargo llvm-cov report --lcov --output-path target/llvm-cov/lcov.info
verify_coverage_json target/llvm-cov/summary.json "enforce" "0"
