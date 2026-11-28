#!/usr/bin/env python3
"""Hot half of the default-siphash-on-hot-map detector: joins the static half's sites with flat
perf profiles of one bench binary.

Usage:
  hotjoin.py --static static.json --binary BENCH --tree TREE --profile DIR [--profile DIR]... --out hot.json

A profile DIR is one workload directory as profile.sh writes it: `<case-slug>.script`
(`perf script --no-demangle -F ip,sym,symoff,dso`), `<case-slug>.mmap`, `cases.json`.
The rules (which frames are the group, how a sample reaches a site, what is hot, the ranking) are
stated in ../README.md; this file implements them and nothing else. Python standard library only.
"""
import argparse
import bisect
import collections
import ctypes
import fractions
import hashlib
import json
import os
import re
import subprocess
import sys

VERSION = "machsmith-hotjoin 3"
THRESHOLD = 3.0

# A frame is a group frame ("anchor") when the path of the function it belongs to, or of the type
# or trait it is a method of, starts with one of these. Generic arguments are not looked at.
ANCHOR_PREFIXES = ("core::hash::", "std::hash::", "hashbrown::", "std::collections::hash::")

BUCKETS = ("attributed_to_sites", "hash_samples_unattributed", "hash_samples_unresolved", "hash_samples_no_site",
           "hash_samples_outside_tree", "hash_samples_no_line", "hash_samples_shared_callee",
           "hash_samples_no_caller")
KERNEL = 0xFFFF800000000000
TOP = 20
COUNTERS = ("samples_line_exact", "samples_line_range", "samples_function", "samples_out_of_line",
            "samples_shared_candidate", "samples_std_leaf")
ATTRIBUTED = ("samples_line_exact", "samples_line_range", "samples_function", "samples_out_of_line")
# Share of a profile's non-blank script lines that may fail to parse before the run is refused.
MAX_UNPARSED = fractions.Fraction(1, 100)
STD_FILE = re.compile(r"^/rustc/[0-9a-f]+/library/(core|alloc|std)/")


class JoinError(Exception):
    """An input the join refuses: reported on stderr, exit status 1."""


def new_counters():
    return dict.fromkeys(COUNTERS, 0)


# ---- function names ------------------------------------------------------------------------------

def _close(s, i):
    """Index of the `>` matching the `<` at s[i]; `->` is not a bracket. -1 if unbalanced."""
    depth = 0
    for j in range(i, len(s)):
        c = s[j]
        if c == "<":
            depth += 1
        elif c == ">" and not (j > 0 and s[j - 1] == "-"):
            depth -= 1
            if depth == 0:
                return j
    return -1


def strip_generics(s):
    """`a::B<C, D>::e::<F>` -> `a::B::e` (a `::` left dangling by a turbofish is removed)."""
    out, i = [], 0
    while i < len(s):
        if s[i] == "<":
            j = _close(s, i)
            if j < 0:
                break
            if out and "".join(out).endswith("::"):
                del out[-2:]
            i = j + 1
        else:
            out.append(s[i])
            i += 1
    return "".join(out)


def _split_as(inner):
    """`Type as Trait` at bracket depth 0 -> (Type, Trait); no trait -> (inner, None)."""
    depth = 0
    for j, c in enumerate(inner):
        if c == "<":
            depth += 1
        elif c == ">" and not (j > 0 and inner[j - 1] == "-"):
            depth -= 1
        elif depth == 0 and inner.startswith(" as ", j):
            return inner[:j], inner[j + 4:]
    return inner, None


def _clean_type(t):
    t = t.strip()
    while True:
        for p in ("&", "mut ", "*const ", "*mut ", "dyn ", "'static "):
            if t.startswith(p):
                t = t[len(p):].lstrip()
                break
        else:
            break
    return strip_generics(t)


def owner_paths(name):
    """The paths that decide whether a frame is a group frame: for `<Type as Trait>::m` the type
    and the trait, for `<Type>::m` the type, otherwise the function's own path. No generics."""
    name = name.strip()
    if name.startswith("<"):
        j = _close(name, 0)
        if j < 0:
            return []
        ty, trait = _split_as(name[1:j])
        paths = [_clean_type(ty)]
        if trait is not None:
            paths.append(strip_generics(trait.strip()))
        return paths
    return [strip_generics(name)]


def is_anchor(name):
    return any(p.startswith(ANCHOR_PREFIXES) for p in owner_paths(name))


_NOISE_SEGMENT = re.compile(r"^\{\{?(closure|impl|constant|shim)[^}]*\}\}?$")


def function_id(name):
    """A function name reduced to `path::Type::method` for the function-level match: no generics,
    no trait, no closure segments."""
    name = name.strip()
    if name.startswith("<"):
        j = _close(name, 0)
        if j < 0:
            return name
        ty, _ = _split_as(name[1:j])
        base = _clean_type(ty) + strip_generics(name[j + 1:])
    else:
        base = strip_generics(name)
    return "::".join(s for s in base.split("::") if s and not _NOISE_SEGMENT.match(s))


# ---- inline chains -------------------------------------------------------------------------------

def std_leaf_skip(chain):
    """Number of frames, from the innermost outward, that are Rust standard-library code (source
    under `/rustc/<hash>/library/{core,alloc,std}/`) and not group frames, when the frame right
    after that unbroken run is a group frame: `rotate_left` inside a SipHash round, a slice
    comparison inside the probe. 0 when the run is empty, when it reaches the physical function,
    or when anything else (tree code, a dependency, library code that is not followed by a group
    frame) comes before a group frame."""
    n = 0
    while n < len(chain) and not is_anchor(chain[n][0]) and STD_FILE.match(chain[n][1] or ""):
        n += 1
    if n == 0 or n == len(chain) or not is_anchor(chain[n][0]):
        return 0
    return n


def classify_chain(chain):
    """chain: frames (function, file, line), innermost first, the last being the physical function.
    A sample is a group sample when its innermost frame is a group frame, or when its innermost
    frames are standard-library leaf code directly inside a group frame (`std_leaf_skip`).
    Walking outward from that first group frame over the unbroken run of group frames:
    -> ("loc", frame): the first frame that is not a group frame, the caller of the map operation,
       with the line it was called from;
       ("callee", None): every frame up to the physical function is a group frame, so the caller
       is not in the chain;
       ("none", None): not a group sample."""
    start = std_leaf_skip(chain)
    if start == len(chain) or not is_anchor(chain[start][0]):
        return ("none", None)
    for f in chain[start + 1:]:
        if not is_anchor(f[0]):
            return ("loc", f)
    return ("callee", None)


# ---- matching a caller location to the static half ----------------------------------------------

class Matcher:
    """Index of the static half's access calls by file and line, and by enclosing function."""

    def __init__(self, static, source_prefixes):
        if "functions" not in static:
            raise JoinError("the static JSON has no `functions` list: rerun the static half (it is too old)")
        self.prefixes = [os.path.normpath(p).rstrip("/") + "/" for p in source_prefixes]
        self.findings = {}           # id -> {file, line, expr_line, sites: [...]}
        self.by_file = collections.defaultdict(lambda: {"finding": [], "unattributed": [], "unresolved": []})
        by_function = collections.defaultdict(lambda: {"findings": set(), "sites": 0, "calls": 0})
        for s in static["sites"]:
            fid = "%s:%d" % (s["file"], s["line"])
            f = self.findings.setdefault(fid, {"id": fid, "file": s["file"], "line": s["line"],
                                               "expr_line": s["expr_line"], "sites": []})
            f["expr_line"] = min(f["expr_line"], s["expr_line"])
            f["sites"].append(s)
            for ident in self._function_ids(s):
                by_function[ident]["findings"].add(fid)
                by_function[ident]["sites"] += 1
        for f in self.findings.values():
            f["sites"].sort(key=lambda s: (s["column"], s["method"]))
            self.by_file[f["file"]]["finding"].append((f["expr_line"], f["line"], f["id"]))
        for kind in ("unattributed", "unresolved"):
            seen = set()
            for c in static[kind]:
                key = (c["file"], c["expr_line"], c["line"])
                if key not in seen:
                    seen.add(key)
                    self.by_file[c["file"]][kind].append((c["expr_line"], c["line"], None))
        # Every access call the static half saw, of any kind, by function.
        for fn in static["functions"]:
            for ident in self._function_ids(fn):
                by_function[ident]["calls"] += fn["access_calls"]
        self.by_function = dict(by_function)

    @staticmethod
    def _function_ids(call):
        ids = {function_id(call["function"])}
        if call.get("self_type") and call.get("function_name"):
            ids.add(function_id(call["self_type"]) + "::" + call["function_name"])
        return ids

    def relative(self, path):
        if not path:
            return None
        path = os.path.normpath(path)
        for p in self.prefixes:
            if path.startswith(p):
                return path[len(p):]
        return None

    @staticmethod
    def _exact(entries, line):
        for first, last, ident in entries:
            if last == line:
                return (first, last, ident)
        return None

    @staticmethod
    def _range(entries, line):
        """The innermost entry whose expression lines contain `line`: greatest first line, then
        smallest last line."""
        best = None
        for first, last, ident in entries:
            if first <= line <= last and (best is None or (first, -last) > (best[0], -best[1])):
                best = (first, last, ident)
        return best

    def match(self, frame, by_function=True):
        """-> (label, finding id or None, "line_exact" | "line_range" | "function" | None)."""
        function, path, line = frame
        if not path or not line:
            if by_function:
                # Only when the function holds one finding and no other access call of any kind.
                entry = self.by_function.get(function_id(function))
                if entry and len(entry["findings"]) == 1 and entry["calls"] == entry["sites"]:
                    return ("finding", next(iter(entry["findings"])), "function")
            return ("no_line", None, None)
        rel = self.relative(path)
        if rel is None:
            return ("outside_tree", None, None)
        lists = self.by_file.get(rel)
        if lists:
            # The line of the method name of any detector call beats an expression range.
            hit = self._exact(lists["finding"], line)
            if hit:
                return ("finding", hit[2], "line_exact")
            for kind in ("unattributed", "unresolved"):
                if self._exact(lists[kind], line):
                    return (kind, None, None)
            hit = self._range(lists["finding"], line)
            if hit:
                return ("finding", hit[2], "line_range")
            for kind in ("unattributed", "unresolved"):
                if self._range(lists[kind], line):
                    return (kind, None, None)
        return ("no_site", None, None)


# ---- one case ------------------------------------------------------------------------------------

def _label_key(label):
    return "finding:" + label[1] if label[0] == "finding" else label[0]


def join_case(binary, samples, matcher, bench_dso, libc):
    """samples: Counter keyed (sym, symoff, dso[, ip]). -> the case's counts (see README)."""
    total = sum(samples.values())
    bench = os.path.realpath(bench_dso)
    by_addr = collections.Counter()
    live = set()
    unsymbolised = 0
    other_dso = 0
    libc_compare = 0 if libc is not None else None
    for key, n in samples.items():
        sym, off, dso = key[0], key[1], key[2]
        same = dso == bench_dso or os.path.realpath(dso) == bench or os.path.basename(dso) == os.path.basename(bench)
        if not same:
            other_dso += n
            if libc is not None and len(key) > 3 and libc.is_compare(dso, key[3]):
                libc_compare += n
            continue
        start = binary.symbol_addr(sym)
        if start is None:
            unsymbolised += n
            continue
        by_addr[start + off] += n
        live.add(start)

    chains = binary.frames(sorted(by_addr))
    findings = {}
    buckets = dict.fromkeys(BUCKETS, 0)
    buckets["group_samples"] = 0
    no_site = collections.Counter()
    outside = collections.Counter()
    callee_samples = collections.Counter()   # physical start -> samples in an out-of-line group function
    callee_name = {}
    no_debug = with_frames = tree_samples = std_leaf = 0

    def counters(fid):
        return findings.setdefault(fid, new_counters())

    def bucket(label, frame, n, out_of_line):
        if label[0] == "finding":
            counters(label[1])["samples_out_of_line" if out_of_line else "samples_" + label[2]] += n
            buckets["attributed_to_sites"] += n
        else:
            buckets["hash_samples_" + label[0]] += n
            if label[0] == "no_site" and frame is not None:
                no_site[(matcher.relative(frame[1]), frame[2])] += n
            elif label[0] == "outside_tree" and frame is not None:
                outside[function_id(frame[0])] += n

    for addr in sorted(by_addr):
        n = by_addr[addr]
        chain = chains.get(addr) or []
        if not chain:
            no_debug += n
            continue
        with_frames += n
        if any(matcher.relative(f[1]) is not None for f in chain):
            tree_samples += n
        kind, frame = classify_chain(chain)
        if kind == "none":
            continue
        buckets["group_samples"] += n
        leaf = std_leaf_skip(chain) > 0
        if leaf:
            std_leaf += n          # a breakdown of the group, not a separate count
        if kind == "loc":
            label = matcher.match(frame)
            bucket(label, frame, n, False)
            if leaf and label[0] == "finding":
                counters(label[1])["samples_std_leaf"] += n
        else:
            start = binary.function_start(addr)
            callee_samples[start] += n
            callee_name.setdefault(start, chain[-1][0])

    # Out-of-line group functions: who calls them, among the functions that have samples here.
    cache = {}

    def targets(start, seen):
        """-> {label key: (label, frame)} over the live direct call sites of the function."""
        if start in cache:
            return cache[start]
        if start in seen:
            return {}
        seen = seen | {start}
        out = {}
        sites = [a for a in binary.call_sites(start) if binary.function_start(a) in live]
        site_chains = binary.frames(sorted(sites))
        for a in sorted(sites):
            chain = site_chains.get(a) or []
            kind, frame = classify_chain(chain)
            if kind == "callee":
                out.update(targets(binary.function_start(a), seen))
                continue
            if kind == "none" and chain:
                # Called straight from code outside the group: that code's own line is the caller.
                frame = chain[0]
            if frame is None or not frame[1] or not frame[2]:
                # A caller the debug info does not place is still a caller: it is a candidate,
                # and never resolved by the function-level match.
                label = ("no_line", None, None)
            else:
                label = matcher.match(frame, by_function=False)
            out.setdefault(_label_key(label), (label, frame))
        if len(seen) == 1:
            cache[start] = out
        return out

    shared = []
    for start in sorted(callee_samples):
        n = callee_samples[start]
        found = targets(start, frozenset())
        if not found:
            buckets["hash_samples_no_caller"] += n
        elif len(found) == 1:
            label, frame = next(iter(found.values()))
            bucket(label, frame, n, True)
        else:
            buckets["hash_samples_shared_callee"] += n
            for label, _ in found.values():
                if label[0] == "finding":
                    counters(label[1])["samples_shared_candidate"] += n
            shared.append({"function": callee_name[start], "samples": n, "candidates": sorted(found)})
    shared.sort(key=lambda r: (-r["samples"], r["function"]))

    def top(counter, make):
        return [make(k, v) for k, v in sorted(counter.items(), key=lambda kv: (-kv[1], str(kv[0])))[:TOP]]

    return {
        "samples": total,
        "samples_other_dso": other_dso,
        "unsymbolised_bench_samples": unsymbolised,
        "samples_no_debug": no_debug,
        "bench_samples_with_frames": with_frames,
        "bench_samples_with_tree_frames": tree_samples,
        "std_leaf_samples": std_leaf,
        "findings": findings,
        "buckets": buckets,
        "libc_compare_samples": libc_compare,
        "no_site_locations": top(no_site, lambda k, v: {"file": k[0], "line": k[1], "samples": v}),
        "outside_tree_callers": top(outside, lambda k, v: {"function": k, "samples": v}),
        "shared_callees": shared[:TOP],
    }


# ---- hot and ranking ------------------------------------------------------------------------------

def _share(n, total):
    return round(100.0 * n / total, 4) if total else 0.0


def _fraction(n, total):
    return fractions.Fraction(n, total) if total else fractions.Fraction(0)


def rank(profiles, threshold):
    """profiles: one {case: join_case result} per profile. -> ranked rows (see README).
    Hot and the order are decided on exact fractions; the shares printed are rounded."""
    limit = fractions.Fraction(str(threshold)) / 100
    cases = sorted({c for p in profiles for c in p})
    ids = sorted({f for p in profiles for c in p.values() for f in c["findings"]})
    rows = []
    for fid in ids:
        per_case, hot_cases, line_hot = {}, [], False
        best = fractions.Fraction(0)
        for case in cases:
            entries, exact, line_only = [], [], []
            for p in profiles:
                res = p.get(case)
                c = dict((res["findings"].get(fid) if res else None) or new_counters())
                total = res["samples"] if res else 0
                attributed = sum(c[k] for k in ATTRIBUTED)
                by_line = c["samples_line_exact"] + c["samples_line_range"]
                exact.append(_fraction(attributed, total))
                line_only.append(_fraction(by_line, total))
                c["samples_line"] = by_line
                c["share"] = _share(attributed, total)
                c["share_with_shared_callee"] = _share(attributed + c["samples_shared_candidate"], total)
                c["in_profile"] = res is not None
                entries.append(c)
            low = min(exact)
            hot = low >= limit
            if hot:
                hot_cases.append(case)
            line_hot = line_hot or min(line_only) >= limit
            best = max(best, low)
            per_case[case] = {"min_share": min(e["share"] for e in entries), "hot": hot, "profiles": entries}
        rows.append({"id": fid, "score": round(float(best * 100), 4), "_exact": best, "hot": bool(hot_cases),
                     "hot_cases": hot_cases, "hot_depends_on_inference": bool(hot_cases) and not line_hot,
                     "per_case": per_case})
    rows.sort(key=lambda r: (-r["_exact"], r["id"]))
    for i, r in enumerate(rows):
        r["rank"] = i + 1
        del r["_exact"]
    return rows


# ---- reading profiles and binaries ----------------------------------------------------------------

LINE_RE = re.compile(r"^\s*([0-9a-fA-F]+)\s+(.*?)\s+\(([^)]*)\)\s*$")
SYM_RE = re.compile(r"^(.*)\+0x([0-9a-fA-F]+)$")


def parse_script(path):
    """-> (Counter keyed (sym, symoff, dso, ip), kernel-address samples dropped, lines not parsed).
    One sample per line. Blank lines are skipped; any other line that is not a sample is counted."""
    lines = collections.Counter()
    with open(path, errors="replace") as fh:
        for line in fh:
            lines[line] += 1
    counts = collections.Counter()
    kernel = unparsed = 0
    for line, n in lines.items():
        if not line.strip():
            continue
        m = LINE_RE.match(line)
        if not m:
            unparsed += n
            continue
        ip, symoff, dso = int(m.group(1), 16), m.group(2), m.group(3)
        if ip >= KERNEL:
            kernel += n
            continue
        sym, off = symoff, 0
        sm = SYM_RE.match(symoff)
        if sm:
            sym, off = sm.group(1), int(sm.group(2), 16)
        counts[(sym, off, dso, ip)] += n
    return counts, kernel, unparsed


def read_build_id(path):
    """The GNU build id of an ELF file (hex), or None."""
    out = subprocess.run(["readelf", "-n", path], capture_output=True, text=True).stdout
    m = re.search(r"Build ID:\s*([0-9a-f]+)", out)
    return m.group(1) if m else None


MMAP_RE = re.compile(r"\[0x([0-9a-f]+)\(0x[0-9a-f]+\) @ (?:0x)?([0-9a-f]+) (?:<([0-9a-f]*)>|[^\]]*)\]: r-xp (\S+)$")


def profile_build_ids(mmap_file, bench_path):
    """Build ids the profile recorded for mappings of the bench binary (by path or file name)."""
    ids = set()
    bench = os.path.realpath(bench_path)
    with open(mmap_file) as fh:
        for line in fh:
            m = MMAP_RE.search(line.rstrip("\n"))
            if not m:
                continue
            dso = m.group(4)
            if os.path.realpath(dso) == bench or os.path.basename(dso) == os.path.basename(bench):
                ids.add(m.group(3) or "")
    return ids


def _tool(name):
    d = os.environ.get("MSX_LLVM_BIN", "")
    if not d:
        sysroot = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True, check=True).stdout.strip()
        d = os.path.join(sysroot, "lib", "rustlib", "x86_64-unknown-linux-gnu", "bin")
    return os.path.join(d, name)


class ElfBinary:
    """Symbols (llvm-nm), direct call sites (llvm-objdump) and inline chains (machsmith-hotsym)."""

    def __init__(self, path, hotsym):
        self.path = path
        self.hotsym = hotsym
        out = subprocess.run([_tool("llvm-nm"), "--no-demangle", "--defined-only", path],
                             capture_output=True, text=True, check=True).stdout
        table = collections.defaultdict(set)
        starts = set()
        for line in out.splitlines():
            parts = line.split(None, 2)
            if len(parts) == 3 and parts[1] in "tTwWiI":
                table[parts[2]].add(int(parts[0], 16))
                starts.add(int(parts[0], 16))
        self.table = {k: next(iter(v)) for k, v in table.items() if len(v) == 1}
        self.starts = sorted(starts)
        self.cache = {}
        self.calls = None

    def build_id(self):
        return read_build_id(self.path)

    def symbol_addr(self, name):
        return self.table.get(name)

    def function_start(self, addr):
        i = bisect.bisect_right(self.starts, addr) - 1
        return self.starts[i] if i >= 0 else None

    def frames(self, addrs):
        need = [a for a in addrs if a not in self.cache]
        if need:
            proc = subprocess.run([self.hotsym, "frames", self.path], input="".join("%x\n" % a for a in need),
                                  capture_output=True, text=True)
            if proc.returncode != 0:
                raise JoinError(proc.stderr.strip() or "machsmith-hotsym failed on " + self.path)
            out = proc.stdout
            cur = None
            for line in out.splitlines():
                if line.startswith("A "):
                    cur = self.cache.setdefault(int(line[2:], 16), [])
                elif line.startswith("F ") and cur is not None:
                    fn, path, ln = (line[2:].split("\t") + ["", ""])[:3]
                    cur.append((fn, path, int(ln) if ln.isdigit() and int(ln) > 0 else None))
            for a in need:
                self.cache.setdefault(a, [])
        return {a: self.cache[a] for a in addrs}

    # A direct call, or a direct jump (a tail call), to the first address of a symbol. A jump
    # into the middle of a function (`<sym+0x1c1>`) and an indirect call are not matched.
    CALL_RE = re.compile(r"^\s*([0-9a-f]+):\s+(?:callq?|jmpq?)\s+0x([0-9a-f]+)\s+<[^+>]*>\s*$")

    def call_sites(self, target):
        """Addresses of the direct `call` / `jmp` instructions whose target is the function start."""
        if self.calls is None:
            self.calls = collections.defaultdict(list)
            proc = subprocess.Popen([_tool("llvm-objdump"), "-d", "--no-show-raw-insn", self.path],
                                    stdout=subprocess.PIPE, text=True)
            starts = set(self.starts)
            with proc.stdout:
                for line in proc.stdout:
                    if "call" not in line and "jmp" not in line:
                        continue
                    m = self.CALL_RE.match(line)
                    if m and int(m.group(2), 16) in starts:
                        self.calls[int(m.group(2), 16)].append(int(m.group(1), 16))
            if proc.wait() != 0:
                raise RuntimeError("llvm-objdump failed on " + self.path)
        return self.calls.get(target, [])


class LibcCompare:
    """Recognises samples inside libc's `memcmp` / `bcmp` (the implementation the dynamic linker
    selects on this CPU). They are counted, never attributed: a flat profile has no caller."""

    def __init__(self, mmap_file):
        self.ranges = {}      # dso -> (bias, [(start, end)])
        try:
            with open(mmap_file) as fh:
                maps = fh.read().splitlines()
        except OSError:
            maps = []
        for line in maps:
            m = MMAP_RE.search(line)
            if not m or not os.path.basename(m.group(4)).startswith("libc.so"):
                continue
            dso = m.group(4)
            ranges = self._compare_ranges(dso)
            if ranges:
                self.ranges[dso] = (int(m.group(1), 16) - int(m.group(2), 16), ranges)

    _cache = {}

    @classmethod
    def _compare_ranges(cls, dso):
        real = os.path.realpath(dso)
        if real not in cls._cache:
            cls._cache[real] = cls._compute_ranges(real)
        return cls._cache[real]

    @staticmethod
    def _compute_ranges(real):
        try:
            lib = ctypes.CDLL(real)
            base = None
            with open("/proc/self/maps") as fh:
                for line in fh:
                    parts = line.split()
                    if len(parts) >= 6 and os.path.realpath(parts[-1]) == real:
                        base = int(parts[0].split("-")[0], 16) - int(parts[2], 16)
                        break
            if base is None:
                return []
            targets = set()
            for name in ("memcmp", "bcmp"):
                try:
                    targets.add(ctypes.cast(getattr(lib, name), ctypes.c_void_p).value - base)
                except (AttributeError, TypeError):
                    pass
            frames = subprocess.run(["readelf", "--debug-dump=frames", real], capture_output=True, text=True).stdout
        except OSError:
            return []
        out = []
        for m in re.finditer(r"FDE cie=\S+ pc=([0-9a-f]+)\.\.([0-9a-f]+)", frames):
            lo, hi = int(m.group(1), 16), int(m.group(2), 16)
            if any(lo <= t < hi for t in targets):
                out.append((lo, hi))
        return sorted(set(out))

    def available(self):
        return bool(self.ranges)

    def is_compare(self, dso, ip):
        entry = self.ranges.get(dso)
        if not entry:
            return False
        off = ip - entry[0]
        return any(lo <= off < hi for lo, hi in entry[1])


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for block in iter(lambda: fh.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def read_profile(directory, binary, matcher, bench_path):
    """-> ({case: join_case result}, profile-level counts). Raises JoinError on an input that
    cannot be the profile of this binary and tree."""
    try:
        with open(os.path.join(directory, "cases.json")) as fh:
            names = json.load(fh)
    except (OSError, ValueError) as e:
        raise JoinError("%s: cases.json is missing or unreadable (%s)" % (directory, e))
    if not isinstance(names, dict):
        raise JoinError("%s: cases.json is not an object of slug -> case id" % directory)
    slugs = sorted(f[:-len(".script")] for f in os.listdir(directory) if f.endswith(".script"))
    if not slugs:
        raise JoinError("%s: no .script files" % directory)
    want = binary.build_id()
    if not want:
        raise JoinError("%s has no build id: the profile cannot be tied to it" % bench_path)
    cases = {}
    kernel_total = unparsed_total = lines_total = 0
    libc_ok = True
    for slug in slugs:
        if slug not in names:
            raise JoinError("%s: %s.script has no entry in cases.json" % (directory, slug))
        mmap = os.path.join(directory, slug + ".mmap")
        try:
            recorded = profile_build_ids(mmap, bench_path)
        except OSError as e:
            raise JoinError("%s: %s.mmap is missing or unreadable (%s)" % (directory, slug, e))
        if recorded != {want}:
            raise JoinError("%s: %s.mmap records build id %s for the bench binary, but %s has %s"
                            % (directory, slug, ", ".join(sorted(recorded)) or "none", bench_path, want))
        counts, kernel, unparsed = parse_script(os.path.join(directory, slug + ".script"))
        libc = LibcCompare(mmap)
        libc_ok = libc_ok and libc.available()
        case = names[slug]
        if case in cases:
            raise JoinError("%s: two scripts map to case %r" % (directory, case))
        res = join_case(binary, counts, matcher, bench_path, libc if libc.available() else None)
        res["kernel_samples_dropped"] = kernel
        res["lines_unparsed"] = unparsed
        cases[case] = res
        kernel_total += kernel
        unparsed_total += unparsed
        lines_total += res["samples"] + kernel + unparsed
    if lines_total and fractions.Fraction(unparsed_total, lines_total) > MAX_UNPARSED:
        raise JoinError("%s: %d of %d script lines are not samples (more than 1%%): not the expected "
                        "`perf script -F ip,sym,symoff,dso` output" % (directory, unparsed_total, lines_total))
    bench_samples = sum(c["samples"] - c["samples_other_dso"] for c in cases.values())
    if bench_samples and not sum(c["bench_samples_with_frames"] for c in cases.values()):
        raise JoinError("%s: none of the %d samples in the bench binary has debug info"
                        % (directory, bench_samples))
    if not sum(c["bench_samples_with_tree_frames"] for c in cases.values()):
        raise JoinError("%s: no sample has a source path under the tree (%s): wrong tree, or the binary was "
                        "built from another checkout (--source-prefix)" % (directory, ", ".join(matcher.prefixes)))
    return cases, {"kernel_samples_dropped": kernel_total, "lines_unparsed": unparsed_total,
                   "libc_compare_available": libc_ok}


def build(args):
    with open(args.static) as fh:
        static = json.load(fh)
    prefixes = [os.path.realpath(args.tree)] + [os.path.normpath(p) for p in args.source_prefix]
    matcher = Matcher(static, prefixes)
    binary = ElfBinary(args.binary, args.hotsym)
    profiles, meta = [], []
    for d in args.profile:
        cases, info = read_profile(d, binary, matcher, args.binary)
        profiles.append(cases)
        meta.append({
            "dir": d,
            "samples": sum(c["samples"] for c in cases.values()),
            "kernel_samples_dropped": info["kernel_samples_dropped"],
            "lines_unparsed": info["lines_unparsed"],
            "libc_compare_available": info["libc_compare_available"],
            "cases": {name: {k: v for k, v in c.items() if k != "findings"} for name, c in sorted(cases.items())},
        })
    rows = rank(profiles, args.threshold)
    findings = []
    for r in rows:
        f = matcher.findings[r["id"]]
        first = f["sites"][0]
        row = {"id": r["id"], "rank": r["rank"], "score": r["score"], "hot": r["hot"], "hot_cases": r["hot_cases"],
               "hot_depends_on_inference": r["hot_depends_on_inference"],
               "file": f["file"], "line": f["line"], "expr_line": f["expr_line"],
               "function": first["function"], "package": first["package"], "target": first["target"],
               "cfg_test": first["cfg_test"],
               "sites": [{k: s[k] for k in ("column", "method", "receiver", "function", "function_name", "self_type",
                                             "in_closure", "in_macro", "collection", "key_type", "hasher", "map")}
                         for s in f["sites"]],
               "per_case": r["per_case"]}
        findings.append(row)
    totals = dict.fromkeys(BUCKETS + ("group_samples",), 0)
    extra = dict.fromkeys(("std_leaf_samples", "samples_no_debug", "unsymbolised_bench_samples", "lines_unparsed"), 0)
    for m in meta:
        for c in m["cases"].values():
            for k in totals:
                totals[k] += c["buckets"][k]
            for k in extra:
                extra[k] += c[k]
    return {
        "tool_version": VERSION,
        "static_tool_version": static.get("tool_version"),
        "name": args.name,
        "threshold_percent": args.threshold,
        "inputs": {"static": {"path": args.static, "sha256": sha256(args.static)},
                   "binary": {"path": args.binary, "sha256": sha256(args.binary)},
                   "profiles": [m["dir"] for m in meta]},
        "cases": sorted({c for p in profiles for c in p}),
        "findings": findings,
        "profiles": meta,
        "counts": {
            "static_sites": len(static["sites"]),
            "static_findings": len(matcher.findings),
            "findings_with_samples": len(findings),
            "hot_findings": sum(1 for f in findings if f["hot"]),
            "samples": sum(m["samples"] for m in meta),
            "bucket_totals": totals,
            "other_totals": extra,
        },
    }


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--static", required=True, help="the static half's JSON for the tree")
    ap.add_argument("--binary", required=True, help="the bench binary the profiles were taken of")
    ap.add_argument("--tree", required=True, help="the source tree the static half scanned")
    ap.add_argument("--source-prefix", action="append", default=[],
                    help="another absolute directory the binary's debug info names the tree by (repeatable)")
    ap.add_argument("--profile", action="append", required=True, help="a profile directory (repeatable)")
    ap.add_argument("--hotsym", required=True, help="path of machsmith-hotsym")
    ap.add_argument("--name", default=None, help="workload name recorded in the output")
    ap.add_argument("--threshold", type=float, default=THRESHOLD, help=argparse.SUPPRESS)
    ap.add_argument("--out", required=True)
    args = ap.parse_args(argv)
    if args.name is None:
        args.name = os.path.basename(args.binary)
    try:
        doc = build(args)
    except JoinError as e:
        print("hotjoin: " + str(e), file=sys.stderr)
        return 1
    with open(args.out, "w") as fh:
        json.dump(doc, fh, indent=2, sort_keys=True)
        fh.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
