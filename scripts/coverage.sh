#!/usr/bin/env bash
# Workspace coverage via cargo-llvm-cov (see docs/testing.md).
# Extra arguments are forwarded, e.g. `scripts/coverage.sh --html`.
# Stable toolchain: line/function/region coverage only (branch needs nightly).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo llvm-cov --workspace --all-targets --summary-only "$@"
