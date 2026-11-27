#!/usr/bin/env bash
# Tests for round3/probe/probe_counters.rs. Compiles the fixture library (the probe file inside an
# rlib, optimised, many codegen units) and a binary that only calls the library, with rustc alone,
# on both editions, and checks what the process leaves behind. Builds in a temp dir; needs jq.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/../env.sh"
r3_require_unlocked || exit 1
export RUSTUP_TOOLCHAIN=1.97.1
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
fails=0
ok() { echo "PASS: $1"; }
bad() { echo "FAIL: $1 ($2)"; fails=$((fails+1)); }

for ed in 2021 2024; do
    b=$T/$ed; mkdir -p "$b/cwd"
    if ! { nice -n 10 rustc --edition "$ed" --crate-type rlib --crate-name probed_lib -C opt-level=3 -C codegen-units=16 -D warnings \
               --out-dir "$b" "$HERE/fixture/probed_lib.rs" \
        && nice -n 10 rustc --edition "$ed" --crate-name probed_bin -C opt-level=3 -D warnings \
               --extern probed_lib="$b/libprobed_lib.rlib" --out-dir "$b" "$HERE/fixture/probed_bin.rs"; } >"$b/build.log" 2>&1; then
        bad "edition $ed: fixture builds without warnings" "$(cat "$b/build.log")"; continue
    fi
    ok "edition $ed: fixture builds without warnings"
    bin=$b/probed_bin
    cd "$b/cwd" || exit 1

    # main returns, as a Criterion bench's does
    out=$b/ret.json
    env R3_PROBE_OUT="$out" "$bin" return; rc=$?
    [ "$rc" -eq 0 ] && [ -f "$out" ] && ok "edition $ed: file written when main returns" || bad "edition $ed: file written when main returns" "rc=$rc"
    [ "$(jq -c . "$out" 2>/dev/null)" = '{"EXAMPLE_A":1000000,"EXAMPLE_B":0}' ] \
        && ok "edition $ed: one JSON object, exact counts from 4 threads, zero counter listed" \
        || bad "edition $ed: JSON content" "$(cat "$out" 2>&1)"
    [ "$(jq -r 'type + " " + ([.[] | type] | unique | join(","))' "$out" 2>/dev/null)" = "object number" ] \
        && ok "edition $ed: every value is a number" || bad "edition $ed: every value is a number" "$(cat "$out" 2>&1)"
    [ "$(ls "$b" | command grep -c 'ret.json')" = 1 ] && ok "edition $ed: no temporary file left" || bad "edition $ed: no temporary file left" "$(ls "$b")"

    # std::process::exit
    out=$b/exit.json
    env R3_PROBE_OUT="$out" "$bin" exit
    [ "$(jq -r .EXAMPLE_A "$out" 2>/dev/null)" = 1000000 ] && ok "edition $ed: file written on process::exit" || bad "edition $ed: file written on process::exit" "$(cat "$out" 2>&1)"

    # no increment at all: the file still names every counter
    out=$b/none.json
    env R3_PROBE_OUT="$out" "$bin" none
    [ "$(jq -c . "$out" 2>/dev/null)" = '{"EXAMPLE_A":0,"EXAMPLE_B":0}' ] && ok "edition $ed: zeros when nothing was counted" || bad "edition $ed: zeros when nothing was counted" "$(cat "$out" 2>&1)"

    # unset or empty: nothing is written anywhere we can see, and nothing is printed
    before=$(find "$b" | sort)
    msg=$(env -u R3_PROBE_OUT "$bin" return 2>&1); rc1=$?
    msg2=$(env R3_PROBE_OUT= "$bin" return 2>&1); rc2=$?
    [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && [ -z "$msg$msg2" ] && [ "$(find "$b" | sort)" = "$before" ] \
        && ok "edition $ed: R3_PROBE_OUT unset or empty writes nothing" \
        || bad "edition $ed: R3_PROBE_OUT unset or empty writes nothing" "rc=$rc1,$rc2 out='$msg$msg2'"

    # a path that cannot be written: a message, no panic, exit status unchanged
    msg=$(env R3_PROBE_OUT="$b/no-such-dir/x.json" "$bin" return 2>&1); rc=$?
    [ "$rc" -eq 0 ] && [[ $msg == *"probe_counters: cannot write"* ]] && [[ $msg != *panicked* ]] \
        && ok "edition $ed: unwritable path is reported, exit status unchanged" \
        || bad "edition $ed: unwritable path" "rc=$rc out='$msg'"

    # Counter::add is inlined: the binary has no out-of-line copy of it to call
    if command -v nm >/dev/null; then
        n=$(nm -C "$bin" 2>/dev/null | command grep -c 'probe_counters::Counter::add')
        [ "$n" -eq 0 ] && ok "edition $ed: Counter::add is inlined (no out-of-line symbol)" || bad "edition $ed: Counter::add is inlined" "$n symbols"
    fi
    cd "$T" || exit 1
done
[ "$fails" -eq 0 ] && echo "all passed" || { echo "$fails failed"; exit 1; }
