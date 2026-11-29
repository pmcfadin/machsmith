#!/usr/bin/env bash
# preflight.sh <codebase>: run before any measurement of that codebase. Checks, in order, stopping at
# the first failure with one stderr line `preflight: <reason>` and a non-zero exit:
#   0. the codebase is in codebases.json
#   1. perf resolves to the round3/bin/perf shim and runs
#   2. kernel (informational)
#   3. work/r3.lock is free
#   4. the codebase's base_commit is recorded (40 hex)
#   5. cqlite only: CQLITE_DATASETS_ROOT, if the caller set it, is the root codebases.json pins
#      (D3-14), and that directory exists and is not empty
#   6. the directory the codebase's bench processes run in exists (bench_cwd, else the clone)
#   7. the codebase's binaries.json (round3/results/profile/<codebase>/binaries.json): every file
#      is there with the recorded sha256
#   8. the pinned referee work/target/r3-tool/debug/r3 (or $R3_BIN) is there and executable, and,
#      once round3/results/referee.sha256 exists (plan Task 9), has the sha256 recorded in it
# Success: last stdout line is `preflight: ok`, exit 0. This script never builds anything.
#
# Overrides, honoured in script-test mode only (R3_SCRIPT_TEST_DIR set to a directory outside the
# repository, see env.sh) and announced on stdout when used: R3_PREFLIGHT_CODEBASES
# (codebases.json), R3_PREFLIGHT_BINARIES (binaries.json path), R3_PREFLIGHT_ROOT (base dir for its
# relative paths), R3_PREFLIGHT_LOCK (lock path), R3_PREFLIGHT_REFEREE_SHA (referee.sha256 path) and
# a non-pinned R3_BIN. In script-test mode the defaults for codebases.json, binaries.json and
# referee.sha256 are under R3_SCRIPT_TEST_DIR, so a self-test never reads the round's real state.
# Outside script-test mode any of them is a failure, not a silent override.
caller_datasets=${CQLITE_DATASETS_ROOT-}   # env.sh overwrites it; capture first
caller_datasets_set=${CQLITE_DATASETS_ROOT+1}

. /home/dev/projects/machsmith/round3/env.sh

fail() { echo "preflight: $*" >&2; exit 1; }

[ $# -eq 1 ] || fail "usage: preflight.sh <codebase>"
cb=$1
command -v jq >/dev/null || fail "jq is required"
st_msg=$(r3_script_test 2>&1); st_rc=$?
resroot=$R3_ROOT/results broot=$MSX_ROOT r3bin=$R3_PINNED_BIN
case $st_rc in
    0)  r3_script_test   # again, in this shell: it points R3_CODEBASES, R3_BINS and R3_LEDGER at the test dir
        resroot=$R3_SCRIPT_TEST_DIR/results broot=$R3_SCRIPT_TEST_DIR
        used="R3_SCRIPT_TEST_DIR=$R3_SCRIPT_TEST_DIR"
        for v in R3_PREFLIGHT_CODEBASES R3_PREFLIGHT_BINARIES R3_PREFLIGHT_ROOT R3_PREFLIGHT_LOCK R3_PREFLIGHT_REFEREE_SHA R3_BIN; do
            [ -z "${!v:-}" ] || used="$used $v=${!v}"
        done
        echo "preflight: *** SCRIPT TEST, not a check of the round's state *** overrides: $used"
        [ -z "${R3_PREFLIGHT_CODEBASES:-}" ] || R3_CODEBASES=$R3_PREFLIGHT_CODEBASES
        [ -z "${R3_PREFLIGHT_ROOT:-}" ] || broot=$R3_PREFLIGHT_ROOT
        [ -z "${R3_PREFLIGHT_LOCK:-}" ] || R3_LOCK=$R3_PREFLIGHT_LOCK
        [ -z "${R3_BIN:-}" ] || r3bin=$R3_BIN ;;
    1)  for v in R3_PREFLIGHT_CODEBASES R3_PREFLIGHT_BINARIES R3_PREFLIGHT_ROOT R3_PREFLIGHT_LOCK R3_PREFLIGHT_REFEREE_SHA; do
            [ -z "${!v:-}" ] || fail "$v is honoured in script-test mode only (R3_SCRIPT_TEST_DIR)"
        done
        [ -z "${R3_BIN:-}" ] || [ "$R3_BIN" = "$R3_PINNED_BIN" ] || fail "R3_BIN=$R3_BIN is not the pinned referee $R3_PINNED_BIN; another referee is used in script-test mode only" ;;
    *)  fail "${st_msg#r3: }" ;;
esac
r3_require_codebase "$cb" 2>/dev/null || fail "unknown codebase '$cb' (not in $R3_CODEBASES)"
binaries=$resroot/profile/$cb/binaries.json
referee_sha=$resroot/referee.sha256
if [ "$st_rc" -eq 0 ]; then
    binaries=${R3_PREFLIGHT_BINARIES:-$binaries}
    referee_sha=${R3_PREFLIGHT_REFEREE_SHA:-$referee_sha}
fi

# 1. perf through the shim
perf_path=$(command -v perf) || fail "perf not found on PATH"
[ "$perf_path" = "$R3_ROOT/bin/perf" ] || fail "perf resolves to $perf_path, not $R3_ROOT/bin/perf"
perf_ver=$(perf --version 2>&1) || fail "perf --version failed (R3_PERF=${R3_PERF:-unset}): $(head -n1 <<<"$perf_ver")"
echo "perf: $(head -n1 <<<"$perf_ver")"

# 2. kernel
echo "kernel: $(uname -r)"

# 3. lock
r3_require_unlocked 2>/dev/null || fail "$R3_LOCK is held by a measurement run"

# 4. base commit: every run compares against it
base=$(r3_cb "$cb" .base_commit)
[[ $base =~ ^[0-9a-fA-F]{40}$ ]] || fail "codebase $cb has no base_commit in $R3_CODEBASES (recorded at the round 3 base, plan Task 6)"
echo "base_commit: $base"

# 5. datasets root: CQLite's benches read it; no other codebase has one
if [ "$cb" = cqlite ]; then
    pinned_datasets=$(r3_cb cqlite .env.CQLITE_DATASETS_ROOT)
    [ -n "$pinned_datasets" ] || fail "codebase cqlite has no CQLITE_DATASETS_ROOT in $R3_CODEBASES"
    if [ -n "$caller_datasets_set" ] && [ "$caller_datasets" != "$pinned_datasets" ]; then
        fail "CQLITE_DATASETS_ROOT is '$caller_datasets' in the environment, pinned value is '$pinned_datasets'"
    fi
    [ -d "$pinned_datasets" ] || fail "datasets root $pinned_datasets does not exist (D3-14: fetched once at the round 3 base)"
    [ -n "$(ls -A "$pinned_datasets" 2>/dev/null | head -n 1)" ] || fail "datasets root $pinned_datasets is empty (D3-14: fetched once at the round 3 base)"
    echo "datasets: $pinned_datasets"
fi

# 6. bench working directory: bench_cwd, or the clone when the codebase has none
cwd=$(r3_cb_cwd "$cb")
[ -d "$cwd" ] || fail "bench working directory $cwd of codebase $cb does not exist"
echo "bench_cwd: $cwd"

# 7. pinned binaries
[ -f "$binaries" ] || fail "$binaries not found"
entries=$(jq -r 'to_entries[] | [.key, .value.path, .value.sha256] | @tsv' "$binaries" 2>/dev/null) || fail "cannot parse $binaries"
while IFS=$'\t' read -r name path want; do
    [ -n "$name" ] || continue
    [ -f "$broot/$path" ] || fail "binary for $name missing: $broot/$path"
    got=$(sha256sum "$broot/$path" | cut -d' ' -f1)
    [ "$got" = "$want" ] || fail "sha256 mismatch for $name ($broot/$path): got $got, want $want"
done <<<"$entries"

# 8. r3: present, and the one that was recorded when it was built
[ -f "$r3bin" ] && [ -x "$r3bin" ] || fail "r3 binary $r3bin missing or not executable (the pinned referee is built once, plan Task 9; or set R3_BIN)"
if [ -e "$referee_sha" ]; then
    want=$(awk 'NF && $1 !~ /^#/ {print $1; exit}' "$referee_sha")
    [[ $want =~ ^[0-9a-f]{64}$ ]] || fail "$referee_sha holds no sha256"
    got=$(sha256sum "$r3bin" | cut -d' ' -f1)
    [ "$got" = "$want" ] || fail "r3 binary $r3bin has sha256 $got, but $referee_sha records $want"
    echo "referee: $got"
fi

echo "preflight: ok"
