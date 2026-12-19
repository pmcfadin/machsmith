#!/usr/bin/env bash
# contained.sh [--mem 16G] -- <cmd> [args...]: run a ws0 measurement in a memory-capped scope.
# Round 4's stand-in for CQLite's test-data/scripts/perf-run-contained.sh (D4-3): the same cap
# (MemoryMax, no swap, the offending process dies instead of the host), through the dev user's own
# systemd manager instead of sudo, and with the precondition "MemAvailable >= 2 x cap" in place of
# "Committed_AS < 95% of CommitLimit". On this host the commit figure sits above 100% from other
# sessions' long-lived processes (overcommit mode 0, so it is not a limit), while >100 GiB is free.
set -euo pipefail
mem=16G
if [ "${1:-}" = "--mem" ]; then mem=$2; shift 2; fi
[ "${1:-}" = "--" ] && shift
[ $# -gt 0 ] || { echo "usage: contained.sh [--mem 16G] -- <cmd> [args...]" >&2; exit 2; }
case $mem in *G) cap_kib=$(( ${mem%G} * 1024 * 1024 )) ;; *) echo "contained.sh: --mem must be <n>G" >&2; exit 2 ;; esac
avail=$(awk '/MemAvailable:/{print $2}' /proc/meminfo)
if [ "$avail" -lt $(( 2 * cap_kib )) ]; then
    echo "contained.sh: REFUSING: MemAvailable ${avail} KiB < 2 x cap ($mem)" >&2
    exit 3
fi
exec systemd-run --user --scope --collect --quiet -p MemoryMax="$mem" -p MemorySwapMax=0 -- "$@"
