#!/usr/bin/env python3
"""heapscope report: allocation sites and lifetime LCA frames from an r4_heapscope dump.

    heapscope.py --bin <traced binary> --dump heapscope.bin [--top 25] [--focus cqlite] [--json out.json]

Each sampled allocation carries its alloc stack and (unless still live at exit) its free stack.
Both are symbolized with inline frames (addr2line -i), turned root-first, and compared:

- **site**: the innermost frame of the alloc stack whose function matches --focus (default
  `cqlite`), i.e. the project code that asked for the memory;
- **LCA**: the deepest frame both stacks share, comparing (function, call-site line) from the root
  down. Both the allocation and the free happen below it, so it is the narrowest frame that owns
  the allocation's whole lifetime: where a reused buffer, a hoisted allocation or an arena would go.

Counts are scaled by the sampling interval. Nothing here is a timing.
"""
import argparse
import collections
import json
import struct
import subprocess
import sys

NOISE = ("alloc::", "core::", "std::", "hashbrown::", "__rust", "r4_heapscope", "<alloc::", "<core::",
         "<std::", "<hashbrown::", "_Unwind", "__libc", "malloc", "free", "realloc")


def read_dump(path):
    data = open(path, "rb").read()
    magic, every, total_allocs, total_bytes, n_rec, overflow, anchor, reallocs = struct.unpack_from("<8Q", data, 0)
    if magic != int.from_bytes(b"R4HS0002", "little"):
        sys.exit("not a heapscope dump (R4HS0002)")
    off = 64
    recs = []
    words = memoryview(data)[off:].cast("Q")
    i = 0
    for _ in range(n_rec):
        size, na, nf = words[i], words[i + 1], words[i + 2]
        a = tuple(words[i + 3:i + 3 + na])
        f = tuple(words[i + 3 + na:i + 3 + na + nf])
        recs.append((size, a, f))
        i += 3 + na + nf
    return dict(every=every, total_allocs=total_allocs, total_bytes=total_bytes, overflow=overflow,
                anchor=anchor, reallocs=reallocs, recs=recs)


def static_anchor(binpath):
    out = subprocess.run(["nm", "-C", binpath], capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        if line.rstrip().endswith("r4_hs_anchor"):
            return int(line.split()[0], 16)
    sys.exit("r4_hs_anchor not found in the binary's symbols (is it stripped?)")


def symbolize(binpath, addrs):
    """addr -> list of (function, file:line), innermost first (inline frames expanded)."""
    addrs = sorted(addrs)
    out = {}
    chunk = 4000
    for k in range(0, len(addrs), chunk):
        part = addrs[k:k + chunk]
        p = subprocess.run(["addr2line", "-i", "-f", "-C", "-a", "-e", binpath] + [hex(a) for a in part],
                           capture_output=True, text=True, check=True)
        cur = None
        lines = p.stdout.splitlines()
        j = 0
        while j < len(lines):
            ln = lines[j]
            if ln.startswith("0x") and j + 1 < len(lines):
                cur = int(ln, 16)
                out[cur] = []
                j += 1
                continue
            fn = ln
            loc = lines[j + 1] if j + 1 < len(lines) else "??:0"
            loc = loc.split(" (discriminator")[0]
            loc = "/".join(loc.split("/")[-2:])
            out[cur].append((fn, loc))
            j += 2
    return out


def expand(stack, sym, slide, lo, hi):
    """Raw IPs (leaf first) -> frames root first. IPs outside the binary become ('[ext]', '')."""
    frames = []
    for ip in stack:
        a = ip - slide
        if lo <= a < hi:
            fs = sym.get(a - 1) or [("??", "")]
        else:
            fs = [("[ext]", "")]
        frames.extend(fs)  # innermost first within one physical frame
    frames.reverse()
    return frames


def short(fn):
    # drop generic arguments and hashes so one function reads as one line
    out, depth = [], 0
    for ch in fn:
        if ch == "<":
            depth += 1
            if depth == 1 and out and out[-1] not in (":", " ", "("):
                out.append("<…>")
            continue
        if ch == ">":
            depth -= 1
            continue
        if depth == 0:
            out.append(ch)
    s = "".join(out)
    return s.replace("::{{closure}}", "::{closure}")


def is_noise(fn):
    return fn.startswith(NOISE) or fn in ("??", "[ext]")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--dump", required=True)
    ap.add_argument("--top", type=int, default=25)
    ap.add_argument("--focus", default="cqlite")
    ap.add_argument("--json")
    a = ap.parse_args()

    d = read_dump(a.dump)
    slide = d["anchor"] - static_anchor(a.bin)
    # text range of the binary, from its section headers
    out = subprocess.run(["readelf", "-SW", a.bin], capture_output=True, text=True, check=True).stdout
    lo, hi = None, None
    for line in out.splitlines():
        if " .text " in line:
            parts = line.split("]")[1].split()
            addr, size = int(parts[2], 16), int(parts[4], 16)
            lo, hi = addr, addr + size
    ips = set()
    for _, al, fr in d["recs"]:
        ips.update(ip - slide - 1 for ip in al + fr if lo <= ip - slide < hi)
    sym = symbolize(a.bin, ips)

    every = d["every"]
    site_n = collections.Counter()
    site_b = collections.Counter()
    site_lca = collections.defaultdict(collections.Counter)
    site_live = collections.Counter()
    lca_n = collections.Counter()
    for size, al, fr in d["recs"]:
        A = expand(al, sym, slide, lo, hi)
        site = next((f"{short(fn)} ({loc})" for fn, loc in reversed(A) if a.focus in fn and not is_noise(fn)), None)
        if site is None:
            site = next((f"{short(fn)} ({loc})" for fn, loc in reversed(A) if not is_noise(fn)), "(unattributed)")
        site_n[site] += 1
        site_b[site] += size
        if not fr:
            site_live[site] += 1
            continue
        F = expand(fr, sym, slide, lo, hi)
        k = 0
        while k < len(A) and k < len(F) and A[k] == F[k]:
            k += 1
        # A[k-1] is the deepest shared (function, call site). If the next frames are the same
        # function at different lines, that function is the owner.
        if k < len(A) and k < len(F) and A[k][0] == F[k][0]:
            lca = f"{short(A[k][0])}"
        elif k > 0:
            lca = f"{short(A[k - 1][0])} (calls at {A[k - 1][1]})"
        else:
            lca = "(none)"
        site_lca[site][lca] += 1
        lca_n[lca] += 1

    n = sum(site_n.values())
    print(f"# heapscope: {a.dump}\n")
    print(f"- binary: `{a.bin}`")
    print(f"- allocations: {d['total_allocs']:,} ({d['total_bytes'] / 2**30:.2f} GiB requested), reallocs {d['reallocs']:,}, exact")
    print(f"- sampled: 1 in {every}: {n:,} records ({sum(site_live.values()):,} still live at exit); "
          f"buffer overflow drops: {d['overflow']}")
    print(f"\n## Top {a.top} allocation sites (by count; counts and bytes scaled by {every})\n")
    print("| # | site | allocs | % | bytes | live at exit | top lifetime LCA frames (share of freed) |")
    print("|---|---|---|---|---|---|---|")
    rows = []
    for i, (s, c) in enumerate(site_n.most_common(a.top), 1):
        freed = sum(site_lca[s].values()) or 1
        lcas = "; ".join(f"`{l}` {100 * v / freed:.0f}%" for l, v in site_lca[s].most_common(3))
        print(f"| {i} | `{s}` | {c * every:,} | {100 * c / n:.1f} | {site_b[s] * every / 2**20:,.0f} MiB "
              f"| {site_live[s] * every:,} | {lcas} |")
        rows.append(dict(site=s, allocs=c * every, share=c / n, bytes=site_b[s] * every,
                         live=site_live[s] * every, lca=site_lca[s].most_common(5)))
    print(f"\n## Top {a.top} lifetime LCA frames over all sites (share of freed sampled allocations)\n")
    freed_all = sum(lca_n.values()) or 1
    for l, v in lca_n.most_common(a.top):
        print(f"- `{l}`: {100 * v / freed_all:.1f}%")
    if a.json:
        json.dump(dict(every=every, total_allocs=d["total_allocs"], total_bytes=d["total_bytes"], sites=rows,
                       lca=lca_n.most_common(50)), open(a.json, "w"), indent=1)


if __name__ == "__main__":
    main()
