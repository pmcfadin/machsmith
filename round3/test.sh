#!/usr/bin/env bash
# test.sh <codebase> <rev>: run the codebase's test suite on <rev> in <worktrees>/<sha12>-test, wait
# for it to finish, and append a kind "tests" ledger record that names the codebase. How the suite
# is run is the codebase's `test.mode` in round3/codebases.json:
#   "cqlite-gate"  Mode "gate": CQLite's scripts/agent-gate.sh via scripts/flow/gate-detached.sh
#                  (docs/development/gate-ops.md; completion = gate-liveness.sh exit 0, verdict = the
#                  RESULT: PASS|FAIL token). Mode "fallback": cargo test + clippy, used only when the
#                  gate cannot certify because the tree is a clone (behind origin/main, tree
#                  integrity, refusal).
#   "command"      `test.command` run with bash in the worktree, with the codebase's `env` exported;
#                  recorded as mode "command". A null command is refused (arrow-rs until Task 5).
# The record is appended with the pinned referee work/target/r3-tool/debug/r3. This script never
# builds the referee: it fails at once when the binary is missing. $R3_BIN may name another
# referee in script-test mode only (and says so loudly); anywhere else it is refused.
# Exit status: 0 only if the suite passed.
set -uo pipefail
. /home/dev/projects/machsmith/round3/env.sh

# decide <RESULT token> <component-set: line> <tree-integrity: line>  ->  pass | fallback | fail
# fallback ONLY for a full-gate FAIL whose component-set line is FAIL-CLOSED because the clone is
# BEHIND origin/main (agent-gate.sh ~6802), the ancestry probe is indeterminate (~6810), or the baseline is
# unmeasured because origin is not the canonical upstream (remote-not-canonical). Every other
# outcome (tree-integrity FAIL, other FAIL-CLOSED causes, ERROR/REFUSED, unknown tokens) is a recorded failure.
decide() {
    local result=$1 cs=$2 ti=$3
    case "$ti" in "tree-integrity: FAIL"*) echo fail; return ;; esac
    case "$result" in
        PASS) echo pass ;;
        FAIL)
            case "$cs" in
                "component-set: FAIL-CLOSED"*"this tree is BEHIND origin/main"*|\
                "component-set: FAIL-CLOSED"*"ancestry probe could not tell BEHIND from a deliberate removal"*)
                    echo fallback ;;
                "component-set: FAIL-CLOSED"*"remote-not-canonical"*) echo fallback ;;   # clone's origin is local, not the canonical upstream
                *) echo fail ;;
            esac ;;
        *) echo fail ;;
    esac
}
# launch_runid <launch-output-file>: the run-id from the "--run-id <id>" in gate-detached's poll line.
launch_runid() { sed -n 's/.*gate-liveness\.sh .* --run-id \([^[:space:]]*\).*/\1/p' "$1" 2>/dev/null | head -n 1; }
# step_json <test-log> <exit-code> <log-path>: {exit, passed, failed, failing_tests, build_failed, log}.
# Sums every `test result:` line; failing names from `---- <name> stdout ----` headers and the
# `failures:` lists (4-space-indented names). build_failed = exit != 0 with 0 tests counted and no names.
step_json() {
    local log=$1 rc=$2 p=0 f=0 n names
    for n in $(sed -n 's/^test result: .* \([0-9][0-9]*\) passed;.*/\1/p' "$log" 2>/dev/null); do p=$((p + n)); done
    for n in $(sed -n 's/^test result: .* \([0-9][0-9]*\) failed;.*/\1/p' "$log" 2>/dev/null); do f=$((f + n)); done
    names=$( { sed -n 's/^---- \(.*\) stdout ----$/\1/p' "$log" 2>/dev/null
               awk '/^failures:$/{on=1;next} on&&/^    [^ ]/{sub(/^    /,"");print;next} on&&!/^$/{on=0}' "$log" 2>/dev/null; } \
             | sort -u | jq -R . | jq -s .)
    jq -n --argjson rc "$rc" --argjson p "$p" --argjson f "$f" --argjson names "$names" --arg log "$3" \
        '{exit:$rc, passed:$p, failed:$f, failing_tests:$names, log:$log,
          build_failed:($rc != 0 and $p == 0 and $f == 0 and ($names|length) == 0)}'
}
# free_gib <path>: available GiB on the volume holding <path> (empty if unknown).
free_gib() { df -BG --output=avail "$1" 2>/dev/null | tail -n 1 | tr -dc '0-9'; }
# need_free <path> <min-gib> <label>: returns 1 with a message when the volume has less than <min-gib> free.
need_free() {
    local have; have=$(free_gib "$1")
    if [ -z "$have" ] || [ "$have" -lt "$2" ]; then
        echo "test.sh: refusing to start: $3 ($1) has ${have:-unknown} GiB available, need >= $2 GiB" >&2
        return 1
    fi
}
# vol_json <target-dir>: disk figures to attach to a step record.
vol_json() {
    jq -n --argjson du "$(du -sx --block-size=1M "$1" 2>/dev/null | cut -f1 | command grep -E '^[0-9]+$' || echo null)" \
        --argjson ft "$(free_gib "$1" | command grep -E '^[0-9]+$' || echo null)" \
        --argjson fp "$(free_gib /home/dev/projects | command grep -E '^[0-9]+$' || echo null)" \
        '{target_dir_mib:$du, free_gib_target_volume:$ft, free_gib_projects_volume:$fp}'
}
[ "${TESTSH_SOURCE_ONLY:-}" = 1 ] && return 0 2>/dev/null

[ $# -eq 2 ] || { echo "usage: test.sh <codebase> <rev>" >&2; exit 2; }
cb=$1 rev=$2
command -v jq >/dev/null || { echo "test.sh: jq is required" >&2; exit 1; }

# Everything up to "side effects start here" only reads: a wrong argument, a missing referee or a
# missing test command must leave no worktree, no build directory and no gate behind.
# Build outputs live on the dev cache volume (development-environment.md), never in work/: one
# cargo target dir per codebase and commit, .../machsmith-r3/r3-test-<codebase>/<sha12>, so a suite
# never runs another revision's test binaries (remove one with prune-targets.sh).
script_test=false
gatedir=$MSX_WORK/r3-gate/$cb
r3_script_test; st_rc=$?
case $st_rc in 0) script_test=true; gatedir=$R3_SCRIPT_TEST_DIR/gate ;; 1) ;; *) exit 1 ;; esac
r3_require_codebase "$cb" || exit 2

# The referee is never built here (plan Task 9 builds the pinned one once). Prove it exists and
# has ledger-append before a multi-hour suite, with a kind that no round will ever accept.
r3bin=$(r3_referee_bin test.sh) || exit 1
[ -f "$r3bin" ] && [ -x "$r3bin" ] || {
    echo "test.sh: r3 binary $r3bin is missing or not executable; test.sh never builds the referee (the pinned one is built once, plan Task 9)" >&2
    exit 1
}
probe=$("$r3bin" ledger-append --kind not-a-kind --body-file /dev/null 2>&1 >/dev/null)
case "$probe" in *"only --kind tests"*) ;; *) echo "test.sh: $r3bin lacks a working ledger-append: $probe" >&2; exit 1 ;; esac

mode_cfg=$(r3_cb "$cb" .test.mode)
test_cmd=$(r3_cb "$cb" .test.command)
case "$mode_cfg" in
    cqlite-gate) ;;
    command) [ -n "$test_cmd" ] || { echo "test.sh: codebase $cb has no test command (test.command in $R3_CODEBASES is null)" >&2; exit 1; } ;;
    *) echo "test.sh: codebase $cb has test.mode '$mode_cfg' in $R3_CODEBASES; known: cqlite-gate, command" >&2; exit 1 ;;
esac
clone=$(r3_cb_path "$cb" clone)
wtroot=$(r3_cb_path "$cb" worktrees)
[ -d "$clone" ] || { echo "test.sh: the clone of $cb, $clone, does not exist" >&2; exit 1; }
sha=$(git -C "$clone" rev-parse --verify "$rev^{commit}") || { echo "test.sh: cannot resolve $rev in $clone" >&2; exit 1; }
sha12=${sha:0:12}
troot=$(r3_target_root test "$cb")
tdir=$troot/$sha12
r3_require_unlocked || exit 1

# ---- side effects start here ----
mkdir -p "$tdir" || exit 1
echo "test.sh: cargo target dir $tdir" >&2
need_free "$tdir" "${R3_TEST_MIN_FREE_GIB:-60}" "target volume" || exit 1
need_free /home/dev/projects "${R3_TEST_MIN_PROJECTS_FREE_GIB:-10}" "projects volume" || exit 1
if [ "$script_test" = false ]; then
    mkdir -p "$MSX_WORK/target"
    [ -e "$MSX_WORK/target/r3-test-$cb" ] || [ -L "$MSX_WORK/target/r3-test-$cb" ] || ln -s "$troot" "$MSX_WORK/target/r3-test-$cb"
fi

wt=$wtroot/$sha12-test   # test.sh has its own worktree so build.sh can never dirty the gate's tree
if [ -e "$wt" ]; then
    # reused only with its tracked files as committed: a suite never runs on edited sources.
    # (Untracked and ignored files are left alone: a suite may leave some behind.)
    dirty=$(git -C "$wt" status --porcelain --untracked-files=no) || { echo "test.sh: git status failed in $wt" >&2; exit 1; }
    if [ -n "$dirty" ]; then
        echo "test.sh: worktree $wt has modified tracked files; refusing to test it:" >&2
        printf '%s\n' "$dirty" | head -n 20 >&2
        exit 1
    fi
else
    mkdir -p "$wtroot"
    git -C "$clone" worktree add --detach "$wt" "$sha" >&2 || exit 1
fi
[ "$(git -C "$wt" rev-parse HEAD)" = "$sha" ] || { echo "test.sh: $wt is not at $sha" >&2; exit 1; }

export CARGO_TARGET_DIR=$tdir
mkdir -p "$gatedir"
# Every run keeps its own logs (the base suite is run five times on one commit): files are named
# <sha12>.<UTC time>-<pid>.*, and nothing of an earlier run is removed or overwritten.
runp=$gatedir/$sha12.$(date -u +%Y%m%dT%H%M%SZ)-$$
summary=$runp.summary
log=$runp.log
body=$(mktemp "$gatedir/$sha12.body.XXXXXX.json")
fb=0 recorded=0 steps_so_far='{}'
on_exit() {
    local rc=$?
    if [ "$fb" = 1 ] && [ "$recorded" = 0 ]; then
        echo "test.sh: unexpected exit ($rc) during the fallback; recording ABORTED" >&2
        jq -n --arg cb "$cb" --arg rev "$sha" --arg why "${cs:-} ${ti:-}" --argjson rc "$rc" --argjson steps "$steps_so_far" --argjson vol "$(vol_json "$tdir")" \
            '{codebase:$cb, rev:$rev, mode:"fallback", result:"ABORTED", exit_status:1, exit_code:$rc, gate_why:$why, steps:$steps, volumes:$vol}' >"$body" 2>/dev/null \
            && "$r3bin" ledger-append --kind tests --body-file "$body" >&2
    fi
    rm -f "$body"
}
trap on_exit EXIT
trap 'exit 143' TERM
trap 'exit 130' INT

# append_record: add script_test when set, append $body with the referee, print the summary line, exit.
append_record() {
    if [ "$script_test" = true ]; then
        jq '. + {script_test:true}' "$body" >"$body.st" && mv -f "$body.st" "$body"
    fi
    id=$("$r3bin" ledger-append --kind tests --body-file "$body") || { echo "test.sh: ledger append failed" >&2; exit 1; }
    recorded=1
    echo "test.sh: $cb $sha12 mode=$mode result=${result:-n/a} exit_status=$status ledger=$id"
    exit "$status"
}

export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0   # no debuginfo: forwarded to the gate and used by the fallback
mode=gate status=0 gate_rc=0 result=""
cd "$wt" || exit 1

# The codebase's environment from codebases.json, in both modes: the CQLite gate reads
# CQLITE_DATASETS_ROOT (D3-14) from the same single source as the referee's benches.
while IFS= read -r kv; do [ -z "$kv" ] || export "$kv"; done < <(r3_cb_env "$cb")

if [ "$mode_cfg" = command ]; then
    mode=command
    tlog=$runp.tests.log
    echo "test.sh: running the test command of $cb in $wt (log $tlog)" >&2
    nice -n 10 bash -c "$test_cmd" >"$tlog" 2>&1
    t_rc=$?
    tj=$(jq -s add <(step_json "$tlog" "$t_rc" "$tlog") <(vol_json "$tdir"))
    [ "$t_rc" -eq 0 ] && status=0 || status=1
    jq -n --arg cb "$cb" --arg rev "$sha" --arg cmd "$test_cmd" --argjson t "$tj" --argjson status "$status" \
        '{codebase:$cb, rev:$rev, mode:"command", command:$cmd, steps:{tests:$t},
          tests_passed:$t.passed, tests_failed:$t.failed, failing_tests:$t.failing_tests,
          command_exit:$t.exit, exit_status:$status}' >"$body"
    append_record
fi
echo "test.sh: launching the gate detached in $wt (summary $summary)" >&2
nice -n 10 bash scripts/flow/gate-detached.sh --summary "$summary" --log "$log" >"$runp.launch" 2>&1
gate_rc=$?
result=""
if [ "$gate_rc" -ne 0 ]; then
    cat "$runp.launch" >&2
    echo "test.sh: gate launch refused (exit $gate_rc)" >&2
    result="LAUNCH_FAILED"
else
    runid=$(launch_runid "$runp.launch")
    # gate-detached may return before the summary exists: poll for a run-id line, 2 s steps, 300 s max.
    waited=0
    while [ -z "$runid" ] && [ "$waited" -lt 300 ]; do
        runid=$(sed -n 's/^run-id:[[:space:]]*//p' "$summary" 2>/dev/null | head -n 1)
        [ -n "$runid" ] || { sleep 2; waited=$((waited + 2)); }
    done
    [ -n "$runid" ] || { echo "test.sh: no run-id in $summary" >&2; result="NO_RUN_ID"; }
    bad=0
    while [ -n "$runid" ]; do
        bash scripts/gate-liveness.sh "$summary" --run-id "$runid" >"$runp.liveness" 2>&1
        rc=$?
        case $rc in
            0) break ;;
            2) bad=0 ;;
            *) bad=$((bad + 1))
               if [ "$bad" -ge 10 ]; then result="LIVENESS_LOST"; break; fi ;;
        esac
        sleep 60
    done
    if [ -z "$result" ]; then
        result=$(command grep -E '^RESULT: ' "$summary" | tail -n 1 | sed 's/^RESULT: //; s/[[:space:]].*//')
        [ -n "$result" ] || result="NO_RESULT"
    fi
fi

cs="" ti=""
if [ -f "$summary" ]; then
    cs=$(command grep -E '^component-set:' "$summary" | head -n 1)
    ti=$(command grep -E '^tree-integrity:' "$summary" | head -n 1)
fi
decision=$(decide "$result" "$cs" "$ti")
case "$decision" in pass|fallback|fail) ;; *) decision=fail ;; esac
case "$result" in PASS|FAIL|LAUNCH_FAILED|NO_RUN_ID|LIVENESS_LOST|NO_RESULT) ;; *) echo "test.sh: unknown terminal result '$result'; recording a failure (no fallback)" >&2 ;; esac

if [ "$decision" = fallback ]; then
    mode=fallback fb=1
    echo "test.sh: gate cannot certify this clone (result=$result; cause: ${cs:-no component-set line}); running fallback cargo test + clippy" >&2
    wlog=$runp.fallback-workspace.log
    klog=$runp.fallback-core.log
    clog=$runp.fallback-clippy.log
    nice -n 10 cargo test --workspace --no-fail-fast --exclude cqlite-py --exclude cqlite-node >"$wlog" 2>&1
    w_rc=$?
    wj=$(jq -s add <(step_json "$wlog" "$w_rc" "$wlog") <(vol_json "$tdir")); steps_so_far=$(jq -n --argjson w "$wj" '{workspace:$w}')
    nice -n 10 cargo test --no-fail-fast -p cqlite-core --features cli-helpers >"$klog" 2>&1
    k_rc=$?
    kj=$(jq -s add <(step_json "$klog" "$k_rc" "$klog") <(vol_json "$tdir")); steps_so_far=$(jq -n --argjson w "$wj" --argjson k "$kj" '{workspace:$w, core_cli_helpers:$k}')
    RUSTFLAGS="-D warnings" nice -n 10 cargo clippy --workspace --all-targets --all-features >"$clog" 2>&1
    clippy_rc=$?
    cj=$(jq -s add <(jq -n --argjson rc "$clippy_rc" --arg log "$clog" '{exit:$rc, log:$log}') <(vol_json "$tdir"))
    [ "$w_rc" -eq 0 ] && [ "$k_rc" -eq 0 ] && [ "$clippy_rc" -eq 0 ] && status=0 || status=1
    jq -n --arg cb "$cb" --arg rev "$sha" --arg gate_result "$result" --arg why "${cs:-} ${ti:-}" \
        --argjson w "$wj" --argjson k "$kj" --argjson c "$cj" --argjson clippy_rc "$clippy_rc" --argjson status "$status" \
        '{codebase:$cb, rev:$rev, mode:"fallback", gate_result:$gate_result, gate_why:$why,
          steps:{workspace:$w, core_cli_helpers:$k, clippy:$c},
          tests_passed:($w.passed+$k.passed), tests_failed:($w.failed+$k.failed),
          failing_tests:(($w.failing_tests+$k.failing_tests)|unique),
          cargo_test_exit:(if $w.exit!=0 then $w.exit else $k.exit end), clippy_exit:$clippy_rc,
          exit_status:$status}' >"$body"
else
    [ "$decision" = pass ] && status=0 || status=1
    jq -n --arg cb "$cb" --arg rev "$sha" --arg mode gate --arg result "$result" --argjson status "$status" \
        --rawfile summary "$summary" --argjson gate_rc "$gate_rc" --arg log "$log" --arg why "${cs:-} ${ti:-}" \
        '{codebase:$cb, rev:$rev, mode:$mode, result:$result, gate_why:$why, summary:$summary, gate_launch_exit:$gate_rc,
          exit_status:$status, log:$log}' >"$body" 2>/dev/null \
    || jq -n --arg cb "$cb" --arg rev "$sha" --arg result "$result" --argjson status "$status" \
        '{codebase:$cb, rev:$rev, mode:"gate", result:$result, summary:null, exit_status:$status}' >"$body"
fi

append_record
