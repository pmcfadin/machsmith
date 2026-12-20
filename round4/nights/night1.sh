#!/usr/bin/env bash
# Round 4, night 1 (2026-12-19 22:00 UTC): Test 1, the allocator counterfactual.
#   ws0  (end to end, round4/ws0ab.py): null on base, then base vs mimalloc, jemalloc, slab
#   read (Criterion, r4 referee):        null on base, then proposals mimalloc, jemalloc, slab
# slab is the near-free allocator counterfactual that replaced the bump arm (D4-7).
# Every arm is a pinned binary from round4/build.sh. Nothing starts that cannot end by 07:50 (D3-23).
# Launch detached:  setsid nohup round4/nights/night1.sh >/dev/null 2>&1 &
cd /home/dev/projects/machsmith || exit 1
. round4/env.sh
while [ "$(date -u +%H)" -ge 8 ] && [ "$(date -u +%H)" -lt 22 ]; do sleep 120; done
log=work/r4/night1.log
R=work/target/r4-tool/debug/r4
C=$R4_BINS/cqlite
B=$C/${R4_BASE:?R4_BASE (sha12 of r4/base) must be set}
M=$C/${R4_MIMALLOC:?}; J=$C/${R4_JEMALLOC:?}; S=$C/${R4_SLAB:?}
left() { if [ "$(date -u +%H)" -lt 8 ]; then echo $(( $(date -u -d 'today 07:50' +%s) - $(date -u +%s) )); else echo $(( $(date -u -d 'tomorrow 07:50' +%s) - $(date -u +%s) )); fi; }
step() { # step <min-seconds-needed> <label> <command...>
  local need=$1 label=$2; shift 2
  local l; l=$(left)
  if [ "$l" -lt "$need" ]; then echo "== $label skipped $(date -u +%H:%M): $l s left, $need needed" >>$log; last=; return 2; fi
  echo "== $label start $(date -u +%H:%M) load $(cut -d' ' -f1-3 /proc/loadavg)" >>$log
  out=$(timeout -k 10 "$l" "$@" 2>>$log); rc=$?
  echo "== $label exit $rc $(date -u +%H:%M): $out" >>$log
  last=$out; return $rc
}
for f in $B/ws0-scan-bench $B/read; do
  [ -e $f.copy ] || { cp $f $f.copy && cp $f.meta.json $f.copy.meta.json; }
done
echo "== night1 begins $(date -u +%H:%M)" >>$log
$R quiet-wait >>$log 2>&1

# ws0: null first, then the three allocators against it (R4_SKIP_WS0=1: read only, a rerun)
wnull=
[ -z "$R4_SKIP_WS0" ] && step 2400 ws0-null python3 round4/ws0ab.py --kind null --base $B/ws0-scan-bench --cand $B/ws0-scan-bench.copy --note "test 1 ws0 null"
[ -z "$R4_SKIP_WS0" ] && wnull=$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["id"] if json.loads(sys.argv[1])["status"]=="OK" else "")' "$last" 2>/dev/null)
if [ -n "$wnull" ]; then
  step 2400 ws0-mimalloc python3 round4/ws0ab.py --kind compare --null $wnull --base $B/ws0-scan-bench --cand $M/ws0-scan-bench --note "test 1 mimalloc"
  step 2400 ws0-jemalloc python3 round4/ws0ab.py --kind compare --null $wnull --base $B/ws0-scan-bench --cand $J/ws0-scan-bench --note "test 1 jemalloc"
  step 2400 ws0-slab python3 round4/ws0ab.py --kind compare --null $wnull --base $B/ws0-scan-bench --cand $S/ws0-scan-bench --note "test 1 slab counterfactual"
fi

# read: the referee's protocol (null 40 sessions, proposals 20)
step 4500 read-null $R run --kind null --codebase cqlite --workload read --base $B/read --cand $B/read.copy
rnull=$(awk '{print $1}' <<<"$last"); rst=$(awk '{print $2}' <<<"$last")
if [ "$rst" = OK ]; then
  step 2400 read-mimalloc $R run --kind proposal --codebase cqlite --workload read --base $B/read --cand $M/read --null $rnull --rule alloc-mimalloc
  step 2400 read-slab     $R run --kind proposal --codebase cqlite --workload read --base $B/read --cand $S/read --null $rnull --rule alloc-slab
  step 2400 read-jemalloc $R run --kind proposal --codebase cqlite --workload read --base $B/read --cand $J/read --null $rnull --rule alloc-jemalloc
fi
echo "== night1 ends $(date -u +%H:%M)" >>$log
