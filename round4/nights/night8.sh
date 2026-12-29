#!/usr/bin/env bash
# Round 4, night 8: the comparisons `r4/lowercase-fix` still owes, and the planted-change check for `ws0`
# (design 5.4). Order: planted slowdown and no-op on `ws0` (null L4-000001), `decode` against L4-000025,
# then a `read` null (up to 2 tries; L4-000026 failed on host load) and `read` against it.
# Replaces night7.sh's props part, which would have used a stale `read` null.
# Env: R4_CAND, R4_SLOW, R4_NOOP (sha12 directories). R4_NIGHT_DRY=1: check inputs and exit.
# The window is 22:00 to 08:00 Pacific (D4-21); log times are UTC. Nothing starts that cannot end by 07:50.
cd /home/dev/projects/machsmith || exit 1
. round4/env.sh
log=work/r4/night8.log
R=work/target/r4-tool/debug/r4
B=$R4_BINS/cqlite/ab61cfab90dd; C=$R4_BINS/cqlite/${R4_CAND:?}
S=$R4_BINS/cqlite/${R4_SLOW:?}; N=$R4_BINS/cqlite/${R4_NOOP:?}
chk() { [ -x $1 ] && [ "$(sha256sum <$1 | cut -d' ' -f1)" = "$(jq -r .sha256 $1.meta.json)" ] || { echo "night8: bad or missing $1" >&2; exit 1; }; }
chk $S/ws0-scan-bench; chk $N/ws0-scan-bench
for b in ws0-scan-bench read partition_lookup decode; do
  for d in $B $C; do
    [ -x $d/$b ] && [ "$(sha256sum <$d/$b | cut -d' ' -f1)" = "$(jq -r .sha256 $d/$b.meta.json)" ] || { echo "night8: bad or missing $d/$b" >&2; exit 1; }
  done
  [ -e $B/$b.copy ] || { cp $B/$b $B/$b.copy && cp $B/$b.meta.json $B/$b.copy.meta.json; }
done
[ -x $R ] && [ -x "$R3_PERF" ] && [ -d work/ws0-corpus ] || { echo "night8: referee, perf or corpus missing" >&2; exit 1; }
[ -z "$R4_NIGHT_DRY" ] || { echo "night8: inputs OK"; exit 0; }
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
echo "== night8 begins $(date -u +%H:%M) cand $R4_CAND" >>$log
$R quiet-wait >>$log 2>&1
ws0() { step 1500 ws0-$1 python3 round4/ws0ab.py --kind compare --null L4-000001 --base $B/ws0-scan-bench --cand $2/ws0-scan-bench --note "planted-change check: $1"; }
ws0 planted-slowdown $S
ws0 planted-noop $N
prop 7500 decode L4-000025
for try in 1 2; do
  step 5400 read-null-$try $R run --kind null --codebase cqlite --workload read --base $B/read --cand $B/read.copy
  if [ "$(awk '{print $2}' <<<"$last")" = OK ]; then prop 3000 read "$(awk '{print $1}' <<<"$last")"; break; fi
done
echo "== night8 ends $(date -u +%H:%M)" >>$log
