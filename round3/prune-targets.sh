#!/usr/bin/env bash
# prune-targets.sh <codebase> <sha12> <bench|test>: delete exactly one per-commit cargo target dir,
#   bench  work/target/r3-bench-<codebase>/<sha12>                              (build.sh)
#   test   /home/dev/.cache-dev/targets/machsmith-r3/r3-test-<codebase>/<sha12>  (test.sh)
# and nothing else. Refuses: an unknown codebase, a <sha12> that is not 12 lowercase hex digits, a
# directory that is missing, is a symbolic link, or does not resolve to a direct child of its root,
# and any run while work/r3.lock is held. Pinned binaries (work/r3-bins) are never touched: a pruned
# revision's binaries stay, only its build cache goes.
set -euo pipefail
. /home/dev/projects/machsmith/round3/env.sh

fail() { echo "prune-targets.sh: $*" >&2; exit 1; }
[ $# -eq 3 ] || { echo "usage: prune-targets.sh <codebase> <sha12> <bench|test>" >&2; exit 2; }
cb=$1 sha12=$2 which=$3
command -v jq >/dev/null || fail "jq is required"
st_rc=0; r3_script_test || st_rc=$?
case $st_rc in 0|1) ;; *) exit 1 ;; esac
r3_require_codebase "$cb" || exit 2
[[ $sha12 =~ ^[0-9a-f]{12}$ ]] || fail "'$sha12' is not 12 lowercase hex digits"
case "$which" in bench|test) ;; *) fail "the third argument is bench or test, not '$which'" ;; esac
r3_require_unlocked || exit 1

root=$(r3_target_root "$which" "$cb")
dir=$root/$sha12
[ ! -L "$dir" ] || fail "$dir is a symbolic link; refusing"
[ -d "$dir" ] || fail "$dir does not exist"
real_root=$(realpath -e -- "$root") || fail "cannot resolve $root"
real_dir=$(realpath -e -- "$dir") || fail "cannot resolve $dir"
[ "$real_dir" = "$real_root/$sha12" ] || fail "$dir resolves to $real_dir, not to $real_root/$sha12; refusing"
case "$(basename "$real_root")" in "r3-bench-$cb"|"r3-test-$cb") ;; *) fail "$real_root is not a per-commit target root; refusing" ;; esac

size=$(du -sh "$real_dir" 2>/dev/null | cut -f1)
rm -rf -- "$real_dir"
echo "prune-targets.sh: removed $real_dir (${size:-?})"
