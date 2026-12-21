#!/usr/bin/env bash
# Round 4, Test 3B: build and test an arrow-rs change on the freeside build pod (D4-10), never on
# the measurement host. pod-check.sh <host worktree of work/arrow-rs-r3> test|bench|build
#   The worktree's full change against the base (committed or not, new files included) is applied
#   to a clean checkout of the base in the pod, then:
#   test   round 3's arrow-rs test command (codebases.json): cargo test -p parquet, default features
#          and --all-features, toolchain 1.97.1
#   bench  a short Criterion run of arrow_writer ^struct_non_null/default$ (freeside timings are
#          a smoke signal only: a different CPU; the verdict is the referee's, on the host)
#   build  cargo check of parquet with the bench features, all targets
# Output: the run's log in the pod at /work/check-<mode>.log; prints its summary lines and exits
# with cargo's status. One run at a time (flock in the pod).
set -euo pipefail
wt=${1:?usage: pod-check.sh <worktree> test|bench|build}; mode=${2:?mode}
BASE=f90e061326bd821a7af09281d9e92de6f3b603d9
export KUBECONFIG=/home/dev/.freeside/claude-r4-build/kubeconfig
git -C "$wt" add -A -N
patch=$(mktemp); trap 'rm -f "$patch"' EXIT
git -C "$wt" diff --binary "$BASE" -- . > "$patch"
echo "pod-check: $(git -C "$wt" diff --stat "$BASE" | tail -1)" >&2
kubectl cp "$patch" builder:/work/change.patch >/dev/null
case $mode in
  test)  run='cargo test -p parquet --no-fail-fast; a=$?; cargo test -p parquet --all-features --no-fail-fast; b=$?; [ $a -eq 0 ] && [ $b -eq 0 ]' ;;
  bench) run="cargo bench -p parquet --features arrow,test_common,experimental --bench arrow_writer -- --warm-up-time 1 --measurement-time 5 --noplot '^struct_non_null/default\$'" ;;
  build) run='cargo check -p parquet --features arrow,test_common,experimental --all-targets' ;;
  *) echo "pod-check: mode is test, bench or build" >&2; exit 2 ;;
esac
kubectl exec builder -- sh -c "
  exec 9>/work/check.lock; flock 9
  cd /work/arrow-rs-r3 && git checkout -q -f $BASE && git clean -fdq && git submodule update -q
  [ -s /work/change.patch ] && git apply --whitespace=nowarn /work/change.patch
  export RUSTUP_TOOLCHAIN=1.97.1 CARGO_BUILD_JOBS=6 PARQUET_TEST_DATA=/work/arrow-rs-r3/parquet-testing/data ARROW_TEST_DATA=/work/arrow-rs-r3/testing/data
  ( $run ) > /work/check-$mode.log 2>&1; rc=\$?
  grep -E '^(error|warning: unused)|^test result|FAILED|panicked|time:|^EXIT' /work/check-$mode.log | sort | uniq -c | sort -rn | head -25
  echo pod-check exit \$rc; exit \$rc"
