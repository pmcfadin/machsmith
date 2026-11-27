#!/usr/bin/env bash
# preflight.sh <codebase>: run before any measurement of that codebase. Checks, in order, stopping at
# the first failure with one stderr line `preflight: <reason>` and a non-zero exit: the codebase is
# in codebases.json, perf via the shim, kernel (informational), lock free, pinned
# CQLITE_DATASETS_ROOT (codebase cqlite only), the codebase's binaries.json
# (round3/results/profile/<codebase>/binaries.json) files and sha256s, r3 binary.
# Success: last stdout line is `preflight: ok`, exit 0.
# The r3 binary is the pinned work/target/r3-tool/debug/r3 (built once, plan Task 9) or $R3_BIN.
# This script never builds it.
#
# Test-only overrides (applied after env.sh is sourced): R3_PREFLIGHT_BINARIES (binaries.json path),
# R3_PREFLIGHT_ROOT (base dir for its relative paths), R3_PREFLIGHT_LOCK (lock path), R3_BIN, R3_PERF.
pinned_datasets=/home/dev/projects/cqlite/test-data/datasets
caller_datasets=${CQLITE_DATASETS_ROOT-}   # env.sh overwrites it; capture first
caller_datasets_set=${CQLITE_DATASETS_ROOT+1}

. /home/dev/projects/machsmith/round3/env.sh

fail() { echo "preflight: $*" >&2; exit 1; }

[ $# -eq 1 ] || fail "usage: preflight.sh <codebase>"
cb=$1
command -v jq >/dev/null || fail "jq is required"
r3_require_codebase "$cb" 2>/dev/null || fail "unknown codebase '$cb' (not in $R3_CODEBASES)"
binaries=${R3_PREFLIGHT_BINARIES:-$R3_ROOT/results/profile/$cb/binaries.json}
broot=${R3_PREFLIGHT_ROOT:-$MSX_ROOT}
[ -z "${R3_PREFLIGHT_LOCK:-}" ] || R3_LOCK=$R3_PREFLIGHT_LOCK
r3bin=${R3_BIN:-$MSX_WORK/target/r3-tool/debug/r3}

# 1. perf through the shim
perf_path=$(command -v perf) || fail "perf not found on PATH"
[ "$perf_path" = "$R3_ROOT/bin/perf" ] || fail "perf resolves to $perf_path, not $R3_ROOT/bin/perf"
perf_ver=$(perf --version 2>&1) || fail "perf --version failed (R3_PERF=${R3_PERF:-unset}): $(head -n1 <<<"$perf_ver")"
echo "perf: $(head -n1 <<<"$perf_ver")"

# 2. kernel
echo "kernel: $(uname -r)"

# 3. lock
r3_require_unlocked 2>/dev/null || fail "$R3_LOCK is held by a measurement run"

# 4. datasets root: CQLite's benches read it; no other codebase has one
if [ "$cb" = cqlite ]; then
    if [ -n "$caller_datasets_set" ] && [ "$caller_datasets" != "$pinned_datasets" ]; then
        fail "CQLITE_DATASETS_ROOT is '$caller_datasets' in the environment, pinned value is '$pinned_datasets'"
    fi
    [ "${CQLITE_DATASETS_ROOT:-}" = "$pinned_datasets" ] || fail "CQLITE_DATASETS_ROOT is '${CQLITE_DATASETS_ROOT:-}', pinned value is '$pinned_datasets'"
    [ "$(r3_cb cqlite .env.CQLITE_DATASETS_ROOT)" = "$pinned_datasets" ] || fail "CQLITE_DATASETS_ROOT in $R3_CODEBASES is not the pinned value '$pinned_datasets'"
    [ -d "$pinned_datasets" ] || fail "datasets root $pinned_datasets is not a directory"
fi

# 5. pinned binaries
[ -f "$binaries" ] || fail "$binaries not found"
entries=$(jq -r 'to_entries[] | [.key, .value.path, .value.sha256] | @tsv' "$binaries" 2>/dev/null) || fail "cannot parse $binaries"
while IFS=$'\t' read -r name path want; do
    [ -n "$name" ] || continue
    [ -f "$broot/$path" ] || fail "binary for $name missing: $broot/$path"
    got=$(sha256sum "$broot/$path" | cut -d' ' -f1)
    [ "$got" = "$want" ] || fail "sha256 mismatch for $name ($broot/$path): got $got, want $want"
done <<<"$entries"

# 6. r3
[ -f "$r3bin" ] && [ -x "$r3bin" ] || fail "r3 binary $r3bin missing or not executable (the pinned referee is built once, plan Task 9; or set R3_BIN)"

echo "preflight: ok"
