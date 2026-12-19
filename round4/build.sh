#!/usr/bin/env bash
# Round 4 copy of round3/build.sh (rounds 1 to 3 stay frozen). Differences: binaries go to
# $R4_BINS (work/r4-bins), cargo targets to work/target/r4-bench-<codebase>/<sha12>, and the bench
# `ws0-scan-bench` (CQLite only) is built as the release binary of package ws0-corpus-gen, the
# profile CQLite ships (fat LTO, codegen-units 1), rather than as a Criterion bench.
# build.sh <codebase> <rev> <bench>: build a bench of a codebase at <rev> into a pinned binary plus manifest.
#   <codebase>  a key of round3/codebases.json (clone, worktrees, package and features come from it)
#   <rev>       sha or branch name in the codebase's clone
#   <bench>     one of the codebase's workloads (the Criterion bench target of the same name)
#   prints: <path> <sha256>
# Binary:   $R3_BINS/<codebase>/<sha12>/<bench>   Manifest: the same path plus .meta.json, with
#           {codebase, commit (40 hex), branch, bench, package, features, sha256, built_at, rustc}
# Built with `cargo bench --locked --no-run`. Refused: a worktree that is not exactly its commit
# before or after the build (modified, untracked or ignored files), and an existing pinned binary
# whose sha256 differs from the one just built (both are printed; nothing is overwritten).
# Cargo target: work/target/r3-bench-<codebase>/<sha12>, one per commit, so a build of one revision
#           can never hand another revision its artifact (remove one with prune-targets.sh).
set -euo pipefail
. /home/dev/projects/machsmith/round4/env.sh

[ $# -eq 3 ] || { echo "usage: build.sh <codebase> <rev> <bench>" >&2; exit 2; }
cb=$1 rev=$2 bench=$3
command -v jq >/dev/null || { echo "build.sh: jq is required" >&2; exit 1; }
script_test=false
st_rc=0; r3_script_test || st_rc=$?
case $st_rc in 0) script_test=true ;; 1) ;; *) exit 1 ;; esac
if [ "$bench" = ws0-scan-bench ]; then
    [ "$cb" = cqlite ] || { echo "build.sh: ws0-scan-bench is a CQLite bench" >&2; exit 2; }
else
    r3_require_workload "$cb" "$bench" || exit 2
fi
r3_require_unlocked || exit 1

clone=$(r3_cb_path "$cb" clone)
wtroot=$(r3_cb_path "$cb" worktrees)
package=$(r3_cb "$cb" .package)
features=$(r3_cb "$cb" .features)
[ -d "$clone" ] || { echo "build.sh: the clone of $cb, $clone, does not exist" >&2; exit 1; }
[ -n "$package" ] || { echo "build.sh: codebase $cb has no package in $R3_CODEBASES" >&2; exit 1; }

sha=$(git -C "$clone" rev-parse --verify "$rev^{commit}") || { echo "build.sh: cannot resolve $rev in $clone" >&2; exit 1; }
sha12=${sha:0:12}
wt=$wtroot/$sha12
tdir=$MSX_WORK/target/r4-bench-$cb/$sha12
[ -z "${R3_SCRIPT_TEST_DIR:-}" ] || tdir=$R3_SCRIPT_TEST_DIR/target/r4-bench-$cb/$sha12
mkdir -p "$tdir"
have=$(df -BG --output=avail "$tdir" 2>/dev/null | tail -n 1 | tr -dc '0-9')
min=${R3_BUILD_MIN_FREE_GIB:-10}
if [ -z "$have" ] || [ "$have" -lt "$min" ]; then
    echo "build.sh: refusing to start: the volume of $tdir has ${have:-unknown} GiB available, need >= $min GiB" >&2
    exit 1
fi
echo "build.sh: cargo target dir $tdir" >&2

# require_clean <when>: the worktree is exactly its commit: nothing modified, nothing untracked and
# nothing ignored either (an ignored .cargo/config.toml would change the build without a trace).
require_clean() {
    local dirty
    dirty=$(git -C "$wt" status --porcelain --ignored) || { echo "build.sh: git status failed in $wt" >&2; exit 1; }
    if [ -n "$dirty" ]; then
        echo "build.sh: worktree $wt has uncommitted changes $1; refusing to build from it or to pin its binary:" >&2
        printf '%s\n' "$dirty" | head -n 20 >&2
        exit 1
    fi
}
if [ -e "$wt" ]; then
    # an existing worktree is reused only as git left it: a binary is never built from edited sources
    require_clean "before the build"
else
    mkdir -p "$wtroot"
    git -C "$clone" worktree add --detach "$wt" "$sha" >&2
fi
[ "$(git -C "$wt" rev-parse HEAD)" = "$sha" ] || { echo "build.sh: $wt is not at $sha" >&2; exit 1; }

# The branch the caller named if <rev> is one, else the first local branch at that commit.
branch=""
if git -C "$clone" show-ref --verify --quiet "refs/heads/$rev"; then branch=$rev
else branch=$(git -C "$clone" for-each-ref --format='%(refname:short)' --points-at "$sha" refs/heads | head -n 1); fi

# --features only when the codebase has any.
fargs=()
[ -z "$features" ] || fargs=(--features "$features")
# `toolchain` in codebases.json, when set, is exported as RUSTUP_TOOLCHAIN, which beats the
# checkout's own rust-toolchain.toml (arrow-rs pins 1.96.1 there; round 3 builds on 1.97.1, and
# rustup would otherwise download the file's toolchain). Unset: the checkout's file decides, as before.
toolchain=$(r3_cb "$cb" .toolchain)
[ -z "$toolchain" ] || export RUSTUP_TOOLCHAIN=$toolchain
# `build_env` in codebases.json: variables exported to the bench build only (D3-31: arrow-rs's
# bench profile has no debug info, which the detector's hot join needs; CQLite's has it already).
while IFS= read -r kv; do [ -z "$kv" ] || export "$kv"; done < <(jq -r --arg c "$cb" '.[$c].build_env // {} | to_entries[] | "\(.key)=\(.value)"' "$R3_CODEBASES")
rustc_v=$(cd "$wt" && rustc -V) || { echo "build.sh: rustc -V failed in $wt" >&2; exit 1; }
if [ "$bench" = ws0-scan-bench ]; then
    package=ws0-corpus-gen features=""
    json=$(cd "$wt" && nice -n 10 bash -c '. /home/dev/projects/machsmith/round4/env.sh
        tdir=$1; shift
        CARGO_TARGET_DIR=$tdir cargo build --release "$@" --locked --message-format=json-render-diagnostics' \
        _ "$tdir" -p ws0-corpus-gen --bin ws0-scan-bench) \
        || { echo "build.sh: cargo build --release --locked failed" >&2; exit 1; }
    exe=$(printf '%s\n' "$json" | jq -r \
        'select(.reason=="compiler-artifact" and .executable!=null and .target.name=="ws0-scan-bench") | .executable' | tail -n 1)
else
json=$(cd "$wt" && nice -n 10 bash -c '. /home/dev/projects/machsmith/round4/env.sh
    tdir=$1; shift
    CARGO_TARGET_DIR=$tdir cargo bench "$@" --locked --no-run --message-format=json-render-diagnostics' \
    _ "$tdir" -p "$package" ${fargs[@]+"${fargs[@]}"} --bench "$bench") \
    || { echo "build.sh: cargo bench --locked --no-run failed (--locked: the commit's own Cargo.lock, never a re-resolved one)" >&2; exit 1; }
exe=$(printf '%s\n' "$json" | jq -r --arg b "$bench" \
    'select(.reason=="compiler-artifact" and .executable!=null and .target.name==$b and (.target.kind|index("bench"))) | .executable' | tail -n 1)
fi
[ -n "$exe" ] && [ -x "$exe" ] || { echo "build.sh: cargo reported no executable for bench $bench" >&2; exit 1; }

# The build must have left the worktree as it found it (no rewritten Cargo.lock, no generated file).
require_clean "after the build"

out=$R4_BINS/$cb/$sha12
bin_sha=$(sha256sum "$exe" | cut -d' ' -f1)
if [ -e "$out/$bench" ]; then
    # A pinned binary is never replaced by a different one: nulls and verdicts name it by sha256.
    old_sha=$(sha256sum "$out/$bench" | cut -d' ' -f1)
    if [ "$old_sha" != "$bin_sha" ]; then
        echo "build.sh: $out/$bench is already pinned with another sha256; refusing to overwrite it" >&2
        echo "build.sh:   pinned: $old_sha" >&2
        echo "build.sh:   built:  $bin_sha ($exe)" >&2
        exit 1
    fi
else
    mkdir -p "$out"
    cp -f "$exe" "$out/$bench.tmp.$$"
    mv -f "$out/$bench.tmp.$$" "$out/$bench"
fi

jq -n --arg cb "$cb" --arg c "$sha" --arg br "$branch" --arg b "$bench" --arg p "$package" --arg f "$features" --arg s "$bin_sha" \
    --arg t "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --argjson st "$script_test" --arg rv "$rustc_v" \
    '{codebase:$cb, commit:$c, branch:(if $br=="" then null else $br end), bench:$b, package:$p, features:$f, sha256:$s, built_at:$t, rustc:$rv}
     + (if $st then {script_test:true} else {} end)' \
    > "$out/$bench.meta.json"

echo "$out/$bench $bin_sha"
