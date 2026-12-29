#!/usr/bin/env bash
# Round 4, night 7: what night 6 left over for `r4/lowercase-fix` (D4-22). R4_PART=null takes a fresh `read`
# null (L4-000006 is past the referee's 7-day limit); R4_PART=props runs the `read` comparison against the
# newest OK `read` null on this base, then the `decode` one against L4-000025.
# Env: R4_CAND, R4_PART. R4_NIGHT_DRY=1: check inputs and exit.
# The window is 22:00 to 08:00 Pacific (D4-21); log times are UTC. Nothing starts that cannot end by 07:50.
cd /home/dev/projects/machsmith || exit 1
. round4/env.sh
log=work/r4/night7.log
R=work/target/r4-tool/debug/r4
B=$R4_BINS/cqlite/ab61cfab90dd; C=$R4_BINS/cqlite/${R4_CAND:?}
for b in ws0-scan-bench read partition_lookup decode; do
  for d in $B $C; do
    [ -x $d/$b ] && [ "$(sha256sum <$d/$b | cut -d' ' -f1)" = "$(jq -r .sha256 $d/$b.meta.json)" ] || { echo "night7: bad or missing $d/$b" >&2; exit 1; }
  done
  [ -e $B/$b.copy ] || { cp $B/$b $B/$b.copy && cp $B/$b.meta.json $B/$b.copy.meta.json; }
done
[ -x $R ] && [ -x "$R3_PERF" ] && [ -d work/ws0-corpus ] || { echo "night7: referee, perf or corpus missing" >&2; exit 1; }
[ -z "$R4_NIGHT_DRY" ] || { echo "night7: inputs OK"; exit 0; }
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
echo "== night7 begins $(date -u +%H:%M) cand $R4_CAND" >>$log
$R quiet-wait >>$log 2>&1
case ${R4_PART:?} in
  null) step 5400 read-null $R run --kind null --codebase cqlite --workload read --base $B/read --cand $B/read.copy ;;
  props)
    n=$(jq -rs --arg s "$(sha256sum <$B/read | cut -d' ' -f1)" '[.[] | select(.kind=="null" and .workload=="read" and .status=="OK" and .base.sha256==$s)] | last | .id' $R3_LEDGER)
    prop 3000 read "$n"
    prop 7500 decode L4-000025 ;;
esac
echo "== night7 ends $(date -u +%H:%M)" >>$log
