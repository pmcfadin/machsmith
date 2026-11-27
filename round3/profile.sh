#!/usr/bin/env bash
# profile.sh <codebase> <bin> <workload> <tag>: per-case perf profile of a pinned bench binary (does not build).
#   <codebase>  a key of round3/codebases.json; <workload> must be one of its workloads, and the bench
#               runs with exactly the codebase's configured environment on top of the inherited one
#   <bin>       the cargo-bench-profile binary the referee measures (build.sh output, spec D5)
# Output: $MSX_WORK/r3-profile/<codebase>/<tag>/<workload>/<case-slug>.{data,script,mmap}, cases.json, host.json
# Uses the pinned referee work/target/r3-tool/debug/r3 (or $R3_BIN) for the quiet wait and the core
# choice; never builds it (preflight.sh fails when it is missing).
# Env:    R3_PROFILE_CALLGRAPH=1  dwarf call graphs at -F 999, written under <tag>-cg/
#         R3_PROFILE_BRANCH=1     branch stacks (-j any_call,u, AMD LBRv2) at -F 999, written under <tag>-br/;
#                                 the script gains a brstack field (callers.py). Not with R3_PROFILE_CALLGRAPH.
#         R3_PROFILE_SHORT=1      first case only, --profile-time 2
#         R3_TEST_MODE=1          skip the quiet wait (host.json records test_mode true); short checks only
set -euo pipefail
. /home/dev/projects/machsmith/round3/env.sh

[ $# -eq 4 ] || { echo "usage: profile.sh <codebase> <bin> <workload> <tag>" >&2; exit 2; }
cb=$1 bin=$2 workload=$3 tag=$4
command -v jq >/dev/null || { echo "profile.sh: jq is required" >&2; exit 1; }
r3_require_workload "$cb" "$workload" || exit 2
[ -x "$bin" ] || { echo "profile.sh: $bin is not an executable" >&2; exit 1; }
# The bench's environment: CQLITE_DATASETS_ROOT only if the codebase configures it, plus its `env`.
mapfile -t cbenv < <(r3_cb_env "$cb")
benv=(env -u CQLITE_DATASETS_ROOT ${cbenv[@]+"${cbenv[@]}"})

test_mode=${R3_TEST_MODE:-0}
callgraph=${R3_PROFILE_CALLGRAPH:-0}
branch=${R3_PROFILE_BRANCH:-0}
if [ "$callgraph" = 1 ] && [ "$branch" = 1 ]; then
    echo "profile.sh: R3_PROFILE_BRANCH=1 and R3_PROFILE_CALLGRAPH=1 are mutually exclusive; set one" >&2
    exit 2
fi
"$R3_ROOT/preflight.sh" "$cb" || exit 1
r3_require_unlocked || exit 1
short=${R3_PROFILE_SHORT:-0}
r3bin=${R3_BIN:-$MSX_WORK/target/r3-tool/debug/r3}

# Profiling is a measurement: hold the lock for the whole run, then wait for a quiet host.
exec 9>"$R3_LOCK"
flock -n 9 || { echo "profile.sh: $R3_LOCK is held by a measurement run" >&2; exit 1; }

if [ "$test_mode" = 1 ]; then
    read -r l1 l5 l15 _ < /proc/loadavg
    snap=$(jq -n --argjson a "$(date +%s)" --argjson l1 "$l1" --argjson l5 "$l5" --argjson l15 "$l15" \
        '{at_unix:$a, load1:$l1, load5:$l5, load15:$l15, cargo_rustc_pids:[], core:null}')
else
    [ -x "$r3bin" ] || { echo "profile.sh: r3 binary $r3bin missing (the pinned referee is built once, plan Task 9; or set R3_BIN)" >&2; exit 1; }
    snap=$("$r3bin" quiet-wait)
fi
core=$(jq -r '.core // empty' <<<"$snap")
core_source=chosen
if [ -n "${R3_PROFILE_CORE:-}" ]; then
    core=$R3_PROFILE_CORE; core_source=R3_PROFILE_CORE
fi
[ -n "$core" ] || { [ -x "$r3bin" ] && core=$("$r3bin" choose-core); }
[ -n "$core" ] || { echo "profile.sh: cannot choose a core (r3 binary missing)" >&2; exit 1; }

scriptfields=ip,sym,symoff,dso
if [ "$callgraph" = 1 ]; then
    tagdir="$tag-cg"; freq=999; cgargs=(--call-graph dwarf,16384)
elif [ "$branch" = 1 ]; then
    tagdir="$tag-br"; freq=999; cgargs=(-j any_call,u); scriptfields=ip,sym,symoff,dso,brstack
else
    tagdir="$tag"; freq=4999; cgargs=()
fi
out=$MSX_WORK/r3-profile/$cb/$tagdir/$workload
mkdir -p "$out"
ptime=20; [ "$short" = 1 ] && ptime=2

jq --arg cb "$cb" --arg tag "$tagdir" --arg workload "$workload" --arg bin "$bin" --argjson test "$([ "$test_mode" = 1 ] && echo true || echo false)" \
    --argjson core "$core" --arg csrc "$core_source" --argjson freq "$freq" --argjson ptime "$ptime" --argjson cg "$([ "$callgraph" = 1 ] && echo true || echo false)" \
    --argjson br "$([ "$branch" = 1 ] && echo true || echo false)" \
    --arg perf "$(perf --version)" --arg kernel "$(uname -r)" \
    '. + {codebase:$cb, tag:$tag, workload:$workload, bin:$bin, test_mode:$test, core:$core, core_source:$csrc, freq:$freq, profile_time:$ptime, callgraph:$cg, branch:$br, perf:$perf, kernel:$kernel}' \
    <<<"$snap" > "$out/host.json"

# Case ids: lines ending ": benchmark" (Criterion's --list), without the suffix.
mapfile -t ids < <("${benv[@]}" "$bin" --list 2>/dev/null | sed -n 's/: benchmark$//p')
[ "${#ids[@]}" -gt 0 ] || { echo "profile.sh: $bin lists no benchmark cases" >&2; exit 1; }
[ "$short" = 1 ] && ids=("${ids[0]}")

escape_regex() { sed -e 's/[][\\.^$*+?(){}|]/\\&/g' <<<"$1"; }
slugify() { sed -e 's/[^A-Za-z0-9._-]/_/g' <<<"$1"; }

declare -A seen
cases='{}'
for id in "${ids[@]}"; do
    slug=$(slugify "$id")
    if [ -n "${seen[$slug]:-}" ]; then slug="$slug-$(printf '%s' "$id" | sha256sum | cut -c1-8)"; fi
    seen[$slug]=1
    cases=$(jq --arg s "$slug" --arg id "$id" '. + {($s): $id}' <<<"$cases")
    re="^$(escape_regex "$id")\$"
    echo "profile.sh: $slug ($ptime s, core $core)" >&2
    "${benv[@]}" taskset -c "$core" perf record -e cycles:u -F "$freq" "${cgargs[@]}" -o "$out/$slug.data" -- \
        "$bin" --bench --profile-time "$ptime" "$re" >"$out/$slug.run.log" 2>&1
    perf script --no-demangle -i "$out/$slug.data" -F "$scriptfields" > "$out/$slug.script" 2>/dev/null
    # Load addresses of the executable mappings; attribute.py needs the libc bias to name stripped-libc functions.
    perf script --show-mmap-events -i "$out/$slug.data" -F ip 2>/dev/null | command grep 'PERF_RECORD_MMAP2.* r-xp ' \
        > "$out/$slug.mmap" || true
    echo "profile.sh: $slug: $(wc -l < "$out/$slug.script") script lines" >&2
done
printf '%s\n' "$cases" | jq -S . > "$out/cases.json"
echo "$out"
