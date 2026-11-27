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

# run [VAR=value ...]; sets $rc $out $err
run() {
    env "R3_PREFLIGHT_BINARIES=$T/good.json" "R3_PREFLIGHT_ROOT=$T/root" "R3_PREFLIGHT_LOCK=$T/lock" \
        "R3_BIN=$good_r3" "R3_PERF=$good_perf" "$@" bash "$PRE" >"$T/out" 2>"$T/err"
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

run "R3_PREFLIGHT_BINARIES=$T/badsha.json";  expect_fail "sha mismatch" "sha256"
run "R3_PREFLIGHT_BINARIES=$T/missing.json"; expect_fail "missing binary" "bins/gone"
run "R3_PERF=$bad_perf";                     expect_fail "broken perf" "perf"
run "R3_BIN=$T/nonexistent-r3";              expect_fail "missing r3" "r3"
run "R3_BIN=$noexec_r3";                     expect_fail "non-exec r3" "r3"
run "CQLITE_DATASETS_ROOT=/somewhere/else";  expect_fail "wrong datasets root" "/somewhere/else"

( exec 8>"$T/lock"; flock -n 8 && sleep 30 ) &
sleep 0.3
run;                                         expect_fail "held lock" "held"
kill $! 2>/dev/null; wait $! 2>/dev/null

[ "$fails" -eq 0 ] && echo "all passed" || { echo "$fails failed"; exit 1; }
