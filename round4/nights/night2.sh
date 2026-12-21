#!/usr/bin/env bash
# Round 4, night 2 (moved to 2026-12-22 22:00 UTC, D4-11): Test 2B, code-layout noise on `decode`.
# The same source (r4/base) linked with lld's --shuffle-sections=*=<seed>, seeds 1 to 4
# (round4/layout/build-layout.sh). A byte-identical null on seed 1 gives the usual band b and T;
# then seeds 2, 3 and 4 run against seed 1 as proposals (20 sessions each). Same code, so every
# verdict should be TIED: anything else is a layout false positive, and the spread of the three
# intervals is the layout band to set next to b. Nothing starts that cannot end by 07:50 (D3-23).
cd /home/dev/projects/machsmith || exit 1
. round4/env.sh
while [ "$(date -u +%H)" -ge 8 ] && [ "$(date -u +%H)" -lt 22 ]; do sleep 120; done
log=work/r4/night2.log
R=work/target/r4-tool/debug/r4
L=$R4_BINS/cqlite/layout
left() { if [ "$(date -u +%H)" -lt 8 ]; then echo $(( $(date -u -d 'today 07:50' +%s) - $(date -u +%s) )); else echo $(( $(date -u -d 'tomorrow 07:50' +%s) - $(date -u +%s) )); fi; }
step() {
  local need=$1 label=$2; shift 2
  local l; l=$(left)
  if [ "$l" -lt "$need" ]; then echo "== $label skipped $(date -u +%H:%M): $l s left, $need needed" >>$log; last=; return 2; fi
  echo "== $label start $(date -u +%H:%M) load $(cut -d' ' -f1-3 /proc/loadavg)" >>$log
  out=$(timeout -k 10 "$l" "$@" 2>>$log); rc=$?
  echo "== $label exit $rc $(date -u +%H:%M): $out" >>$log
  last=$out; return $rc
}
[ -e $L-1/decode.copy ] || { cp $L-1/decode $L-1/decode.copy && cp $L-1/decode.meta.json $L-1/decode.copy.meta.json; }
echo "== night2 begins $(date -u +%H:%M)" >>$log
step 13000 decode-null-seed1 $R run --kind null --codebase cqlite --workload decode --base $L-1/decode --cand $L-1/decode.copy
nid=$(awk '{print $1}' <<<"$last"); nst=$(awk '{print $2}' <<<"$last")
if [ "$nst" = OK ]; then
  for s in 2 3 4; do
    step 6200 decode-layout-$s $R run --kind proposal --codebase cqlite --workload decode --base $L-1/decode --cand $L-$s/decode --null $nid --rule layout-seed-$s
  done
fi
echo "== night2 ends $(date -u +%H:%M)" >>$log
