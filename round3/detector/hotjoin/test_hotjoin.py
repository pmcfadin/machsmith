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


def static_doc(sites=(), unattributed=(), unresolved=(), other=()):
    """`other`: (function, self_type, function_name, n) for access calls resolved to other types."""
    per = collections.Counter()
    for c in list(sites) + list(unattributed) + list(unresolved):
        per[(c["function"], c["self_type"], c["function_name"])] += 1
    for function, self_type, function_name, n in other:
        per[(function, self_type, function_name)] += n
    functions = [{"function": f, "self_type": t, "function_name": m, "package": "app", "access_calls": n}
                 for (f, t, m), n in sorted(per.items(), key=str)]
    return {"tool_version": "t", "root": ".", "maps": [], "sites": list(sites), "functions": functions,
            "unattributed": list(unattributed), "unresolved": list(unresolved), "counts": {}}


class FakeBinary:
    """chains: addr -> frames (innermost first). functions: start addr -> (mangled name, end).
    calls: target start addr -> [call instruction addrs]."""

    def __init__(self, chains, functions, calls=None):
        self.chains = chains
        self.functions = functions
        self.calls = calls or {}
        self.by_name = {name: start for start, (name, _) in functions.items()}

    def build_id(self):
        return "aa11"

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


ROTATE = fr("core::num::<impl u64>::rotate_left", RUST + "core/src/num/uint_macros.rs", 473)
OR_INSERT = fr("<std::collections::hash::map::Entry<u64, u64>>::or_insert_with::<app::cached::{closure#0}>",
               RUST + "std/src/collections/hash/map.rs", 2600)
FOLD = fr("<std::collections::hash::map::Values<u64, u64> as core::iter::traits::iterator::Iterator>::fold::<usize, _>",
          RUST + "std/src/collections/hash/map.rs", 2100)
FROM_ITER = fr("<std::collections::hash::map::HashMap<u64, u64> as core::iter::traits::collect::FromIterator<(u64, u64)>>::from_iter::<_>",
               RUST + "std/src/collections/hash/map.rs", 3000)
ITER_MAP = fr("core::iter::adapters::map::map_fold::<_, _, _, _>::{closure#0}", RUST + "core/src/iter/adapters/map.rs", 88)


class Chains(unittest.TestCase):
    def test_caller_is_the_first_frame_outside_the_innermost_run_of_group_frames(self):
        chain = [SIP, HASH_ONE, HB_GET, STD_GET, user(12), fr("<app::Bench>::run", TREE + "/app/src/b.rs", 40)]
        self.assertEqual(hotjoin.classify_chain(chain), ("loc", user(12)))

    def test_a_closure_body_run_inside_a_map_call_is_not_hashing(self):
        # cache.entry(k).or_insert_with(|| heavy(k)): heavy's instructions, on one line or two.
        heavy = fr("app::heavy", TREE + "/app/src/reader.rs", 70)
        closure = fr("app::cached::{closure#0}", TREE + "/app/src/reader.rs", 12)
        self.assertEqual(hotjoin.classify_chain([heavy, closure, OR_INSERT, user(12)]), ("none", None))
        self.assertEqual(hotjoin.classify_chain([heavy, closure, OR_INSERT, user(13)]), ("none", None))
        # The entry lookup itself is.
        self.assertEqual(hotjoin.classify_chain([SIP, HASH_ONE, OR_INSERT, user(12)])[0], "loc")

    def test_a_lookup_in_a_closure_under_a_map_typed_frame_belongs_to_the_closure(self):
        # keys.iter().map(|k| (*k, *ix.get(k).unwrap())).collect::<HashMap<_, _>>()
        closure = fr("app::rebuild::{closure#0}", TREE + "/app/src/reader.rs", 21)
        chain = [SIP, HASH_ONE, HB_GET, STD_GET, closure, ITER_MAP, FROM_ITER, user(22)]
        self.assertEqual(hotjoin.classify_chain(chain), ("loc", closure))
        # m.values().filter(|v| set.contains(v)).count()
        chain = [SIP, HASH_ONE, HB_GET, closure, ITER_MAP, FOLD, user(30)]
        self.assertEqual(hotjoin.classify_chain(chain), ("loc", closure))
        # The collect's own insert: its caller is library code, which is where the walk stops.
        chain = [HB_GET, FROM_ITER, fr("core::iter::traits::iterator::Iterator::collect::<_>", RUST + "core/src/iter/traits/iterator.rs", 2000), user(22)]
        self.assertEqual(hotjoin.classify_chain(chain)[1][0], "core::iter::traits::iterator::Iterator::collect::<_>")

    def test_library_leaf_helpers_directly_inside_a_group_frame_are_hashing(self):
        # D3-20: rotate_left inside a SipHash round, the slice comparison inside the probe.
        self.assertEqual(hotjoin.classify_chain([ROTATE, SIP, HASH_ONE, HB_GET, user(12)]), ("loc", user(12)))
        self.assertEqual(hotjoin.classify_chain([EQ, HB_GET, STD_GET, user(12)]), ("loc", user(12)))
        self.assertEqual(hotjoin.classify_chain([ROTATE, EQ, HB_GET, STD_GET, user(12)]), ("loc", user(12)))
        # Inside an out-of-line group function the caller is still not in the chain.
        self.assertEqual(hotjoin.classify_chain([ROTATE, SIP]), ("callee", None))
        self.assertEqual(hotjoin.std_leaf_skip([ROTATE, SIP, HASH_ONE, user(12)]), 1)
        self.assertEqual(hotjoin.std_leaf_skip([ROTATE, EQ, HB_GET, user(12)]), 2)
        self.assertEqual(hotjoin.std_leaf_skip([SIP, user(12)]), 0)

    def test_a_library_helper_is_not_hashing_unless_it_sits_directly_inside_a_group_frame(self):
        closure = fr("app::cached::{closure#0}", TREE + "/app/src/reader.rs", 12)
        dep = fr("dep::mix", "/home/x/.cargo/registry/src/dep-1.0/src/lib.rs", 9)
        # c.entry(k).or_insert_with(|| k.rotate_left(7)): the helper is called by the closure, a
        # tree frame lies between it and the map frame.
        self.assertEqual(hotjoin.classify_chain([ROTATE, closure, OR_INSERT, user(12)]), ("none", None))
        self.assertEqual(hotjoin.std_leaf_skip([ROTATE, closure, OR_INSERT, user(12)]), 0)
        # The same with a dependency's frame between.
        self.assertEqual(hotjoin.classify_chain([ROTATE, dep, SIP, HASH_ONE, user(12)]), ("none", None))
        # A helper with no group frame at all, or as the whole chain.
        self.assertEqual(hotjoin.classify_chain([ROTATE, user(12)]), ("none", None))
        self.assertEqual(hotjoin.classify_chain([ROTATE]), ("none", None))
        # Tree or dependency code as the innermost frame is never hashing.
        self.assertEqual(hotjoin.classify_chain([user(70), OR_INSERT, user(12)]), ("none", None))
        self.assertEqual(hotjoin.classify_chain([dep, HB_GET, user(12)]), ("none", None))
        # A helper is recognised by where its source is, not by its name.
        fake = fr("core::num::<impl u64>::rotate_left", TREE + "/app/src/core.rs", 3)
        self.assertEqual(hotjoin.classify_chain([fake, SIP, user(12)]), ("none", None))

    def test_innermost_frame_decides(self):
        self.assertEqual(hotjoin.classify_chain([user(12)]), ("none", None))
        self.assertEqual(hotjoin.classify_chain([]), ("none", None))
        # Every frame up to the physical function is a group frame: the caller is not in the chain.
        self.assertEqual(hotjoin.classify_chain([SIP]), ("callee", None))
        self.assertEqual(hotjoin.classify_chain([HASH_ONE, HB_GET]), ("callee", None))


class Matching(unittest.TestCase):
    F = "app/src/reader.rs"

    def matcher(self, **kw):
        return hotjoin.Matcher(static_doc(**kw), [TREE])

    def test_exact_line_then_expression_range(self):
        m = self.matcher(sites=[site(self.F, 12, expr_line=10), site(self.F, 20), site(self.F, 20, column=30)])
        self.assertEqual(m.match(user(12)), ("finding", self.F + ":12", "line_exact"))
        self.assertEqual(m.match(user(10)), ("finding", self.F + ":12", "line_range"))
        self.assertEqual(m.match(user(11)), ("finding", self.F + ":12", "line_range"))
        # Two sites on one line are one finding.
        self.assertEqual(m.match(user(20)), ("finding", self.F + ":20", "line_exact"))
        self.assertEqual(len(m.findings[self.F + ":20"]["sites"]), 2)
        self.assertEqual(m.match(user(13)), ("no_site", None, None))

    def test_exact_line_wins_over_a_containing_range_and_inner_range_wins(self):
        m = self.matcher(sites=[site(self.F, 30, expr_line=20), site(self.F, 25), site(self.F, 28, expr_line=26)])
        self.assertEqual(m.match(user(25))[1], self.F + ":25")
        self.assertEqual(m.match(user(27))[1], self.F + ":28")
        self.assertEqual(m.match(user(22))[1], self.F + ":30")

    def test_exact_line_of_any_detector_call_beats_a_finding_range(self):
        # A finding spread over lines 20..30 with other calls written inside it.
        m = self.matcher(sites=[site(self.F, 30, expr_line=20)], unattributed=[call(self.F, 24)],
                         unresolved=[call(self.F, 26)])
        self.assertEqual(m.match(user(24)), ("unattributed", None, None))
        self.assertEqual(m.match(user(26)), ("unresolved", None, None))
        self.assertEqual(m.match(user(25)), ("finding", self.F + ":30", "line_range"))
        self.assertEqual(m.match(user(30)), ("finding", self.F + ":30", "line_exact"))
        # A finding's range beats the range of another kind of call.
        m = self.matcher(sites=[site(self.F, 30, expr_line=28)], unresolved=[call(self.F, 40, expr_line=20)])
        self.assertEqual(m.match(user(29))[0], "finding")
        self.assertEqual(m.match(user(22))[0], "unresolved")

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

    def test_function_fallback_needs_the_site_to_be_the_functions_only_access_call(self):
        # The function also has a `get` the static half resolved to another type (a Vec, an
        # FxHashMap): the sample may be that call's, so nothing is attributed.
        m = self.matcher(sites=[site(self.F, 12)], other=[("app::Reader::lookup", "app::Reader", "lookup", 1)])
        self.assertEqual(m.match(fr("<app::Reader>::lookup")), ("no_line", None, None))
        # Two sites on one line are still one finding and the function's only calls.
        m = self.matcher(sites=[site(self.F, 12), site(self.F, 12, column=30)])
        self.assertEqual(m.match(fr("<app::Reader>::lookup"))[0], "finding")
        # The fallback can be switched off (it is, for call sites of out-of-line functions).
        m = self.matcher(sites=[site(self.F, 12)])
        self.assertEqual(m.match(fr("<app::Reader>::lookup"), by_function=False), ("no_line", None, None))

    def test_a_static_document_without_the_function_list_is_refused(self):
        doc = static_doc(sites=[site(self.F, 12)])
        del doc["functions"]
        with self.assertRaises(hotjoin.JoinError):
            hotjoin.Matcher(doc, [TREE])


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
            0x1020: [EQ, HB_GET, STD_GET, user(12)],             # a library leaf inside the probe
            0x1030: [user(13)],                                  # not hashing
            0x2010: [HB_GET, STD_GET, other],                    # hashing, no detector call there
            0x2020: [HB_GET, fr("dep::f", "/cargo/dep/src/lib.rs", 5)],
            0x2030: [HB_GET, STD_GET, fr("<app::Reader>::nolines")],
        }
        r = self.run_case(chains, {0x1010: 50, 0x1020: 20, 0x1030: 10, 0x2010: 7, 0x2020: 5, 0x2030: 8},
                          sites=[site(self.F, 12)])
        self.assertEqual(r["samples"], 100)
        f = r["findings"][self.F + ":12"]
        self.assertEqual((f["samples_line_exact"], f["samples_line_range"], f["samples_function"],
                          f["samples_out_of_line"]), (70, 0, 0, 0))
        # The slice comparison's own instructions are group samples (D3-20); how many of the
        # finding's samples are such library leaf frames is kept as a breakdown.
        self.assertEqual(f["samples_std_leaf"], 20)
        self.assertEqual(r["std_leaf_samples"], 20)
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
        self.assertEqual((f["samples_line_exact"], f["samples_out_of_line"]), (30, 20))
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
        self.assertEqual((f["samples_line_exact"], f["samples_out_of_line"]), (0, 14))

    def test_a_live_call_site_without_debug_info_or_line_is_a_candidate(self):
        base = {0x1010: [HB_GET, STD_GET, user(12)], 0x1050: [HASH_ONE, HB_GET, STD_GET, user(12)], 0x3010: [SIP]}
        for other_site in ([], [fr("<app::Reader>::other")], [fr("<app::Reader>::other", TREE + "/" + self.F, None)]):
            chains = dict(base)
            chains[0x2010] = [fr("<app::Reader>::other", TREE + "/" + self.F, 49)]
            chains[0x2050] = other_site        # the second caller of write: no frames, or no line
            r = self.run_case(chains, {0x1010: 30, 0x2010: 1, 0x3010: 20}, {self.WRITE: [0x1050, 0x2050]},
                              sites=[site(self.F, 12)])
            f = r["findings"][self.F + ":12"]
            self.assertEqual(f["samples_out_of_line"], 0, other_site)
            self.assertEqual(f["samples_shared_candidate"], 20, other_site)
            self.assertEqual(r["buckets"]["hash_samples_shared_callee"], 20, other_site)
            self.assertEqual(r["shared_callees"][0]["candidates"], ["finding:" + self.F + ":12", "no_line"])

    def test_a_library_helper_called_by_a_closure_inside_a_map_call_is_not_counted(self):
        closure = fr("<app::Reader>::lookup::{closure#0}", TREE + "/" + self.F, 12)
        chains = {0x1010: [SIP, HASH_ONE, OR_INSERT, user(12)],          # the entry lookup
                  0x1020: [ROTATE, SIP, HASH_ONE, OR_INSERT, user(12)],  # a helper inside its hashing
                  0x1030: [ROTATE, closure, OR_INSERT, user(12)],        # a helper the closure calls
                  0x1040: [closure, OR_INSERT, user(12)]}                # the closure's own code
        r = self.run_case(chains, {0x1010: 5, 0x1020: 3, 0x1030: 100, 0x1040: 50}, sites=[site(self.F, 12, method="entry")])
        f = r["findings"][self.F + ":12"]
        self.assertEqual((f["samples_line_exact"], f["samples_std_leaf"]), (8, 3))
        self.assertEqual(r["buckets"]["group_samples"], 8)

    def test_range_matches_are_counted_apart_from_exact_ones(self):
        chains = {0x1010: [HB_GET, STD_GET, user(12)], 0x1020: [HB_GET, STD_GET, user(11)]}
        r = self.run_case(chains, {0x1010: 6, 0x1020: 4}, sites=[site(self.F, 12, expr_line=10)])
        f = r["findings"][self.F + ":12"]
        self.assertEqual((f["samples_line_exact"], f["samples_line_range"]), (6, 4))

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
            # 0x5020 has no frames at all: no debug info for that address.
        }
        b = FakeBinary(chains, self.FUNCS, {self.WRITE: []})
        m = hotjoin.Matcher(static_doc(sites=[site(self.F, 12)], unattributed=[call(self.F, 14)],
                                       unresolved=[call(self.F, 16)]), [TREE])
        counts = samples(b, {0x1010: 1, 0x1020: 2, 0x1030: 3, 0x1040: 4, 0x3010: 5, 0x5010: 6, 0x5020: 7})
        counts[("_Rgone", 4, "/bin/bench")] = 8                  # a symbol the binary does not have
        counts[("[unknown]", 0, "/usr/lib/libc.so.6")] = 9       # another DSO
        r = hotjoin.join_case(b, counts, m, "/bin/bench", None)
        # Every sample of the case is in exactly one of these.
        self.assertEqual((r["samples_other_dso"], r["unsymbolised_bench_samples"], r["samples_no_debug"],
                          r["bench_samples_with_frames"]), (9, 8, 7, 21))
        self.assertEqual(r["samples"], 9 + 8 + 7 + 21)
        b = r["buckets"]
        parts = ["attributed_to_sites", "hash_samples_unattributed", "hash_samples_unresolved", "hash_samples_no_site",
                 "hash_samples_outside_tree", "hash_samples_no_line", "hash_samples_shared_callee",
                 "hash_samples_no_caller"]
        self.assertEqual(sum(b[p] for p in parts), b["group_samples"])
        self.assertEqual([b[p] for p in parts], [1, 2, 3, 4, 0, 0, 0, 5])
        self.assertLessEqual(b["group_samples"], r["bench_samples_with_frames"])


class Ranking(unittest.TestCase):
    def case(self, total, **findings):
        out = {"samples": total, "findings": {}}
        for k, v in findings.items():
            c = hotjoin.new_counters()
            if isinstance(v, dict):
                c.update(v)
            else:
                c["samples_line_exact"] = v
            out["findings"][k] = c
        return out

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

    def test_the_three_percent_test_is_on_integers(self):
        hot = lambda n, total: hotjoin.rank([{"c": self.case(total, x=n)}], 3.0)[0]
        self.assertTrue(hot(3, 100)["hot"])
        self.assertTrue(hot(30000, 1000000)["hot"])
        self.assertFalse(hot(29999, 1000000)["hot"])
        # 2.99996% prints as 3.0 and is not hot.
        row = hot(299996, 10000000)
        self.assertEqual(row["per_case"]["c"]["profiles"][0]["share"], 3.0)
        self.assertFalse(row["hot"])
        # The order is exact too: 1/3 of a case ranks above 33.3333%.
        rows = hotjoin.rank([{"c": self.case(3, a=1), "d": self.case(1000000, b=333333)}], 3.0)
        self.assertEqual([r["id"] for r in rows], ["a", "b"])
        self.assertEqual(rows[0]["score"], rows[1]["score"])

    def test_a_finding_hot_only_through_inferred_samples_is_flagged(self):
        direct = hotjoin.rank([{"c": self.case(100, x={"samples_line_exact": 2, "samples_line_range": 1})}], 3.0)[0]
        self.assertTrue(direct["hot"])
        self.assertFalse(direct["hot_depends_on_inference"])
        for key in ("samples_out_of_line", "samples_function"):
            row = hotjoin.rank([{"c": self.case(100, x={"samples_line_exact": 2, key: 1})}], 3.0)[0]
            self.assertTrue(row["hot"], key)
            self.assertTrue(row["hot_depends_on_inference"], key)
        cold = hotjoin.rank([{"c": self.case(100, x={"samples_out_of_line": 1})}], 3.0)[0]
        self.assertFalse(cold["hot_depends_on_inference"])
        # Shared-callee samples never make a finding hot.
        row = hotjoin.rank([{"c": self.case(100, x={"samples_shared_candidate": 50})}], 3.0)[0]
        self.assertFalse(row["hot"])
        p = row["per_case"]["c"]["profiles"][0]
        self.assertEqual((p["share"], p["share_with_shared_callee"]), (0.0, 50.0))
        # There is one share. The library-leaf count is a breakdown of it, never added to it.
        row = hotjoin.rank([{"c": self.case(100, x={"samples_line_exact": 10, "samples_std_leaf": 4})}], 3.0)[0]
        p = row["per_case"]["c"]["profiles"][0]
        self.assertEqual((p["share"], p["samples_std_leaf"]), (10.0, 4))
        self.assertNotIn("share_with_std_leaf", p)


class Script(unittest.TestCase):
    def test_parse_drops_kernel_addresses_splits_offsets_and_counts_what_it_cannot_read(self):
        text = (" ffffffffb0400b90 [unknown] ([unknown])\n"
                "     5d3724436247 _Rsym+0x147 (/w/bin/bench)\n"
                "     5d3724436247 _Rsym+0x147 (/w/bin/bench)\n"
                "\n"
                "     744d6dc00000 [unknown] (/usr/lib/libc.so.6)\n"
                "bench 123 [001] 1.5: cycles:u:\n"
                "     5d3724436000 _Rother (/w/bin/bench)\n")
        with tempfile.NamedTemporaryFile("w", suffix=".script", delete=False) as fh:
            fh.write(text)
        try:
            counts, kernel, unparsed = hotjoin.parse_script(fh.name)
        finally:
            os.unlink(fh.name)
        self.assertEqual((kernel, unparsed), (1, 1))
        self.assertEqual(counts[("_Rsym", 0x147, "/w/bin/bench", 0x5d3724436247)], 2)
        self.assertEqual(counts[("_Rother", 0, "/w/bin/bench", 0x5d3724436000)], 1)
        self.assertEqual(sum(counts.values()), 4)

    def test_direct_calls_and_tail_calls_to_a_function_start(self):
        m = hotjoin.ElfBinary.CALL_RE.match
        hit = m("  218190:      \tcallq\t0x215370 <_RNvXs3_4core4hash3sip5write>")
        self.assertEqual((hit.group(1), hit.group(2)), ("218190", "215370"))
        self.assertEqual(m("   17a2c:\tjmp\t0x179f0 <_RNvMs1_9hashbrown3map6insert>").group(2), "179f0")
        self.assertEqual(m("   17a2c:\tjmpq\t0x179f0 <sym>").group(2), "179f0")
        self.assertEqual(m("   17a2c:\tcall\t0x179f0 <sym>").group(2), "179f0")
        # A jump inside a function, an indirect call and a conditional jump are not call sites.
        self.assertIsNone(m("  218393:\tjmp\t0x2182c1 <_Rlookup+0x1c1>"))
        self.assertIsNone(m("  218336:\tcallq\t*%r8"))
        self.assertIsNone(m("  218336:\tcallq\t*0x2d5e2a(%rip)  # 0x4460f8 <_GLOBAL_OFFSET_TABLE_+0x10>"))
        self.assertIsNone(m("  218340:\tje\t0x215370 <sym>"))


def write_profile(directory, scripts, cases=None, build_id="aa11", bench="/bin/bench", mmap=True):
    os.makedirs(directory, exist_ok=True)
    for slug, text in scripts.items():
        with open(os.path.join(directory, slug + ".script"), "w") as fh:
            fh.write(text)
        if mmap:
            with open(os.path.join(directory, slug + ".mmap"), "w") as fh:
                fh.write("PERF_RECORD_MMAP2 1/1: [0x550000000000(0x9000) @ 0 <%s>]: r-xp %s\n" % (build_id, bench))
    if cases is not None:
        with open(os.path.join(directory, "cases.json"), "w") as fh:
            fh.write(cases if isinstance(cases, str) else json.dumps(cases))


class ProfileChecks(unittest.TestCase):
    """read_profile refuses inputs that cannot be the profile of this binary and tree."""
    F = "app/src/reader.rs"
    FUNCS = {0x1000: ("_Rlookup", 0x1100)}
    GOOD = "     550000001010 _Rlookup+0x10 (/bin/bench)\n" * 10

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="hotjoin-checks-")
        self.binary = FakeBinary({0x1010: [HB_GET, STD_GET, user(12)]}, self.FUNCS)
        self.matcher = hotjoin.Matcher(static_doc(sites=[site(self.F, 12)]), [TREE])

    def tearDown(self):
        import shutil
        shutil.rmtree(self.tmp, ignore_errors=True)

    def read(self, **kw):
        d = os.path.join(self.tmp, "p")
        args = {"scripts": {"one": self.GOOD}, "cases": {"one": "g/one"}}
        args.update(kw)
        write_profile(d, **args)
        return hotjoin.read_profile(d, self.binary, self.matcher, "/bin/bench")

    def refused(self, needle, **kw):
        with self.assertRaises(hotjoin.JoinError) as cm:
            self.read(**kw)
        self.assertIn(needle, str(cm.exception))

    def test_a_good_profile_is_read(self):
        cases, info = self.read()
        self.assertEqual(list(cases), ["g/one"])
        self.assertEqual(cases["g/one"]["findings"][self.F + ":12"]["samples_line_exact"], 10)
        self.assertEqual((cases["g/one"]["lines_unparsed"], info["lines_unparsed"]), (0, 0))

    def test_missing_or_unreadable_cases_json(self):
        self.refused("cases.json", cases=None)
        self.refused("cases.json", cases="{not json")
        self.refused("cases.json", cases={"another": "g/x"})

    def test_build_id_of_the_profile_must_be_the_binarys(self):
        self.refused("build id", build_id="bb22")
        self.refused("mmap", mmap=False)
        # The mapping of another file does not count as the bench binary's.
        self.refused("build id", bench="/bin/other")

    def test_no_sample_under_the_tree(self):
        self.matcher = hotjoin.Matcher(static_doc(sites=[site(self.F, 12)]), ["/some/other/checkout"])
        self.refused("--source-prefix")

    def test_no_sample_with_debug_info(self):
        self.binary = FakeBinary({}, self.FUNCS)
        self.refused("debug info")

    def test_more_than_one_percent_of_unparsed_lines(self):
        junk = "bench 1 [000] 0.1: cycles:u:\n"
        self.refused("not samples", scripts={"one": self.GOOD * 9 + junk * 2})        # 2 of 92
        cases, info = self.read(scripts={"one": self.GOOD * 20 + junk * 2})            # 2 of 202
        self.assertEqual(info["lines_unparsed"], 2)
        self.assertEqual(cases["g/one"]["lines_unparsed"], 2)


class Libc(unittest.TestCase):
    def test_samples_in_the_selected_memcmp_are_recognised(self):
        import ctypes
        libc = None
        with open("/proc/self/maps") as fh:
            for line in fh:
                parts = line.split()
                if len(parts) >= 6 and os.path.basename(parts[-1]).startswith("libc.so") and "x" in parts[1]:
                    libc, base = parts[-1], int(parts[0].split("-")[0], 16) - int(parts[2], 16)
                    break
        self.assertIsNotNone(libc, "the test process maps a libc")
        lib = ctypes.CDLL(libc)
        addr = lambda name: ctypes.cast(getattr(lib, name), ctypes.c_void_p).value - base
        with tempfile.NamedTemporaryFile("w", suffix=".mmap", delete=False) as fh:
            # The profiled process had libc's text at 0x700000000000, file offset 0x28000.
            fh.write("PERF_RECORD_MMAP2 1/1: [0x700000000000(0x189000) @ 0x28000 <abcd>]: r-xp %s\n" % libc)
        try:
            c = hotjoin.LibcCompare(fh.name)
        finally:
            os.unlink(fh.name)
        self.assertTrue(c.available())
        bias = 0x700000000000 - 0x28000
        self.assertTrue(c.is_compare(libc, bias + addr("memcmp")))
        self.assertTrue(c.is_compare(libc, bias + addr("memcmp") + 8))
        self.assertTrue(c.is_compare(libc, bias + addr("bcmp")))
        for other in ("malloc", "strlen", "memcpy"):
            self.assertFalse(c.is_compare(libc, bias + addr(other)), other)
        self.assertFalse(c.is_compare("/usr/lib/other.so", bias + addr("memcmp")))
        self.assertFalse(hotjoin.LibcCompare("/nonexistent.mmap").available())


class Report(unittest.TestCase):
    def doc(self, hot=True, order=("x", "y")):
        def finding(i, name):
            return {"id": name + ".rs:1", "rank": i + 1, "score": 50.0 - i, "hot": hot and i == 0,
                    "sites": [{"map": {"name": "T::" + name}, "method": "get", "function_name": "look_" + name}]}
        return {"findings": [finding(i, n) for i, n in enumerate(order)]}

    def test_expected_first_finding(self):
        import report
        ok, text = report.check_expect(self.doc(), "T::x", "get", "look_x")
        self.assertTrue(ok)
        self.assertIn("shown hot", text)
        self.assertNotIn("trivial", text)
        ok, text = report.check_expect(self.doc(hot=False), "T::x", "get", "look_x")
        self.assertFalse(ok)
        self.assertIn("not shown hot", text)
        self.assertFalse(report.check_expect(self.doc(order=("y", "x")), "T::x", "get", "look_x")[0])
        self.assertFalse(report.check_expect(self.doc(), "T::x", "insert", "look_x")[0])
        self.assertFalse(report.check_expect({"findings": []}, "T::x", "get", "look_x")[0])
        # A single finding with samples is a trivial ranking, and the text says so.
        self.assertIn("trivial", report.check_expect(self.doc(order=("x",)), "T::x", "get", "look_x")[1])

    def test_tables_label_shares_as_lower_bounds(self):
        import report
        c = hotjoin.new_counters()
        c["samples_line_exact"] = 40
        rows = hotjoin.rank([{"c": {"samples": 100, "findings": {"a.rs:1": c}}}], 3.0)
        rows[0]["sites"] = [{"map": {"name": "T::m"}, "method": "get", "function_name": "f", "key_type": "u8"}]
        buckets = dict.fromkeys(hotjoin.BUCKETS + ("group_samples",), 0)
        case = {"buckets": buckets, "libc_compare_samples": 3, "std_leaf_samples": 1, "samples_no_debug": 0,
                "unsymbolised_bench_samples": 0, "lines_unparsed": 0}
        doc = {"name": "w", "threshold_percent": 3.0, "cases": ["c"], "findings": rows,
               "static_tool_version": "t", "profiles": [{"dir": "p", "samples": 100, "cases": {"c": case}}],
               "inputs": {"binary": {"path": "b", "sha256": "0"}, "static": {"path": "s", "sha256": "1"}, "profiles": ["p"]},
               "counts": {"findings_with_samples": 1, "static_findings": 1, "static_sites": 1, "hot_findings": 1}}
        text = report.render(doc, 5)
        self.assertIn("score % (lower bound)", text)
        self.assertIn("shown hot", text)
        self.assertIn("not a bound", text)
        self.assertIn("rank is trivial", text)
        self.assertNotIn("upper bound", text)
        self.assertNotIn("not counted", text)
        self.assertIn("| 1 | `a.rs:1` | `T::m` | get | `u8` | `f` | 40.0000 | yes | 1/1 | no | 40/40 |", text)


WORK = os.environ.get("MSX_WORK", "/home/dev/projects/machsmith/work")
RELEASE = os.path.join(WORK, "target", "r3-detector", "release")
FIXTURE = os.path.join(HERE, "fixture")
SCAN = os.path.join(os.path.dirname(HERE), "scan.sh")


def llvm(tool):
    sysroot = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True, check=True).stdout.strip()
    return os.path.join(sysroot, "lib", "rustlib", "x86_64-unknown-linux-gnu", "bin", tool)


class EndToEnd(unittest.TestCase):
    """A real binary (rustc -O -g -C codegen-units=1), a synthetic profile: one sample per
    instruction of the functions chosen. Nothing is run or recorded."""

    @classmethod
    def setUpClass(cls):
        for tool in ("machsmith-detector", "machsmith-hotsym"):
            if not os.path.exists(os.path.join(RELEASE, tool)):
                raise AssertionError("build the detector package first (see README): missing " + tool)
        cls.tmp = tempfile.mkdtemp(prefix="hotjoin-", dir=os.path.join(WORK, "tmp"))
        # The pinned toolchain mangles with v0 and refuses `legacy` without unstable options, so
        # legacy names are covered by the name tests above only.
        cls.exe = os.path.join(cls.tmp, "hotfix-v0")
        cls.rustc(cls.exe, "-g")
        dis = subprocess.run([llvm("llvm-objdump"), "-d", "--no-show-raw-insn", cls.exe], capture_output=True,
                             text=True, check=True).stdout
        mangled = re.findall(r"^[0-9a-f]+ <(.*)>:$", dis, re.M)
        names = subprocess.run([os.path.join(RELEASE, "machsmith-hotsym"), "demangle"], capture_output=True, text=True,
                               check=True, input="\n".join(mangled) + "\n").stdout.splitlines()
        nice = dict(zip(mangled, names))
        # instructions: (address, mangled symbol, offset, demangled symbol)
        cls.instructions, cur, start = [], None, 0
        for line in dis.splitlines():
            m = re.match(r"^([0-9a-f]+) <(.*)>:$", line)
            if m:
                cur, start = m.group(2), int(m.group(1), 16)
                continue
            m = re.match(r"^\s*([0-9a-f]+):\s", line)
            if m and cur is not None:
                addr = int(m.group(1), 16)
                cls.instructions.append((addr, cur, addr - start, nice.get(cur, cur)))
        cls.binary = hotjoin.ElfBinary(cls.exe, os.path.join(RELEASE, "machsmith-hotsym"))
        cls.chains = cls.binary.frames([i[0] for i in cls.instructions])
        cls.build_id = hotjoin.read_build_id(cls.exe)

    @classmethod
    def rustc(cls, exe, *flags):
        subprocess.run(["rustc", "--edition", "2021", "--crate-name", "hotfix", "-O", "-C", "codegen-units=1",
                        *flags, "-o", exe, os.path.join(FIXTURE, "src", "main.rs")], check=True, cwd=FIXTURE)

    @classmethod
    def tearDownClass(cls):
        import shutil
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def marker(self, word):
        with open(os.path.join(FIXTURE, "src", "main.rs")) as fh:
            hits = [i + 1 for i, l in enumerate(fh) if word in l]
        self.assertEqual(len(hits), 1, word)
        return hits[0]

    def synth_profile(self, name, keep=None, build_id=None, exe=None):
        """Writes <tmp>/<name>/all.{script,mmap} and cases.json: one sample per instruction of the
        fixture's own functions and of every group function (or of those `keep` accepts)."""
        exe = exe or self.exe
        keep = keep or (lambda pretty: "hotfix" in pretty or hotjoin.is_anchor(pretty))
        d = os.path.join(self.tmp, name)
        os.makedirs(d, exist_ok=True)
        lines = [" %16x %s+0x%x (%s)\n" % (0x550000000000 + addr, sym, off, exe)
                 for addr, sym, off, pretty in self.instructions if keep(pretty)]
        with open(os.path.join(d, "all.script"), "w") as fh:
            fh.writelines(lines)
        with open(os.path.join(d, "all.mmap"), "w") as fh:
            fh.write("PERF_RECORD_MMAP2 1/1: [0x550000000000(0x100000) @ 0 <%s>]: r-xp %s\n"
                     % (build_id or self.build_id, exe))
        with open(os.path.join(d, "cases.json"), "w") as fh:
            json.dump({"all": "group/all"}, fh)
        return d, len(lines)

    def run_scan(self, profiles, out, exe=None, tree=FIXTURE):
        exe = exe or self.exe
        cmd = ["bash", SCAN, os.path.relpath(tree, self.tmp), "hot-fixture", os.path.relpath(exe, self.tmp)]
        cmd += [os.path.relpath(p, self.tmp) for p in profiles] + ["--out", out]
        return subprocess.run(cmd, cwd=self.tmp, capture_output=True, text=True)

    def scan(self, profiles, out):
        proc = self.run_scan(profiles, out)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        with open(os.path.join(self.tmp, out, "hot-" + os.path.basename(self.exe) + ".json")) as fh:
            return json.load(fh)

    # -- independent counts, straight from the chains ------------------------------------------

    def source_line(self, frame):
        return frame[2] if frame[1].endswith("/fixture/src/main.rs") else None

    def is_library(self, frame):
        return re.match(r"^/rustc/[0-9a-f]+/library/(core|alloc|std)/", frame[1] or "") is not None

    def caller_of_map_operation(self, chain):
        """Independent of hotjoin.classify_chain: skip library frames at the innermost end, require
        a group frame next, then return the first frame that is not a group frame (or None)."""
        i = 0
        while i < len(chain) and not hotjoin.is_anchor(chain[i][0]) and self.is_library(chain[i]):
            i += 1
        if i == len(chain) or not hotjoin.is_anchor(chain[i][0]):
            return None
        return next((f for f in chain[i:] if not hotjoin.is_anchor(f[0])), None)

    def map_operation_instructions(self, line, closure=None):
        """Instructions of a map operation (group frames, and library helpers directly inside
        them, at the innermost end) whose caller is fixture code at `line` (in a closure, not in
        one, or either)."""
        n = 0
        for addr, _, _, pretty in self.instructions:
            caller = self.caller_of_map_operation(self.chains[addr])
            if caller is None or self.source_line(caller) != line:
                continue
            if closure is None or closure == ("{closure" in caller[0]):
                n += 1
        return n

    def line_samples(self, doc, word):
        ids = {f["id"]: f for f in doc["findings"]}
        fid = "src/main.rs:%d" % self.marker(word)
        self.assertIn(fid, ids, sorted(ids))
        p = ids[fid]["per_case"]["group/all"]["profiles"][0]
        return p["samples_line_exact"] + p["samples_line_range"], ids[fid]

    PARTS = ["attributed_to_sites", "hash_samples_unattributed", "hash_samples_unresolved", "hash_samples_no_site",
             "hash_samples_outside_tree", "hash_samples_no_line", "hash_samples_shared_callee",
             "hash_samples_no_caller"]

    def test_real_binary_synthetic_profile(self):
        prof, n = self.synth_profile("prof")
        doc = self.scan([prof, prof], "out")
        self.assertEqual(doc["cases"], ["group/all"])
        got, lookup = self.line_samples(doc, "LOOKUP-SITE")
        self.assertGreater(got, 0)
        self.assertEqual(got, self.map_operation_instructions(self.marker("LOOKUP-SITE")))
        self.assertEqual(lookup["sites"][0]["method"], "get")
        self.assertEqual(lookup["sites"][0]["map"]["name"], "Index::by_key")
        self.line_samples(doc, "MARK-SITE")
        # Both profiles are the same file: lowest share equals the share.
        p = lookup["per_case"]["group/all"]["profiles"][0]
        self.assertEqual(lookup["per_case"]["group/all"]["min_share"], p["share"])
        case = doc["profiles"][0]["cases"]["group/all"]
        b = case["buckets"]
        self.assertEqual(case["samples"], n)
        self.assertEqual(sum(b[k] for k in self.PARTS), b["group_samples"])
        self.assertGreater(b["attributed_to_sites"], 0)
        # Every sample is accounted for; this binary has debug info for every instruction chosen.
        self.assertEqual(case["samples"], case["samples_other_dso"] + case["unsymbolised_bench_samples"]
                         + case["samples_no_debug"] + case["bench_samples_with_frames"])
        self.assertEqual((case["samples_other_dso"], case["lines_unparsed"]), (0, 0))
        self.assertGreater(case["std_leaf_samples"], 0)

    def test_a_function_without_a_map_has_no_group_sample(self):
        prof, n = self.synth_profile("prof-nomap", keep=lambda pretty: pretty == "hotfix::no_map_here")
        doc = self.scan([prof], "out-nomap")
        case = doc["profiles"][0]["cases"]["group/all"]
        self.assertGreater(n, 5)
        self.assertEqual(case["samples"], n)
        self.assertEqual(case["buckets"]["group_samples"], 0)
        self.assertEqual(doc["findings"], [])

    def test_a_closure_body_inside_a_map_call_is_not_credited_on_one_line_or_two(self):
        # cache.entry(k).or_insert_with(|| heavy(k)): `heavy` is inlined below the map call.
        heavy = [a for a, _, _, _ in self.instructions
                 if self.chains[a] and "hotfix::heavy" in self.chains[a][0][0]
                 and any(hotjoin.is_anchor(f[0]) for f in self.chains[a][1:])]
        self.assertGreater(len(heavy), 0, "the fixture must inline heavy() below a map frame")
        prof, _ = self.synth_profile("prof-cached")
        doc = self.scan([prof], "out-cached")
        for word in ("CACHED-ONE", "CACHED-TWO"):
            got, _ = self.line_samples(doc, word)
            want = self.map_operation_instructions(self.marker(word))
            self.assertGreater(want, 0, word)
            self.assertEqual(got, want, word)

    def test_a_library_helper_called_by_a_closure_inside_a_map_call_is_not_credited(self):
        # c.entry(k).or_insert_with(|| mix(k)) where the closure's body is library calls only.
        line = self.marker("CACHED-STD")
        helper = 0
        for addr, _, _, _ in self.instructions:
            chain = self.chains[addr]
            lead = [f for f in chain if self.is_library(f) and not hotjoin.is_anchor(f[0])]
            if (chain and self.is_library(chain[0]) and not hotjoin.is_anchor(chain[0][0])
                    and self.caller_of_map_operation(chain) is None
                    and any("cached_std::{closure" in f[0] for f in chain)
                    and any(hotjoin.is_anchor(f[0]) for f in chain) and lead):
                helper += 1
        self.assertGreater(helper, 0, "the fixture must inline a library helper into the closure below a map frame")
        prof, _ = self.synth_profile("prof-cached-std")
        doc = self.scan([prof], "out-cached-std")
        got, finding = self.line_samples(doc, "CACHED-STD")
        want = self.map_operation_instructions(line)
        self.assertGreater(want, 0)
        self.assertEqual(got, want)
        # Some of what is credited is library leaf code inside the hashing itself.
        p = finding["per_case"]["group/all"]["profiles"][0]
        self.assertGreater(p["samples_std_leaf"], 0)
        self.assertLessEqual(p["samples_std_leaf"], got)

    def test_a_lookup_in_a_closure_under_collect_or_fold_is_credited_on_one_line_or_two(self):
        prof, _ = self.synth_profile("prof-closures")
        doc = self.scan([prof], "out-closures")
        for word in ("REBUILD-ONE", "REBUILD-TWO", "COUNT-ONE", "COUNT-TWO"):
            line = self.marker(word)
            in_closure = self.map_operation_instructions(line, closure=True)
            self.assertGreater(in_closure, 0, word)
            got, _ = self.line_samples(doc, word)
            # The lookup's own instructions, plus any other map operation the same line makes
            # outside the closure (none when the call is spread over lines).
            self.assertEqual(got, in_closure + self.map_operation_instructions(line, closure=False), word)
            if word.endswith("TWO"):
                self.assertEqual(got, in_closure, word)

    def test_call_sites_are_found_in_a_real_binary(self):
        lookup = next(a for a, _, off, pretty in self.instructions if pretty == "hotfix::lookup" and off == 0)
        sites = self.binary.call_sites(lookup)
        self.assertGreater(len(sites), 0)
        callers = {self.binary.function_start(a) for a in sites}
        main = next(a for a, _, off, pretty in self.instructions if pretty == "hotfix::main" and off == 0)
        self.assertEqual(callers, {main})
        self.assertEqual(self.binary.call_sites(lookup + 1), [])

    def test_scan_is_byte_identical_on_rerun_and_has_no_absolute_paths(self):
        prof, _ = self.synth_profile("prof-det")
        outs = []
        for _ in range(2):
            # The same command twice (the output names its own paths, so the directory is the same).
            self.scan([prof], "det")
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

    # -- inputs the scan refuses ---------------------------------------------------------------

    def refused(self, needle, proc, out):
        self.assertEqual(proc.returncode, 1, proc.stderr)
        self.assertIn(needle, proc.stderr)
        self.assertFalse(os.path.exists(os.path.join(self.tmp, out, "hot-" + os.path.basename(self.exe) + ".json")))

    def test_scan_refuses_a_profile_of_another_build(self):
        prof, _ = self.synth_profile("prof-otherbuild", build_id="00" * 20)
        self.refused("build id", self.run_scan([prof], "out-otherbuild"), "out-otherbuild")

    def test_scan_refuses_a_missing_cases_json(self):
        prof, _ = self.synth_profile("prof-nocases")
        os.unlink(os.path.join(prof, "cases.json"))
        self.refused("cases.json", self.run_scan([prof], "out-nocases"), "out-nocases")

    def test_scan_refuses_a_tree_the_binary_was_not_built_from(self):
        import shutil
        copy = os.path.join(self.tmp, "tree-copy")
        shutil.copytree(FIXTURE, copy)
        prof, _ = self.synth_profile("prof-wrongtree")
        self.refused("--source-prefix", self.run_scan([prof], "out-wrongtree", tree=copy), "out-wrongtree")
        # Naming the checkout the binary was built from makes it the tree again.
        cmd = ["bash", SCAN, os.path.relpath(copy, self.tmp), "hot-fixture", os.path.relpath(self.exe, self.tmp),
               os.path.relpath(prof, self.tmp), "--out", "out-prefix", "--source-prefix", FIXTURE]
        self.assertEqual(subprocess.run(cmd, cwd=self.tmp, capture_output=True, text=True).returncode, 0)

    def test_symboliser_reports_missing_and_split_debug_info(self):
        hotsym = os.path.join(RELEASE, "machsmith-hotsym")
        lookup = next(a for a, _, off, pretty in self.instructions if pretty == "hotfix::lookup" and off == 0)
        for name, flags, needle in (("nodebug", ["-C", "strip=debuginfo"], "no debug info"),
                                    ("split", ["-g", "-C", "split-debuginfo=unpacked"], "split DWARF")):
            exe = os.path.join(self.tmp, "hotfix-" + name)
            self.rustc(exe, *flags)
            sym = subprocess.run([llvm("llvm-nm"), "--no-demangle", exe], capture_output=True, text=True, check=True)
            addr = next(l.split()[0] for l in sym.stdout.splitlines() if l.endswith("6hotfix6lookup"))
            proc = subprocess.run([hotsym, "frames", exe], input=addr + "\n", capture_output=True, text=True)
            self.assertEqual(proc.returncode, 1, name)
            self.assertIn(needle, proc.stderr, name)
        # The same address in the binary with debug info resolves.
        proc = subprocess.run([hotsym, "frames", self.exe], input="%x\n" % lookup, capture_output=True, text=True)
        self.assertEqual(proc.returncode, 0)
        self.assertIn("F hotfix::lookup\t", proc.stdout)


if __name__ == "__main__":
    unittest.main()
