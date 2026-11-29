#!/usr/bin/env bash
# Tests for preflight.sh using temp-dir fixtures. Quick; no measurement.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
PRE=$HERE/preflight.sh
T=$(mktemp -d); trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$T"' EXIT
fails=0

good_perf=$T/perf-ok;  printf '#!/bin/sh\necho "perf version 9.9.9"\n' > "$good_perf"
bad_perf=$T/perf-bad;  printf '#!/bin/sh\nexit 1\n' > "$bad_perf"
good_r3=$T/r3;         printf '#!/bin/sh\nexit 0\n' > "$good_r3"
noexec_r3=$T/r3-noexec; printf '#!/bin/sh\n' > "$noexec_r3"
chmod +x "$good_perf" "$bad_perf" "$good_r3"
mkdir -p "$T/root/bins"
echo hello > "$T/root/bins/read"
sha=$(sha256sum "$T/root/bins/read" | cut -d' ' -f1)
printf '{"read":{"path":"bins/read","sha256":"%s"}}\n' "$sha" > "$T/good.json"
printf '{"read":{"path":"bins/read","sha256":"%064d"}}\n' 0 > "$T/badsha.json"
printf '{"read":{"path":"bins/gone","sha256":"%s"}}\n' "$sha" > "$T/missing.json"

# A configuration of its own: preflight's checks on base_commit, the dataset root and the bench
# directory are about what codebases.json says, and the real file's CQLite entries are not
# filled in before the round 3 base exists.
C=0123456789abcdef0123456789abcdef01234567
mkdir -p "$T/ds" "$T/ds-empty" "$T/aclone/parquet" "$T/cclone"; echo x > "$T/ds/bundle"
cb_json() { # <datasets root> <cqlite base_commit json> <arrow bench_cwd>
    cat <<JSON
{"cqlite":   {"clone": "$T/cclone", "worktrees": "$T/w", "package": "p", "workloads": ["read"],
              "env": {"CQLITE_DATASETS_ROOT": "$1"}, "base_commit": $2},
 "arrow-rs": {"clone": "$T/aclone", "worktrees": "$T/w", "package": "p", "workloads": ["metadata"],
              "env": {}, "bench_cwd": "$3", "base_commit": "$C"},
 "plain":    {"clone": "$T/aclone", "worktrees": "$T/w", "package": "p", "workloads": ["x"], "env": {}, "base_commit": "$C"}}
JSON
}
cb_json "$T/ds" "\"$C\"" parquet > "$T/codebases.json"
cb_json "$T/ds" null parquet > "$T/nobase.json"
cb_json "$T/ds-missing" "\"$C\"" parquet > "$T/nods.json"
cb_json "$T/ds-empty" "\"$C\"" parquet > "$T/emptyds.json"
cb_json "$T/ds" "\"$C\"" nowhere > "$T/nocwd.json"

# run [VAR=value ...]; sets $rc $out $err. The codebase argument is $CB (default cqlite);
# ARGS, when set, replaces the whole argument list.
run() {
    local args=("${CB:-cqlite}")
    [ -z "${ARGS+x}" ] || args=($ARGS)
    env -u CQLITE_DATASETS_ROOT "R3_SCRIPT_TEST_DIR=$T" "R3_PREFLIGHT_CODEBASES=$T/codebases.json" \
        "R3_PREFLIGHT_BINARIES=$T/good.json" "R3_PREFLIGHT_ROOT=$T/root" "R3_PREFLIGHT_LOCK=$T/lock" \
        "R3_PREFLIGHT_REFEREE_SHA=$T/no-referee.sha256" \
        "R3_BIN=$good_r3" "R3_PERF=$good_perf" "$@" bash "$PRE" ${args[@]+"${args[@]}"} >"$T/out" 2>"$T/err"
    rc=$?; out=$(cat "$T/out"); err=$(cat "$T/err")
}
ok() { echo "PASS: $1"; }
bad() { echo "FAIL: $1 ($2)"; fails=$((fails+1)); }
expect_fail() {
    local name=$1 pat=${2:-}
    if [ "$rc" -eq 0 ]; then bad "$name" "exit 0"; return; fi
    if [ "$(printf '%s\n' "$err" | wc -l)" -ne 1 ] || [ -z "$err" ] || [[ $err != "preflight: "* ]]; then
        bad "$name" "stderr: $err"; return; fi
    if [ -n "$pat" ] && [[ $err != *$pat* ]]; then bad "$name" "stderr lacks '$pat': $err"; return; fi
    ok "$name"
}

run
if [ "$rc" -eq 0 ] && [[ $out == *"perf: perf version 9.9.9"* ]] && [[ $out == *"kernel: $(uname -r)"* ]] \
   && [ "$(tail -n1 <<<"$out")" = "preflight: ok" ] && [ -z "$err" ]; then ok "all good"; else bad "all good" "rc=$rc out=$out err=$err"; fi
[[ "$(head -n1 <<<"$out")" == "preflight: *** SCRIPT TEST"*"R3_PREFLIGHT_BINARIES=$T/good.json"*"R3_BIN=$good_r3"* ]] && ok "script-test overrides are announced" || bad "script-test overrides are announced" "$(head -n1 <<<"$out")"

run "R3_PREFLIGHT_BINARIES=$T/badsha.json";  expect_fail "sha mismatch" "sha256"
run "R3_PREFLIGHT_BINARIES=$T/missing.json"; expect_fail "missing binary" "bins/gone"
run "R3_PERF=$bad_perf";                     expect_fail "broken perf" "perf"
run "R3_BIN=$T/nonexistent-r3";              expect_fail "missing r3" "r3"
run "R3_BIN=$noexec_r3";                     expect_fail "non-exec r3" "r3"
run "CQLITE_DATASETS_ROOT=/somewhere/else";  expect_fail "wrong datasets root" "/somewhere/else"
run "CQLITE_DATASETS_ROOT=/home/dev/projects/cqlite/test-data/datasets"; expect_fail "round 2's datasets root" "pinned value is '$T/ds'"

# the codebase argument
ARGS="" run;                                 expect_fail "no codebase argument" "usage: preflight.sh <codebase>"
ARGS="cqlite extra" run;                     expect_fail "two arguments" "usage"
CB=scylla run;                               expect_fail "unknown codebase" "unknown codebase 'scylla'"
# the datasets-root check is CQLite's alone
CB=arrow-rs run "CQLITE_DATASETS_ROOT=/somewhere/else"
if [ "$rc" -eq 0 ] && [ "$(tail -n1 <<<"$out")" = "preflight: ok" ]; then ok "arrow-rs ignores CQLITE_DATASETS_ROOT"; else bad "arrow-rs ignores CQLITE_DATASETS_ROOT" "rc=$rc err=$err"; fi
# each codebase has its own binaries.json
CB=arrow-rs run "R3_PREFLIGHT_BINARIES=";    expect_fail "per-codebase binaries.json" "results/profile/arrow-rs/binaries.json not found"
CB=cqlite run "R3_PREFLIGHT_BINARIES=";      expect_fail "per-codebase binaries.json (cqlite)" "results/profile/cqlite/binaries.json not found"

# ---- Task 2b: per-codebase checks ----
run; [[ $out == *"base_commit: $C"* ]] && [[ $out == *"datasets: $T/ds"* ]] && ok "cqlite reports base commit and dataset root" || bad "cqlite reports base commit and dataset root" "$out"
run "CQLITE_DATASETS_ROOT=$T/ds"; [ "$rc" -eq 0 ] && ok "the pinned root in the caller's environment is fine" || bad "pinned root in env" "$err"
run "R3_PREFLIGHT_CODEBASES=$T/nobase.json";  expect_fail "no base_commit" "no base_commit"
run "R3_PREFLIGHT_CODEBASES=$T/nods.json";    expect_fail "dataset root missing" "ds-missing does not exist"
run "R3_PREFLIGHT_CODEBASES=$T/emptyds.json"; expect_fail "dataset root empty" "ds-empty is empty"
CB=arrow-rs run; [ "$rc" -eq 0 ] && [[ $out == *"bench_cwd: $T/aclone/parquet"* ]] && [[ $out != *"datasets:"* ]] && ok "arrow-rs checks its bench directory, no dataset root" || bad "arrow-rs bench directory" "rc=$rc out=$out err=$err"
CB=arrow-rs run "R3_PREFLIGHT_CODEBASES=$T/nocwd.json"; expect_fail "bench directory missing" "aclone/nowhere of codebase arrow-rs does not exist"
CB=plain run; [ "$rc" -eq 0 ] && [[ $out == *"bench_cwd: $T/aclone"$'\n'* ]] && ok "no bench_cwd: the benches run in the clone" || bad "plain codebase" "rc=$rc out=$out err=$err"
rmdir "$T/cclone"; run; expect_fail "clone directory missing" "cclone of codebase cqlite does not exist"; mkdir "$T/cclone"
# the pinned referee's recorded sha256, once the file exists
sha256sum "$good_r3" | cut -d' ' -f1 > "$T/referee.sha256"
run "R3_PREFLIGHT_REFEREE_SHA=$T/referee.sha256"
[ "$rc" -eq 0 ] && [[ $out == *"referee: $(cat "$T/referee.sha256")"* ]] && ok "referee sha256 matches the record" || bad "referee sha256 matches the record" "rc=$rc err=$err"
printf '%064d  r3\n' 7 > "$T/other.sha256"
run "R3_PREFLIGHT_REFEREE_SHA=$T/other.sha256"; expect_fail "referee is not the recorded build" "records 0000"
echo "not a hash" > "$T/junk.sha256"
run "R3_PREFLIGHT_REFEREE_SHA=$T/junk.sha256"; expect_fail "referee record unreadable" "holds no sha256"
# In script-test mode the defaults are under the test directory, never the round's real files
# (so no test here depends on what later tasks write: base commits, binaries.json, referee.sha256).
mkdir -p "$T/results/profile/plain"; cp "$T/good.json" "$T/results/profile/plain/binaries.json"
CB=plain run "R3_PREFLIGHT_BINARIES=" "R3_PREFLIGHT_REFEREE_SHA="
[ "$rc" -eq 0 ] && ok "script-test defaults are under R3_SCRIPT_TEST_DIR" || bad "script-test defaults" "rc=$rc err=$err"
cp "$T/other.sha256" "$T/results/referee.sha256"
CB=plain run "R3_PREFLIGHT_BINARIES=" "R3_PREFLIGHT_REFEREE_SHA="; expect_fail "script-test default referee.sha256" "$T/results/referee.sha256 records"
rm "$T/results/referee.sha256"
# Outside script-test mode an override is a failure, whatever the round's state is
for v in R3_PREFLIGHT_CODEBASES R3_PREFLIGHT_BINARIES R3_PREFLIGHT_ROOT R3_PREFLIGHT_LOCK R3_PREFLIGHT_REFEREE_SHA; do
    env "$v=$T/x" bash "$PRE" cqlite >"$T/out" 2>"$T/err"; rc=$?; out=$(cat "$T/out"); err=$(cat "$T/err")
    expect_fail "$v outside script-test mode" "$v is honoured in script-test mode only"
done
env "R3_BIN=$good_r3" bash "$PRE" cqlite >"$T/out" 2>"$T/err"; rc=$?; out=$(cat "$T/out"); err=$(cat "$T/err")
expect_fail "another referee outside script-test mode" "is not the pinned referee"
env "R3_SCRIPT_TEST_DIR=$HERE/results" bash "$PRE" cqlite >"$T/out" 2>"$T/err"; rc=$?; out=$(cat "$T/out"); err=$(cat "$T/err")
expect_fail "a script-test directory inside the repository" "inside"

( exec 8>"$T/lock"; flock -n 8 && sleep 30 ) &
sleep 0.3
run;                                         expect_fail "held lock" "held"
kill $! 2>/dev/null; wait $! 2>/dev/null

[ "$fails" -eq 0 ] && echo "all passed" || { echo "$fails failed"; exit 1; }
