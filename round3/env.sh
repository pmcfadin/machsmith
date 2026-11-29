# Sourced by every round 3 script. Do not execute.
# experiment/env.sh unsets CARGO_TARGET_DIR (the shared one must never be used).
. /home/dev/projects/machsmith/experiment/env.sh
export R3_ROOT=$MSX_ROOT/round3
# The CQLite clone and worktrees (the H1 PR work of Task 0 uses them). build.sh, test.sh and
# profile.sh do not: they take a codebase argument and read codebases.json.
export R3_CLONE=$MSX_WORK/cqlite-r3
export R3_WT=$MSX_WORK/cqlite-r3-wt
export R3_BINS=$MSX_WORK/r3-bins
export R3_LOCK=$MSX_WORK/r3.lock
export R3_LEDGER=$R3_ROOT/results/ledger.jsonl
# Per codebase: clone, worktrees, package, features, workloads, bench environment, test command.
# The scripts read it with the r3_cb* helpers below; the referee reads the same file.
export R3_CODEBASES=$R3_ROOT/codebases.json
# D3-14: round 3's own dataset copy. The path is written in codebases.json (and pinned in the
# referee, run.rs DATASETS_ROOT); every script takes it from here, never from the caller.
CQLITE_DATASETS_ROOT=$(jq -r '.cqlite.env.CQLITE_DATASETS_ROOT // empty' "$R3_CODEBASES" 2>/dev/null)
export CQLITE_DATASETS_ROOT
# A codebase's base commit lives in codebases.json (`base_commit`) and nowhere else.
# round2/DECISIONS.md R26: pin perf 7.0.14 (the kernel moved to 7.0.0-43 with no matching linux-tools).
export R3_PERF=${R3_PERF:-/usr/lib/linux-tools/7.0.0-42-generic/perf}
case ":$PATH:" in *":$R3_ROOT/bin:"*) ;; *) export PATH=$R3_ROOT/bin:$PATH ;; esac

# Returns 1 with a message when a measurement run holds $R3_LOCK.
r3_require_unlocked() {
    [ -e "$R3_LOCK" ] || return 0
    if flock -n "$R3_LOCK" true 2>/dev/null; then
        return 0
    fi
    echo "r3: $R3_LOCK is held by a measurement run; do not build or test now" >&2
    return 1
}


# r3_require_codebase <codebase>: returns 1 with a message unless codebases.json has it.
r3_require_codebase() {
    if [ -n "${1:-}" ] && jq -e --arg c "$1" 'has($c)' "$R3_CODEBASES" >/dev/null 2>&1; then
        return 0
    fi
    echo "r3: unknown codebase '${1:-}'; $R3_CODEBASES has: $(jq -r 'keys | join(" ")' "$R3_CODEBASES" 2>/dev/null)" >&2
    return 1
}

# r3_require_workload <codebase> <workload>: returns 1 with a message unless the workload is one of
# the codebase's.
r3_require_workload() {
    r3_require_codebase "${1:-}" || return 1
    if [ -n "${2:-}" ] && jq -e --arg c "$1" --arg w "$2" 'any(.[$c].workloads[]; . == $w)' "$R3_CODEBASES" >/dev/null 2>&1; then
        return 0
    fi
    echo "r3: '${2:-}' is not a workload of codebase $1 (it has: $(jq -r --arg c "$1" '.[$c].workloads | join(" ")' "$R3_CODEBASES"))" >&2
    return 1
}

# r3_cb <codebase> <jq filter applied to its entry>: the value, or an empty line for null.
r3_cb() { jq -r --arg c "$1" ".[\$c] | ($2) // \"\"" "$R3_CODEBASES"; }

# r3_cb_path <codebase> <clone|worktrees>: that path, absolute (relative ones are under $MSX_ROOT).
r3_cb_path() {
    local p
    p=$(r3_cb "$1" ".$2")
    case "$p" in /*) echo "$p" ;; *) echo "$MSX_ROOT/$p" ;; esac
}

# r3_cb_env <codebase>: one KEY=value line per variable of the codebase's bench environment.
r3_cb_env() { jq -r --arg c "$1" '.[$c].env // {} | to_entries[] | "\(.key)=\(.value)"' "$R3_CODEBASES"; }

# r3_cb_filter <codebase> <workload>: the workload's Criterion case filter (D3-17), or an empty line.
r3_cb_filter() { jq -r --arg c "$1" --arg w "$2" '.[$c].filters[$w] // ""' "$R3_CODEBASES"; }

# r3_cb_cwd <codebase>: the absolute working directory of the codebase's bench processes:
# <clone>/<bench_cwd>, or the clone itself when no bench_cwd is configured (as the referee does;
# never the directory a script happened to be started in).
r3_cb_cwd() {
    local d
    d=$(r3_cb "$1" .bench_cwd)
    echo "$(r3_cb_path "$1" clone)${d:+/$d}"
}

# The pinned referee: built exactly once (plan Task 9), never by a script.
R3_PINNED_BIN=$MSX_WORK/target/r3-tool/debug/r3
# r3_referee_bin <script name>: prints the referee binary the script uses. That is the pinned one.
# $R3_BIN may name another only in script-test mode (R3_SCRIPT_TEST_DIR), and then says so loudly;
# anywhere else a non-pinned R3_BIN returns 1 with a message. Existence is the caller's check.
r3_referee_bin() {
    if [ -z "${R3_BIN:-}" ] || [ "$R3_BIN" = "$R3_PINNED_BIN" ]; then
        echo "$R3_PINNED_BIN"
        return 0
    fi
    if [ -z "${R3_SCRIPT_TEST_DIR:-}" ]; then
        echo "$1: R3_BIN=$R3_BIN is not the pinned referee $R3_PINNED_BIN; another referee is used in script-test mode only" >&2
        return 1
    fi
    echo "$1: *** SCRIPT TEST: using the referee $R3_BIN, NOT the pinned $R3_PINNED_BIN ***" >&2
    echo "$R3_BIN"
}

# r3_target_root <bench|test> <codebase>: the directory that holds one cargo target dir per commit
# (<root>/<sha12>) for build.sh (work/target/r3-bench-<codebase>) or test.sh (the dev cache volume,
# .../machsmith-r3/r3-test-<codebase>). One dir per commit: cargo names a workspace member's
# artifacts the same in every checkout and trusts file times, so a shared dir can hand one
# revision another revision's binary.
r3_target_root() {
    local base
    case "$1" in
        bench) base=$MSX_WORK/target ;;
        test) base=/home/dev/.cache-dev/targets/machsmith-r3 ;;
        *) echo "r3: r3_target_root: bench or test, not '$1'" >&2; return 1 ;;
    esac
    [ -z "${R3_SCRIPT_TEST_DIR:-}" ] || base=$R3_SCRIPT_TEST_DIR/target
    echo "$base/r3-$1-$2"
}

# Script self-tests only (round3/test_scripts.sh). With R3_SCRIPT_TEST_DIR=<dir> set, build.sh and
# test.sh read <dir>/codebases.json and write bins, the ledger, logs and cargo targets under <dir>,
# and mark every manifest and record `script_test: true` (the referee refuses such a manifest
# outside test mode). Returns 1 when the variable is unset, and 2 with a message when the directory
# resolves (links followed) to somewhere inside the machsmith repository: a self-test never writes
# there. A caller must stop on 2, not carry on as a real run.
r3_script_test() {
    [ -n "${R3_SCRIPT_TEST_DIR:-}" ] || return 1
    local real root
    real=$(realpath -m -- "$R3_SCRIPT_TEST_DIR") && root=$(realpath -m -- "$MSX_ROOT") || return 2
    case "$real/" in
        "$root"/*)
            echo "r3: R3_SCRIPT_TEST_DIR=$R3_SCRIPT_TEST_DIR resolves to $real, inside $root; a script self-test writes outside the repository" >&2
            return 2 ;;
    esac
    export R3_CODEBASES=$R3_SCRIPT_TEST_DIR/codebases.json
    export R3_BINS=$R3_SCRIPT_TEST_DIR/bins
    export R3_LEDGER=$R3_SCRIPT_TEST_DIR/ledger.jsonl
}
