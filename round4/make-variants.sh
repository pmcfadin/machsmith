#!/usr/bin/env bash
# make-variants.sh: create round 4's allocator experiment branches in the CQLite clone, each one
# commit on r4/base. Never pushed, never upstream. Variants:
#   r4/alloc-mimalloc   #[global_allocator] mimalloc   in benches/read.rs and the ws0 scan bench
#   r4/alloc-jemalloc   #[global_allocator] jemalloc   (tikv-jemallocator)
#   r4/alloc-bump       round4/alloc/r4_bump.rs        (the bounded bump counterfactual)
#   r4/heapscope        round4/alloc/r4_heapscope.rs   (test 3A tracer; built with symbols)
#   r4/alloc-slab       round4/alloc/r4_slab.rs        (the near-free allocator counterfactual, D4-7)
# make-variants.sh <worktree on r4/base> [variant...]: only the named variants (default: the first
# four, as made on 2026-12-19). An existing branch is recreated, which changes its commit and so its
# pinned binaries' directory: name only variants that do not exist yet.
set -euo pipefail
WT=${1:?usage: make-variants.sh <worktree on r4/base> [variant...]}
shift
want=${*:-"mimalloc jemalloc bump heapscope"}
on() { case " $want " in *" $1 "*) return 0 ;; esac; return 1; }
A=/home/dev/projects/machsmith/round4/alloc
cd "$WT"
git diff --quiet && git diff --cached --quiet || { echo "worktree not clean" >&2; exit 1; }
base=$(git rev-parse r4/base)
gitc() { git -c user.name=Claude -c user.email=noreply@anthropic.com "$@"; }

add_dep() { # add_dep <Cargo.toml> <section> <line>
    python3 - "$1" "$2" "$3" <<'PY'
import sys
p, sec, line = sys.argv[1:]
s = open(p).read()
i = s.index(sec + "\n") + len(sec) + 1
open(p, "w").write(s[:i] + line + "\n" + s[i:])
PY
}

variant() { # variant <branch> <static item, or "file:<path in round4/alloc>:<mod>:<type>"> <dep line or "">
    local br=$1 item=$2 dep=$3
    git checkout -q -B "$br" "$base"
    if [ -n "$dep" ]; then
        add_dep cqlite-core/Cargo.toml "[dev-dependencies]" "$dep"
        add_dep tools/ws0-corpus-gen/Cargo.toml "[dependencies]" "$dep"
    fi
    case $item in
    file:*)
        IFS=: read -r _ src mod ty <<<"$item"
        mkdir -p cqlite-core/benches/r4 tools/ws0-corpus-gen/r4
        cp "$A/$src" cqlite-core/benches/r4/ && cp "$A/$src" tools/ws0-corpus-gen/r4/
        printf '\n// round 4 experiment (machsmith): allocator under test\n#[path = "r4/%s"]\nmod %s;\n#[global_allocator]\nstatic R4_GLOBAL: %s::%s = %s::%s;\n' "$src" "$mod" "$mod" "$ty" "$mod" "$ty" >> cqlite-core/benches/read.rs
        printf '\n// round 4 experiment (machsmith): allocator under test\n#[path = "../../r4/%s"]\nmod %s;\n#[global_allocator]\nstatic R4_GLOBAL: %s::%s = %s::%s;\n' "$src" "$mod" "$mod" "$ty" "$mod" "$ty" >> tools/ws0-corpus-gen/src/bin/scan_bench.rs
        ;;
    *)
        printf '\n// round 4 experiment (machsmith): allocator under test\n#[global_allocator]\n%s\n' "$item" | tee -a cqlite-core/benches/read.rs >> tools/ws0-corpus-gen/src/bin/scan_bench.rs
        ;;
    esac
    cargo metadata --format-version 1 >/dev/null  # adds new crates to Cargo.lock, upgrades nothing
    git add -A cqlite-core tools/ws0-corpus-gen Cargo.lock
    gitc commit -q -m "r4 experiment: $br (never upstream)"
    echo "$br $(git rev-parse HEAD)"
}

on mimalloc && variant r4/alloc-mimalloc 'static R4_GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;' 'mimalloc = { version = "0.1", default-features = false }'
on jemalloc && variant r4/alloc-jemalloc 'static R4_GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;' 'tikv-jemallocator = "0.6"'
on bump && variant r4/alloc-bump "file:r4_bump.rs:r4_bump:Bump" ""
on heapscope && variant r4/heapscope "file:r4_heapscope.rs:r4_heapscope:HeapScope" ""
on slab && variant r4/alloc-slab "file:r4_slab.rs:r4_slab:Slab" ""
git checkout -q r4/base
