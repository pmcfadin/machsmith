#!/usr/bin/env bash
# Round 4, night 3 (2026-12-21 22:00 UTC): Test 1's read proposals, then Test 3B's referee verdict on arrow-rs.
# (Night 2 was lost: its launcher died with the session, D4-11; Test 2B moves to 2026-12-22.)
# A null on the arrow-rs base (f90e061326bd, workload arrow_writer, the "/default$" cases) gives the
# band and T; then the Fixer's change (r4/t3b-fix, approved by the Reviewer) runs as a proposal
# whose one target is struct_non_null/default (round4/t3b/targets.json). First, Test 1's three
# `read` proposals (mimalloc, slab, jemalloc) against the `read` null L4-000006: on 2026-12-21 two
# failed the noise gate after 06:30 and the third did not fit (D4-11).
# Env: R4_ARROW_BASE, R4_ARROW_CAND (sha12 of the pinned arrow_writer binaries);
#      R4_READ_NULL (ledger id of the read null; empty skips the read arms).
# Nothing starts that cannot end by 07:50 (D3-23).
cd /home/dev/projects/machsmith || exit 1
. round4/env.sh
while [ "$(date -u +%H)" -ge 8 ] && [ "$(date -u +%H)" -lt 22 ]; do sleep 120; done
log=work/r4/night3.log
R=work/target/r4-tool/debug/r4
A=$R4_BINS/arrow-rs
AB=$A/${R4_ARROW_BASE:?}; AC=$A/${R4_ARROW_CAND:?}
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
[ -e $AB/arrow_writer.copy ] || { cp $AB/arrow_writer $AB/arrow_writer.copy && cp $AB/arrow_writer.meta.json $AB/arrow_writer.copy.meta.json; }
echo "== night3 begins $(date -u +%H:%M)" >>$log
$R quiet-wait >>$log 2>&1
if [ -n "${R4_READ_NULL:-}" ]; then
  C=$R4_BINS/cqlite
  for a in mimalloc:87b47f669336 slab:573da9d07626 jemalloc:00928b3b3176; do
    step 2400 read-${a%%:*} $R run --kind proposal --codebase cqlite --workload read --base $C/ab61cfab90dd/read --cand $C/${a#*:}/read --null $R4_READ_NULL --rule alloc-${a%%:*}
  done
fi
step 14000 arrow-null $R run --kind null --codebase arrow-rs --workload arrow_writer --base $AB/arrow_writer --cand $AB/arrow_writer.copy
nid=$(awk '{print $1}' <<<"$last"); nst=$(awk '{print $2}' <<<"$last")
if [ "$nst" = OK ]; then
  step 7000 arrow-t3b $R run --kind proposal --codebase arrow-rs --workload arrow_writer --base $AB/arrow_writer --cand $AC/arrow_writer --null $nid --targets round4/t3b/targets.json --rule t3b-dict-key-u32
fi
echo "== night3 ends $(date -u +%H:%M)" >>$log
