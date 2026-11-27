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
export CQLITE_DATASETS_ROOT=/home/dev/projects/cqlite/test-data/datasets
# R3_BASE: set in Task 6 (DECISIONS). Until then it is unset; a script that needs it calls
# r3_require_base.
unset R3_BASE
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

# Returns 1 with a message while R3_BASE is unset (the base commit is recorded in Task 6).
r3_require_base() {
    [ -n "${R3_BASE:-}" ] && return 0
    echo "r3: R3_BASE is not set; the round 3 base commit is set in Task 6 (round3/DECISIONS.md)" >&2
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
