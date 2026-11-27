# Sourced by every round 3 script. Do not execute.
# experiment/env.sh unsets CARGO_TARGET_DIR (the shared one must never be used).
. /home/dev/projects/machsmith/experiment/env.sh
export R3_ROOT=$MSX_ROOT/round3
export R3_CLONE=$MSX_WORK/cqlite-r3
export R3_WT=$MSX_WORK/cqlite-r3-wt
export R3_BINS=$MSX_WORK/r3-bins
export R3_LOCK=$MSX_WORK/r3.lock
export R3_LEDGER=$R3_ROOT/results/ledger.jsonl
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
