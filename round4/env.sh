# Sourced by round 4 scripts. Round 3's environment (perf shim, cargo rules, lock) plus round 4's
# own referee, ledger and codebases file. Rounds 1 to 3 stay frozen; nothing here edits them.
. /home/dev/projects/machsmith/round3/env.sh
export R4_ROOT=$MSX_ROOT/round4
export R3_CODEBASES=$R4_ROOT/codebases.json
export R3_LEDGER=$R4_ROOT/results/ledger.jsonl
export R4_BINS=$MSX_WORK/r4-bins
# The measurement lock is round 3's on purpose: a round 3 and a round 4 run can never overlap.
export R4_PINNED_BIN=$MSX_WORK/target/r4-tool/debug/r4
