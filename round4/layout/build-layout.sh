#!/usr/bin/env bash
# build-layout.sh <bench> <seed>...: the same CQLite source (r4/base) linked with shuffled section
# order, one pinned binary per seed: work/r4-bins/cqlite/layout-<seed>/<bench> plus .meta.json
# (the manifest round4/build.sh writes, with "layout_seed" added). Seed "none" links unshuffled.
# Test 2B measures these against each other: same code, different layout.
set -euo pipefail
. /home/dev/projects/machsmith/round4/env.sh
bench=${1:?usage: build-layout.sh <bench> <seed>...}; shift
r3_require_unlocked || exit 1
clone=$MSX_WORK/cqlite-r3
sha=$(git -C "$clone" rev-parse r4/base); sha12=${sha:0:12}
wt=$MSX_WORK/cqlite-r3-wt/$sha12
[ -e "$wt" ] || git -C "$clone" worktree add --detach "$wt" "$sha" >&2
[ -z "$(git -C "$wt" status --porcelain --ignored)" ] || { echo "build-layout.sh: $wt is not clean" >&2; exit 1; }
tdir=$MSX_WORK/target/r4-layout-cqlite/$sha12
features=$(r3_cb cqlite .features)
rustc_v=$(cd "$wt" && rustc -V)
export RUSTFLAGS="-C linker=$R4_ROOT/layout/link.sh -C linker-flavor=gcc"
for seed in "$@"; do
    if [ "$seed" = none ]; then unset R4_SHUFFLE_SEED; else export R4_SHUFFLE_SEED=$seed; fi
    # force the relink: remove the bench executable(s) cargo would otherwise reuse
    rm -f "$tdir"/release/deps/"$bench"-* 2>/dev/null || true
    json=$(cd "$wt" && CARGO_TARGET_DIR=$tdir nice -n 10 cargo bench --locked --no-run --message-format=json-render-diagnostics \
        -p cqlite-core --features "$features" --bench "$bench")
    exe=$(printf '%s\n' "$json" | jq -r --arg b "$bench" 'select(.reason=="compiler-artifact" and .executable!=null and .target.name==$b) | .executable' | tail -n 1)
    [ -x "$exe" ] || { echo "build-layout.sh: no executable for $bench" >&2; exit 1; }
    out=$R4_BINS/cqlite/layout-$seed; mkdir -p "$out"
    cp -f "$exe" "$out/$bench"
    s=$(sha256sum "$out/$bench" | cut -d' ' -f1)
    jq -n --arg c "$sha" --arg b "$bench" --arg f "$features" --arg s "$s" --arg rv "$rustc_v" --arg seed "$seed" \
        --arg t "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
        '{codebase:"cqlite", commit:$c, branch:"r4/base", bench:$b, package:"cqlite-core", features:$f, sha256:$s,
          built_at:$t, rustc:$rv, linker:"rust-lld via round4/layout/link.sh", layout_seed:$seed}' > "$out/$bench.meta.json"
    echo "$out/$bench $s"
done
[ -z "$(git -C "$wt" status --porcelain --ignored)" ] || { echo "build-layout.sh: the build changed $wt" >&2; exit 1; }
