#!/usr/bin/env bash
# Round 4, night 6 (night of 2026-12-28 to 29, Pacific): the first loop run on CQLite, `r4/lowercase-fix` against `r4/base`
# (D4-17). In order: the target, ws0 (end to end), against null L4-000001; then the read cross-check against
# null L4-000006; then partition_lookup and decode, each with a null on this base followed by the comparison.
# Both existing nulls are under 14 days old on the same base, toolchain, kernel and corpus (design 5.4).
# Env: R4_CAND (sha12 of the reviewed fix's pinned binaries). R4_NIGHT_DRY=1: check inputs and exit.
# The window is 22:00 to 08:00 Pacific, the owner's night (D4-21); log times are UTC.
# Nothing starts that cannot end by 07:50 Pacific. Run as a systemd user unit (D4-11).
cd /home/dev/projects/machsmith || exit 1
. round4/env.sh
log=work/r4/night6.log
R=work/target/r4-tool/debug/r4
B=$R4_BINS/cqlite/ab61cfab90dd; C=$R4_BINS/cqlite/${R4_CAND:?}
for b in ws0-scan-bench read partition_lookup decode; do
  for d in $B $C; do
    [ -x $d/$b ] && [ "$(sha256sum <$d/$b | cut -d' ' -f1)" = "$(jq -r .sha256 $d/$b.meta.json)" ] || { echo "night6: bad or missing $d/$b" >&2; exit 1; }
  done
  [ -e $B/$b.copy ] || { cp $B/$b $B/$b.copy && cp $B/$b.meta.json $B/$b.copy.meta.json; }
done
[ -x $R ] && [ -x "$R3_PERF" ] && [ -d work/ws0-corpus ] || { echo "night6: referee, perf or corpus missing" >&2; exit 1; }
[ -z "$R4_NIGHT_DRY" ] || { echo "night6: inputs OK"; exit 0; }
pt() { TZ=America/Los_Angeles date "$@"; }
while [ "$(pt +%H)" -ge 8 ] && [ "$(pt +%H)" -lt 22 ]; do sleep 60; done
left() { local d=today; [ "$(pt +%H)" -lt 8 ] || d=tomorrow; echo $(( $(pt -d "$d 07:50" +%s) - $(date +%s) )); }
step() { # step <min-seconds-needed> <label> <command...>
  local need=$1 label=$2; shift 2
  local l; l=$(left)
  if [ "$l" -lt "$need" ]; then echo "== $label skipped $(date -u +%H:%M): $l s left, $need needed" >>$log; last=; return 2; fi
  echo "== $label start $(date -u +%H:%M) load $(cut -d' ' -f1-3 /proc/loadavg)" >>$log
  out=$(timeout -k 10 "$l" "$@" 2>>$log); rc=$?
  echo "== $label exit $rc $(date -u +%H:%M): $out" >>$log
  last=$out; return $rc
}
prop() { step $1 $2-lowercase $R run --kind proposal --codebase cqlite --workload $2 --base $B/$2 --cand $C/$2 --null $3 --rule lowercase-type-name; }
cross() { # cross <null-seconds> <proposal-seconds> <workload>
  step $1 $3-null $R run --kind null --codebase cqlite --workload $3 --base $B/$3 --cand $B/$3.copy
  [ "$(awk '{print $2}' <<<"$last")" = OK ] && prop $2 $3 "$(awk '{print $1}' <<<"$last")"
}
echo "== night6 begins $(date -u +%H:%M) cand $R4_CAND" >>$log
$R quiet-wait >>$log 2>&1
step 2400 ws0-lowercase python3 round4/ws0ab.py --kind compare --null L4-000001 --base $B/ws0-scan-bench --cand $C/ws0-scan-bench --note "loop run 1: lowercase type names"
prop 3000 read L4-000006
cross 3600 1800 partition_lookup
cross 13000 7500 decode
echo "== night6 ends $(date -u +%H:%M)" >>$log
