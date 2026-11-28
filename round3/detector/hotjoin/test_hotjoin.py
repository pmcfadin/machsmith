#!/usr/bin/env python3
"""Tests for the hot join. Run: python3 -m unittest discover -s round3/detector/hotjoin -v

Unit tests use a fake binary (chains and call sites given as data). The end-to-end tests compile
`fixture/` with rustc and need the release build of the detector package
(machsmith-detector, machsmith-hotsym) under $MSX_WORK/target/r3-detector/release.
"""
import collections
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
import hotjoin  # noqa: E402

RUST = "/rustc/abc/library/"
TREE = "/src/tree"


def fr(function, file="", line=None):
    return (function, file, line)


SIP = fr("<core::hash::sip::Hasher<core::hash::sip::Sip13Rounds> as core::hash::Hasher>::write",
         RUST + "core/src/hash/sip.rs", 300)
HASH_ONE = fr("<std::hash::random::RandomState as core::hash::BuildHasher>::hash_one::<&[u8]>",
              RUST + "core/src/hash/mod.rs", 701)
HB_GET = fr("<hashbrown::map::HashMap<alloc::sync::Arc<[u8]>, usize, std::hash::random::RandomState>>::get::<[u8]>",
            "/rust/deps/hashbrown-0.17.1/src/map.rs", 1287)
STD_GET = fr("<std::collections::hash::map::HashMap<alloc::sync::Arc<[u8]>, usize>>::get::<[u8]>",
             RUST + "std/src/collections/hash/map.rs", 1040)
EQ = fr("<[u8] as core::cmp::PartialEq>::eq", RUST + "core/src/slice/cmp.rs", 30)


def user(line, function="<app::Reader>::lookup", file=TREE + "/app/src/reader.rs"):
    return fr(function, file, line)


def call(file, line, expr_line=None, method="get", function="app::Reader::lookup", self_type="app::Reader",
         function_name="lookup", **extra):
    rec = {"file": file, "line": line, "column": 9, "expr_line": expr_line or line, "method": method,
           "receiver": "self.m", "function": function, "function_name": function_name,
           "self_type": self_type, "impl_trait": None, "in_closure": False, "in_macro": None,
           "package": "app", "target": "src", "cfg_test": False}
    rec.update(extra)
    return rec


def site(file, line, **kw):
    rec = call(file, line, **kw)
    rec.update({"collection": "HashMap", "key_type": "Arc<[u8]>", "hasher": "default",
                "map": {"id": file + ":3:5", "name": "Reader::m", "path": "app::Reader::m", "kind": "field",
                        "file": file, "line": 3}})
    return rec


def static_doc(sites=(), unattributed=(), unresolved=()):
    return {"tool_version": "t", "root": ".", "maps": [], "sites": list(sites),
            "unattributed": list(unattributed), "unresolved": list(unresolved), "counts": {}}


class FakeBinary:
    """chains: addr -> frames (innermost first). functions: start addr -> (mangled name, end).
    calls: target start addr -> [call instruction addrs]."""

    def __init__(self, chains, functions, calls=None):
        self.chains = chains
        self.functions = functions
        self.calls = calls or {}
        self.by_name = {name: start for start, (name, _) in functions.items()}

    def symbol_addr(self, name):
        return self.by_name.get(name)

    def function_start(self, addr):
        for start, (_, end) in self.functions.items():
            if start <= addr < end:
                return start
        return None

    def function_name(self, start):
        return self.functions[start][0]

    def frames(self, addrs):
        return {a: self.chains.get(a, []) for a in addrs}

    def call_sites(self, target):
        return list(self.calls.get(target, []))


class Names(unittest.TestCase):
    def test_anchor_frames(self):
        yes = [
            SIP[0], HASH_ONE[0], HB_GET[0], STD_GET[0],
            "hashbrown::map::make_hash::<[u8], std::hash::random::RandomState>",
            "<hashbrown::control::bitmask::BitMask>::lowest_set_bit",
            "<hashbrown::raw::RawTable<(alloc::sync::Arc<[u8]>, usize)>>::find::<hashbrown::map::equivalent_key<[u8], alloc::sync::Arc<[u8]>, usize>::{closure#0}>",
            "<alloc::sync::Arc<[u8]> as core::hash::Hash>::hash::<std::hash::random::DefaultHasher>",
            "<app::Key as core::hash::Hash>::hash::<core::hash::sip::SipHasher13>",
            "<std::hash::random::DefaultHasher as core::hash::Hasher>::finish",
            # legacy mangling
            "hashbrown::map::HashMap<K,V,S,A>::get",
            "std::collections::hash::map::HashMap<K,V,S>::insert",
            "core::hash::BuildHasher::hash_one",
            "<core::hash::sip::Hasher<S> as core::hash::Hasher>::write",
            "std::collections::hash::set::HashSet<T,S>::contains",
        ]
        no = [
            "<app::Reader>::lookup", EQ[0], "core::intrinsics::rotate_left::<u64>",
            # a map type or a hasher only as a generic argument is not a map operation
            "core::ptr::drop_in_place::<std::collections::hash::map::HashMap<u8, u8>>",
            "app::build::<std::hash::random::RandomState>",
            "<alloc::vec::Vec<std::collections::hash::map::HashMap<u8, u8>> as core::ops::drop::Drop>::drop",
            "<fn(&u8) -> hashbrown::raw::Bucket<u8> as core::ops::function::FnOnce<(&u8,)>>::call_once",
            "alloc::collections::btree::map::BTreeMap<K,V,A>::get", "memcmp", "",
        ]
        for n in yes:
            self.assertTrue(hotjoin.is_anchor(n), n)
        for n in no:
            self.assertFalse(hotjoin.is_anchor(n), n)

    def test_function_identity(self):
        f = hotjoin.function_id
        self.assertEqual(f("<app::Reader>::lookup"), "app::Reader::lookup")
        self.assertEqual(f("<app::Reader<T> as app::Lookup<K>>::find::<u8>::{closure#0}"), "app::Reader::find")
        self.assertEqual(f("app::run::{closure#1}::{closure#0}"), "app::run")
        self.assertEqual(f("app::Reader<T>::lookup"), "app::Reader::lookup")
        self.assertEqual(f("app::run::{{closure}}"), "app::run")


class Chains(unittest.TestCase):
    def test_caller_is_the_first_frame_outside_the_outermost_anchor(self):
        chain = [SIP, HASH_ONE, HB_GET, STD_GET, user(12), fr("<app::Bench>::run", TREE + "/app/src/b.rs", 40)]
        self.assertEqual(hotjoin.classify_chain(chain), ("loc", user(12)))
        # A non-anchor frame between anchors (the equality closure) does not end the group.
        chain = [EQ, fr("hashbrown::map::equivalent_key::<[u8], K, V>::{closure#0}", "/rust/deps/x.rs", 1),
                 HB_GET, STD_GET, user(12)]
        self.assertEqual(hotjoin.classify_chain(chain), ("loc", user(12)))

    def test_no_anchor_and_out_of_line(self):
        self.assertEqual(hotjoin.classify_chain([EQ, user(12)]), ("none", None))
        self.assertEqual(hotjoin.classify_chain([]), ("none", None))
        # The physical function itself is a group function: its caller is not in the chain.
        self.assertEqual(hotjoin.classify_chain([fr("core::num::rotate", RUST + "x.rs", 1), SIP]), ("callee", None))


class Matching(unittest.TestCase):
    F = "app/src/reader.rs"

    def matcher(self, **kw):
        return hotjoin.Matcher(static_doc(**kw), [TREE])

    def test_exact_line_then_expression_range(self):
        m = self.matcher(sites=[site(self.F, 12, expr_line=10), site(self.F, 20), site(self.F, 20, column=30)])
        self.assertEqual(m.match(user(12)), ("finding", self.F + ":12", "line"))
        self.assertEqual(m.match(user(10)), ("finding", self.F + ":12", "line"))
        self.assertEqual(m.match(user(11)), ("finding", self.F + ":12", "line"))
        # Two sites on one line are one finding.
        self.assertEqual(m.match(user(20)), ("finding", self.F + ":20", "line"))
        self.assertEqual(len(m.findings[self.F + ":20"]["sites"]), 2)
        self.assertEqual(m.match(user(13)), ("no_site", None, None))

    def test_exact_line_wins_over_a_containing_range_and_inner_range_wins(self):
        m = self.matcher(sites=[site(self.F, 30, expr_line=20), site(self.F, 25), site(self.F, 28, expr_line=26)])
        self.assertEqual(m.match(user(25))[1], self.F + ":25")
        self.assertEqual(m.match(user(27))[1], self.F + ":28")
        self.assertEqual(m.match(user(22))[1], self.F + ":30")

    def test_other_lists_and_buckets(self):
        m = self.matcher(sites=[site(self.F, 12)], unattributed=[call(self.F, 14)], unresolved=[call(self.F, 16)])
        self.assertEqual(m.match(user(14))[0], "unattributed")
        self.assertEqual(m.match(user(16))[0], "unresolved")
        self.assertEqual(m.match(user(18))[0], "no_site")
        self.assertEqual(m.match(fr("dep::f", "/home/x/.cargo/registry/src/dep/src/lib.rs", 12))[0], "outside_tree")
        # Same relative path under another root is not the tree.
        self.assertEqual(m.match(fr("x::f", "/elsewhere/" + self.F, 12))[0], "outside_tree")
        # A site wins over an unattributed call on the same line.
        m = self.matcher(sites=[site(self.F, 12)], unattributed=[call(self.F, 12)])
        self.assertEqual(m.match(user(12))[0], "finding")

    def test_function_fallback_when_the_caller_has_no_line(self):
        m = self.matcher(sites=[site(self.F, 12)])
        self.assertEqual(m.match(fr("<app::Reader>::lookup")), ("finding", self.F + ":12", "function"))
        self.assertEqual(m.match(fr("<app::Reader>::other")), ("no_line", None, None))
        # Two detector calls in the function: not unique, no attribution.
        m = self.matcher(sites=[site(self.F, 12)], unresolved=[call(self.F, 13)])
        self.assertEqual(m.match(fr("<app::Reader>::lookup")), ("no_line", None, None))
        m = self.matcher(sites=[site(self.F, 12), site(self.F, 15)])
        self.assertEqual(m.match(fr("<app::Reader>::lookup")), ("no_line", None, None))


def samples(binary, counts):
    """{addr: n} -> Counter keyed like a parsed script, all in the bench dso."""
    out = collections.Counter()
    for addr, n in counts.items():
        start = binary.function_start(addr)
        out[(binary.function_name(start), addr - start, "/bin/bench")] += n
    return out


class Join(unittest.TestCase):
    F = "app/src/reader.rs"
    # physical functions
    LOOKUP, OTHER, WRITE, INSERT, HARNESS = 0x1000, 0x2000, 0x3000, 0x4000, 0x5000
    FUNCS = {0x1000: ("_Rlookup", 0x1100), 0x2000: ("_Rother", 0x2100), 0x3000: ("_Rwrite", 0x3100),
             0x4000: ("_Rinsert", 0x4100), 0x5000: ("_Rharness", 0x5100)}

    def run_case(self, chains, counts, calls=None, **lists):
        b = FakeBinary(chains, self.FUNCS, calls)
        m = hotjoin.Matcher(static_doc(**lists), [TREE])
        return hotjoin.join_case(b, samples(b, counts), m, "/bin/bench", None)

    def test_inline_samples_and_buckets(self):
        other = fr("<app::Reader>::other", TREE + "/" + self.F, 50)
        chains = {
            0x1010: [SIP, HASH_ONE, HB_GET, STD_GET, user(12)],
            0x1020: [EQ, HB_GET, STD_GET, user(12)],
            0x1030: [user(13)],                                  # not hashing
            0x2010: [HB_GET, STD_GET, other],                    # hashing, no detector call there
            0x2020: [HB_GET, fr("dep::f", "/cargo/dep/src/lib.rs", 5)],
            0x2030: [HB_GET, STD_GET, fr("<app::Reader>::nolines")],
        }
        r = self.run_case(chains, {0x1010: 50, 0x1020: 20, 0x1030: 10, 0x2010: 7, 0x2020: 5, 0x2030: 8},
                          sites=[site(self.F, 12)])
        self.assertEqual(r["samples"], 100)
        f = r["findings"][self.F + ":12"]
        self.assertEqual((f["samples_line"], f["samples_function"], f["samples_out_of_line"]), (70, 0, 0))
        b = r["buckets"]
        self.assertEqual(b["group_samples"], 90)
        self.assertEqual(b["attributed_to_sites"], 70)
        self.assertEqual(b["hash_samples_no_site"], 7)
        self.assertEqual(b["hash_samples_outside_tree"], 5)
        self.assertEqual(b["hash_samples_no_line"], 8)
        self.assertEqual(r["no_site_locations"], [{"file": self.F, "line": 50, "samples": 7}])

    def test_out_of_line_callee_with_one_live_caller_goes_to_its_site(self):
        chains = {
            0x1010: [HB_GET, STD_GET, user(12)],
            0x1050: [HASH_ONE, HB_GET, STD_GET, user(12)],        # the call to write, made inside hash_one
            0x2050: [HASH_ONE, HB_GET, STD_GET, fr("<app::Reader>::other", TREE + "/" + self.F, 50)],
            0x3010: [SIP],                                        # out-of-line Hasher::write
        }
        calls = {self.WRITE: [0x1050, 0x2050]}
        # `other` has no sample in this case: only lookup's call site is live.
        r = self.run_case(chains, {0x1010: 30, 0x3010: 20}, calls, sites=[site(self.F, 12), site(self.F, 50)])
        f = r["findings"][self.F + ":12"]
        self.assertEqual((f["samples_line"], f["samples_out_of_line"]), (30, 20))
        self.assertEqual(r["buckets"]["hash_samples_shared_callee"], 0)
        self.assertNotIn(self.F + ":50", r["findings"])

    def test_out_of_line_callee_with_two_live_callers_is_shared(self):
        chains = {
            0x1010: [HB_GET, STD_GET, user(12)],
            0x1050: [HASH_ONE, HB_GET, STD_GET, user(12)],
            0x2010: [fr("<app::Reader>::other", TREE + "/" + self.F, 49)],
            0x2050: [HASH_ONE, HB_GET, STD_GET, fr("<app::Reader>::other", TREE + "/" + self.F, 50)],
            0x3010: [SIP],
        }
        r = self.run_case(chains, {0x1010: 30, 0x2010: 1, 0x3010: 20}, {self.WRITE: [0x1050, 0x2050]},
                          sites=[site(self.F, 12), site(self.F, 50)])
        self.assertEqual(r["findings"][self.F + ":12"]["samples_out_of_line"], 0)
        self.assertEqual(r["buckets"]["hash_samples_shared_callee"], 20)
        self.assertEqual(r["findings"][self.F + ":12"]["samples_shared_candidate"], 20)
        self.assertEqual(r["findings"][self.F + ":50"]["samples_shared_candidate"], 20)
        self.assertEqual(r["shared_callees"], [{"function": SIP[0], "samples": 20,
                                                "candidates": ["finding:" + self.F + ":12", "finding:" + self.F + ":50"]}])

    def test_direct_call_from_user_code_and_nested_callees(self):
        insert = fr("<std::collections::hash::map::HashMap<u8, u8>>::insert", RUST + "std/src/collections/hash/map.rs", 1200)
        chains = {
            0x1010: [user(13)],
            0x1060: [user(12)],            # lookup calls the out-of-line insert directly at line 12
            0x4010: [HB_GET, insert],      # inside insert
            0x4050: [HASH_ONE, insert],    # insert calls write
            0x3010: [SIP],
        }
        calls = {self.INSERT: [0x1060], self.WRITE: [0x4050]}
        r = self.run_case(chains, {0x1010: 5, 0x4010: 10, 0x3010: 4}, calls, sites=[site(self.F, 12, method="insert")])
        f = r["findings"][self.F + ":12"]
        self.assertEqual((f["samples_line"], f["samples_out_of_line"]), (0, 14))

    def test_callee_without_a_live_caller(self):
        r = self.run_case({0x3010: [SIP]}, {0x3010: 9}, {self.WRITE: []}, sites=[site(self.F, 12)])
        self.assertEqual(r["buckets"]["hash_samples_no_caller"], 9)
        self.assertEqual(r["buckets"]["group_samples"], 9)
        self.assertEqual(r["findings"], {})

    def test_every_group_sample_is_in_exactly_one_bucket(self):
        chains = {
            0x1010: [HB_GET, STD_GET, user(12)], 0x1020: [HB_GET, STD_GET, user(14)],
            0x1030: [HB_GET, STD_GET, user(16)], 0x1040: [HB_GET, STD_GET, user(99)],
            0x3010: [SIP], 0x5010: [fr("criterion::run", "/c.rs", 1)],
        }
        r = self.run_case(chains, {0x1010: 1, 0x1020: 2, 0x1030: 3, 0x1040: 4, 0x3010: 5, 0x5010: 6}, {self.WRITE: []},
                          sites=[site(self.F, 12)], unattributed=[call(self.F, 14)], unresolved=[call(self.F, 16)])
        b = r["buckets"]
        parts = ["attributed_to_sites", "hash_samples_unattributed", "hash_samples_unresolved", "hash_samples_no_site",
                 "hash_samples_outside_tree", "hash_samples_no_line", "hash_samples_shared_callee",
                 "hash_samples_no_caller"]
        self.assertEqual(sum(b[p] for p in parts), b["group_samples"])
        self.assertEqual([b[p] for p in parts], [1, 2, 3, 4, 0, 0, 0, 5])
        self.assertEqual(r["samples"], 21)


class Ranking(unittest.TestCase):
    def case(self, total, **findings):
        return {"samples": total, "findings": {k: {"samples_line": v, "samples_function": 0, "samples_out_of_line": 0,
                                                   "samples_shared_candidate": 0} for k, v in findings.items()}}

    def test_hot_needs_three_percent_in_every_profile_and_rank_is_by_lowest_share(self):
        a = {"c1": self.case(1000, x=500, y=40, z=29), "c2": self.case(1000, x=10, y=100)}
        b = {"c1": self.case(1000, x=300, y=20, z=100), "c2": self.case(1000, x=10, y=31)}
        out = hotjoin.rank([a, b], 3.0)
        rows = {r["id"]: r for r in out}
        self.assertEqual([r["id"] for r in out], ["x", "y", "z"])
        self.assertEqual([r["rank"] for r in out], [1, 2, 3])
        # x: c1 min(50, 30) = 30; c2 min(1, 1) = 1 -> score 30, hot.
        self.assertEqual(rows["x"]["score"], 30.0)
        self.assertTrue(rows["x"]["hot"])
        self.assertEqual(rows["x"]["hot_cases"], ["c1"])
        # y: c1 min(4, 2) = 2; c2 min(10, 3.1) = 3.1 -> hot through c2 only.
        self.assertEqual(rows["y"]["score"], 3.1)
        self.assertEqual(rows["y"]["hot_cases"], ["c2"])
        # z: 2.9 and 10 in c1, absent in c2 -> lowest share 2.9, not hot.
        self.assertEqual(rows["z"]["score"], 2.9)
        self.assertFalse(rows["z"]["hot"])
        self.assertEqual(rows["z"]["per_case"]["c2"]["min_share"], 0.0)

    def test_a_case_missing_from_a_profile_counts_as_zero(self):
        out = hotjoin.rank([{"c1": self.case(100, x=50)}, {"c2": self.case(100, x=50)}], 3.0)
        self.assertEqual(out[0]["score"], 0.0)
        self.assertFalse(out[0]["hot"])

    def test_ties_are_broken_by_id(self):
        a = {"c": self.case(100, b=10, a=10)}
        self.assertEqual([r["id"] for r in hotjoin.rank([a], 3.0)], ["a", "b"])


class Script(unittest.TestCase):
    def test_parse_drops_kernel_addresses_and_splits_offsets(self):
        text = (" ffffffffb0400b90 [unknown] ([unknown])\n"
                "     5d3724436247 _Rsym+0x147 (/w/bin/bench)\n"
                "     5d3724436247 _Rsym+0x147 (/w/bin/bench)\n"
                "     744d6dc00000 [unknown] (/usr/lib/libc.so.6)\n"
                "     5d3724436000 _Rother (/w/bin/bench)\n")
        with tempfile.NamedTemporaryFile("w", suffix=".script", delete=False) as fh:
            fh.write(text)
        try:
            counts, kernel = hotjoin.parse_script(fh.name)
        finally:
            os.unlink(fh.name)
        self.assertEqual(kernel, 1)
        self.assertEqual(counts[("_Rsym", 0x147, "/w/bin/bench", 0x5d3724436247)], 2)
        self.assertEqual(counts[("_Rother", 0, "/w/bin/bench", 0x5d3724436000)], 1)
        self.assertEqual(sum(counts.values()), 4)


class Report(unittest.TestCase):
    def doc(self, hot=True, order=("x", "y")):
        def finding(i, name):
            return {"id": name + ".rs:1", "rank": i + 1, "score": 50.0 - i, "hot": hot and i == 0,
                    "sites": [{"map": {"name": "T::" + name}, "method": "get", "function_name": "look_" + name}]}
        return {"findings": [finding(i, n) for i, n in enumerate(order)]}

    def test_expected_first_finding(self):
        import report
        self.assertTrue(report.check_expect(self.doc(), "T::x", "get", "look_x")[0])
        self.assertFalse(report.check_expect(self.doc(hot=False), "T::x", "get", "look_x")[0])
        self.assertFalse(report.check_expect(self.doc(order=("y", "x")), "T::x", "get", "look_x")[0])
        self.assertFalse(report.check_expect(self.doc(), "T::x", "insert", "look_x")[0])
        self.assertFalse(report.check_expect({"findings": []}, "T::x", "get", "look_x")[0])


WORK = os.environ.get("MSX_WORK", "/home/dev/projects/machsmith/work")
RELEASE = os.path.join(WORK, "target", "r3-detector", "release")
FIXTURE = os.path.join(HERE, "fixture")
SCAN = os.path.join(os.path.dirname(HERE), "scan.sh")


def llvm(tool):
    sysroot = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True, check=True).stdout.strip()
    return os.path.join(sysroot, "lib", "rustlib", "x86_64-unknown-linux-gnu", "bin", tool)


class EndToEnd(unittest.TestCase):
    """A real binary, a synthetic profile: one sample per instruction of the fixture's functions
    and of every out-of-line hashing function."""

    @classmethod
    def setUpClass(cls):
        for tool in ("machsmith-detector", "machsmith-hotsym"):
            if not os.path.exists(os.path.join(RELEASE, tool)):
                raise AssertionError("build the detector package first (see README): missing " + tool)
        cls.tmp = tempfile.mkdtemp(prefix="hotjoin-", dir=os.path.join(WORK, "tmp"))
        cls.bins = {}
        # The pinned toolchain mangles with v0 and refuses `legacy` without unstable options, so
        # legacy names are covered by the name tests above only.
        exe = os.path.join(cls.tmp, "hotfix-v0")
        subprocess.run(["rustc", "--edition", "2021", "--crate-name", "hotfix", "-O", "-g", "-C", "codegen-units=1",
                        "-o", exe, os.path.join(FIXTURE, "src", "main.rs")], check=True, cwd=FIXTURE)
        cls.bins["v0"] = exe

    @classmethod
    def tearDownClass(cls):
        import shutil
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def marker(self, word):
        with open(os.path.join(FIXTURE, "src", "main.rs")) as fh:
            hits = [i + 1 for i, l in enumerate(fh) if word in l]
        self.assertEqual(len(hits), 1)
        return hits[0]

    def synth_profile(self, exe, name):
        """Writes <tmp>/<name>/all.script with one sample per instruction of the functions chosen."""
        dis = subprocess.run([llvm("llvm-objdump"), "-d", "--no-show-raw-insn", exe], capture_output=True,
                             text=True, check=True).stdout
        names = subprocess.run([os.path.join(RELEASE, "machsmith-hotsym"), "demangle"], capture_output=True, text=True,
                               check=True, input="\n".join(re.findall(r"^[0-9a-f]+ <(.*)>:$", dis, re.M)) + "\n").stdout
        mangled = re.findall(r"^[0-9a-f]+ <(.*)>:$", dis, re.M)
        nice = dict(zip(mangled, names.splitlines()))
        d = os.path.join(self.tmp, name)
        os.makedirs(d, exist_ok=True)
        lines, cur, start, chosen = [], None, 0, set()
        for line in dis.splitlines():
            m = re.match(r"^([0-9a-f]+) <(.*)>:$", line)
            if m:
                cur, start = m.group(2), int(m.group(1), 16)
                continue
            m = re.match(r"^\s*([0-9a-f]+):\s", line)
            if not m or cur is None:
                continue
            pretty = nice.get(cur, cur)
            if "hotfix" in pretty or hotjoin.is_anchor(pretty):
                addr = int(m.group(1), 16)
                chosen.add(pretty)
                lines.append(" %16x %s+0x%x (%s)\n" % (0x550000000000 + addr, cur, addr - start, exe))
        with open(os.path.join(d, "all.script"), "w") as fh:
            fh.writelines(lines)
        with open(os.path.join(d, "cases.json"), "w") as fh:
            json.dump({"all": "group/all"}, fh)
        return d, len(lines), chosen

    def scan(self, exe, profiles, out):
        tree = os.path.relpath(FIXTURE, self.tmp)
        cmd = ["bash", SCAN, tree, "hot-fixture", os.path.relpath(exe, self.tmp)]
        cmd += [os.path.relpath(p, self.tmp) for p in profiles] + ["--out", out]
        subprocess.run(cmd, check=True, cwd=self.tmp, capture_output=True, text=True)
        with open(os.path.join(self.tmp, out, "hot-" + os.path.basename(exe) + ".json")) as fh:
            return json.load(fh)

    def check(self, mangling):
        exe = self.bins[mangling]
        prof, n, chosen = self.synth_profile(exe, "prof-" + mangling)
        doc = self.scan(exe, [prof, prof], "out-" + mangling)
        self.assertTrue(any("lookup" in c for c in chosen), chosen)
        self.assertEqual(doc["cases"], ["group/all"])
        ids = {f["id"]: f for f in doc["findings"]}
        lookup = "src/main.rs:%d" % self.marker("LOOKUP-SITE")
        mark = "src/main.rs:%d" % self.marker("MARK-SITE")
        self.assertIn(lookup, ids, sorted(ids))
        self.assertIn(mark, ids, sorted(ids))
        p = ids[lookup]["per_case"]["group/all"]["profiles"][0]
        self.assertGreater(p["samples_line"], 0)
        self.assertEqual(ids[lookup]["sites"][0]["method"], "get")
        self.assertEqual(ids[lookup]["sites"][0]["map"]["name"], "Index::by_key")
        # Both profiles are the same file: lowest share equals the share.
        self.assertEqual(ids[lookup]["per_case"]["group/all"]["min_share"], p["share"])
        b = doc["profiles"][0]["cases"]["group/all"]["buckets"]
        self.assertEqual(doc["profiles"][0]["cases"]["group/all"]["samples"], n)
        parts = ["attributed_to_sites", "hash_samples_unattributed", "hash_samples_unresolved", "hash_samples_no_site",
                 "hash_samples_outside_tree", "hash_samples_no_line", "hash_samples_shared_callee",
                 "hash_samples_no_caller"]
        self.assertEqual(sum(b[k] for k in parts), b["group_samples"])
        self.assertGreater(b["attributed_to_sites"], 0)
        # `no_map_here` has no hashing: nothing of it is in the group. The insert loop in `main`
        # is a detector site too (ix.by_key.insert), so main may hold findings.
        for f in doc["findings"]:
            for s in f["sites"]:
                self.assertNotEqual(s["function_name"], "no_map_here")
        return doc

    def test_real_binary_synthetic_profile(self):
        self.check("v0")

    def test_scan_is_byte_identical_on_rerun_and_has_no_absolute_paths(self):
        exe = self.bins["v0"]
        prof, _, _ = self.synth_profile(exe, "prof-det")
        outs = []
        for _ in range(2):
            # The same command twice (the output names its own paths, so the directory is the same).
            self.scan(exe, [prof], "det")
            files = sorted(os.listdir(os.path.join(self.tmp, "det")))
            self.assertEqual(files, ["hot-hotfix-v0.json", "static.json"])
            blobs = []
            for f in files:
                with open(os.path.join(self.tmp, "det", f), "rb") as fh:
                    blobs.append(fh.read())
            outs.append(blobs)
            for f in files:
                os.unlink(os.path.join(self.tmp, "det", f))
        self.assertEqual(outs[0], outs[1])
        for blob in outs[0]:
            self.assertNotIn(self.tmp.encode(), blob)
            self.assertNotIn(b"/home/", blob)


if __name__ == "__main__":
    unittest.main()
