#!/usr/bin/env bash
# scan.sh <tree> <package[,package...]> <bench-binary> <profile-dir>... --out <dir> [--name NAME]
#         [--source-prefix DIR]...
#
# The detector, both halves, as one mechanical command:
#   1. static half:  machsmith-detector over <tree>, reporting <package> -> <dir>/static.json
#   2. hot join:     the sites of static.json joined with the flat profiles of <bench-binary>
#                    -> <dir>/hot-<NAME>.json   (NAME defaults to the binary's file name)
# <profile-dir> is one workload directory of profile.sh (<case>.script, <case>.mmap, cases.json);
# give every profile of the workload (A, B, C). Nothing is recorded or built here: it needs the
# release build of round3/detector (see README.md). Give relative paths: they are written to the
# output. Same inputs, byte-identical output.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/../env.sh"

usage() { sed -n '2,3p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2; exit 2; }

out="" name="" profiles=() prefixes=() pos=()
while [ $# -gt 0 ]; do
    case "$1" in
        --out) [ $# -ge 2 ] || usage; out=$2; shift 2 ;;
        --name) [ $# -ge 2 ] || usage; name=$2; shift 2 ;;
        --source-prefix) [ $# -ge 2 ] || usage; prefixes+=("$2"); shift 2 ;;
        -h|--help) usage ;;
        -*) echo "scan.sh: unknown option $1" >&2; usage ;;
        *) pos+=("$1"); shift ;;
    esac
done
[ "${#pos[@]}" -ge 4 ] && [ -n "$out" ] || usage
tree=${pos[0]} packages=${pos[1]} bin=${pos[2]}
profiles=("${pos[@]:3}")

rel=$MSX_WORK/target/r3-detector/release
for t in machsmith-detector machsmith-hotsym; do
    [ -x "$rel/$t" ] || { echo "scan.sh: $rel/$t is missing; build round3/detector first (README.md)" >&2; exit 1; }
done
[ -d "$tree" ] || { echo "scan.sh: $tree is not a directory" >&2; exit 1; }
[ -f "$bin" ] || { echo "scan.sh: $bin is not a file" >&2; exit 1; }
for p in "${profiles[@]}"; do
    [ -d "$p" ] || { echo "scan.sh: $p is not a directory" >&2; exit 1; }
done
[ -n "$name" ] || name=$(basename "$bin")

mkdir -p "$out"
pkgargs=()
IFS=',' read -r -a pkgs <<<"$packages"
for p in "${pkgs[@]}"; do pkgargs+=(--package "$p"); done

# The static half echoes its root argument, so it runs inside the tree with root `.`.
outabs=$(cd "$out" && pwd)
(cd "$tree" && "$rel/machsmith-detector" . "${pkgargs[@]}" --out "$outabs/static.json")

joinargs=(--static "$out/static.json" --binary "$bin" --tree "$tree" --hotsym "$rel/machsmith-hotsym"
          --name "$name" --out "$out/hot-$name.json")
for p in "${profiles[@]}"; do joinargs+=(--profile "$p"); done
for p in "${prefixes[@]}"; do joinargs+=(--source-prefix "$p"); done
python3 -B "$here/hotjoin/hotjoin.py" "${joinargs[@]}"
echo "$out/hot-$name.json"
