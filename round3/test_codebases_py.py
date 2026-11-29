"""Round 3: the Python tools take the codebase and commit from the binary's build manifest and
per-codebase settings from codebases.json. Run: cd round3 && python3 -m unittest"""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import attribute  # noqa: E402
import callers  # noqa: E402
import profile_record  # noqa: E402

R2_COMMIT = "7f9abe3663254724439dbe71aff77bb93faa1c2d"
ARROW = "f90e061326bd821a7af09281d9e92de6f3b603d9"
ENV = {"MSX_LLVM_BIN": "/x", "R3_PERF": "/y"}


def write(path, obj):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as fh:
        if isinstance(obj, str):
            fh.write(obj)
        else:
            json.dump(obj, fh)
    return path


def fake_binary(d, codebase="arrow-rs", commit=ARROW, manifest=True, **extra):
    b = write(os.path.join(d, "bins", "bench"), "not an ELF\n")
    if manifest:
        write(b + ".meta.json", dict({"codebase": codebase, "commit": commit, "bench": "metadata"}, **extra))
    return b


class NoHardCodedCommit(unittest.TestCase):
    def test_round_2_commit_is_gone(self):
        for name in ("attribute.py", "callers.py", "profile_record.py"):
            with open(os.path.join(HERE, name)) as fh:
                text = fh.read()
            self.assertNotIn("7f9abe", text, name)
            self.assertNotIn("CQLITE_COMMIT", text, name)
            self.assertNotIn('"cqlite_commit"', text, name)
        self.assertFalse(hasattr(attribute, "CQLITE_COMMIT"))


class BuildIdentity(unittest.TestCase):
    def test_reads_codebase_and_commit_from_the_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            b = fake_binary(d)
            self.assertEqual(attribute.build_identity(b), {"codebase": "arrow-rs", "commit": ARROW, "bench": "metadata"})
            b = fake_binary(d, "cqlite", R2_COMMIT)
            self.assertEqual(attribute.build_identity(b), {"codebase": "cqlite", "commit": R2_COMMIT, "bench": "metadata"})

    def test_refuses_a_missing_or_incomplete_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaisesRegex(attribute.ManifestError, "meta.json"):
                attribute.build_identity(fake_binary(d, manifest=False))
            with self.assertRaisesRegex(attribute.ManifestError, "40-hex commit"):
                attribute.build_identity(fake_binary(d, commit="f90e0613"))
            with self.assertRaisesRegex(attribute.ManifestError, "codebase"):
                attribute.build_identity(fake_binary(d, codebase=None))
            # round 2's manifest key is not a commit
            b = fake_binary(d, manifest=False)
            write(b + ".meta.json", {"codebase": "cqlite", "cqlite_commit": R2_COMMIT})
            with self.assertRaisesRegex(attribute.ManifestError, "40-hex commit"):
                attribute.build_identity(b)


class CodebaseConfig(unittest.TestCase):
    def test_real_file(self):
        self.assertEqual(attribute.codebase_config("cqlite")["source_marker"], "/cqlite-core/")
        self.assertEqual(attribute.codebase_config("arrow-rs")["package"], "parquet")
        self.assertTrue(attribute.codebase_config("arrow-rs")["source_marker"].startswith("/"))
        with self.assertRaisesRegex(attribute.ManifestError, "unknown codebase scylla"):
            attribute.codebase_config("scylla")

    def test_file_named_by_env(self):
        with tempfile.TemporaryDirectory() as d:
            p = write(os.path.join(d, "c.json"), {"x": {"source_marker": "/xsrc/"}})
            with mock.patch.dict(os.environ, {"R3_CODEBASES": p}):
                self.assertEqual(attribute.codebase_config("x")["source_marker"], "/xsrc/")


class AttributeMain(unittest.TestCase):
    """main() with the symboliser stubbed out: what it stamps comes from the manifest."""

    def run_main(self, d, binary):
        prof = os.path.join(d, "prof")
        write(os.path.join(prof, "c1.script"), "")
        out = os.path.join(d, "out.json")
        counts = {b: 0 for b in attribute.BUCKETS}
        counts["other"] = 4
        with mock.patch.dict(os.environ, ENV), \
                mock.patch.object(attribute, "Context", lambda b: None), \
                mock.patch.object(attribute, "process_script", lambda ctx, s, cg: (4, counts, {}, [], [])):
            rc = attribute.main(["attribute.py", prof, binary, out])
        return rc, out

    def test_stamps_manifest_codebase_and_commit(self):
        with tempfile.TemporaryDirectory() as d:
            rc, out = self.run_main(d, fake_binary(d))
            self.assertEqual(rc, 0)
            with open(out) as fh:
                r = json.load(fh)
            self.assertEqual((r["codebase"], r["commit"]), ("arrow-rs", ARROW))
            self.assertNotIn("cqlite_commit", r)
            self.assertEqual(r["samples"], 4)

    def test_no_manifest_no_output(self):
        with tempfile.TemporaryDirectory() as d:
            rc, out = self.run_main(d, fake_binary(d, manifest=False))
            self.assertEqual(rc, 2)
            self.assertFalse(os.path.exists(out))


class CaseFilter(unittest.TestCase):
    """D3-17: a profile is of the workload's filtered cases, and says so."""
    WRITER = "/default$"

    def prof(self, d, host=None, cases=None):
        prof = os.path.join(d, "prof")
        write(os.path.join(prof, "c1.script"), "")
        if host is not None:
            write(os.path.join(prof, "host.json"), host)
        if cases is not None:
            write(os.path.join(prof, "cases.json"), cases)
        return prof

    def test_real_filters(self):
        self.assertEqual(attribute.config_filter("arrow-rs", "arrow_writer"), self.WRITER)
        self.assertTrue(attribute.config_filter("arrow-rs", "arrow_reader").startswith("^arrow_array_reader/("))
        self.assertIsNone(attribute.config_filter("arrow-rs", "metadata"))
        self.assertIsNone(attribute.config_filter("cqlite", "read"))

    def test_profile_filter_must_be_the_configured_one(self):
        ident = {"codebase": "arrow-rs", "commit": ARROW, "bench": "arrow_writer"}
        with tempfile.TemporaryDirectory() as d:
            good = self.prof(d, {"case_filter": self.WRITER}, {"c1": "bool/default"})
            self.assertEqual(attribute.profile_filter(good, ident), self.WRITER)
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaisesRegex(attribute.ManifestError, "case filter"):
                attribute.profile_filter(self.prof(d, {"case_filter": None}, {"c1": "bool/default"}), ident)
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaisesRegex(attribute.ManifestError, "case filter"):
                attribute.profile_filter(self.prof(d, {"case_filter": "/zstd$"}, {"c1": "bool/zstd"}), ident)
        with tempfile.TemporaryDirectory() as d:  # no host.json: nothing says what was profiled
            with self.assertRaisesRegex(attribute.ManifestError, "case filter"):
                attribute.profile_filter(self.prof(d), ident)
        with tempfile.TemporaryDirectory() as d:  # a profiled case outside the filter
            with self.assertRaisesRegex(attribute.ManifestError, "bool/zstd"):
                attribute.profile_filter(self.prof(d, {"case_filter": self.WRITER}, {"c1": "bool/default", "c2": "bool/zstd"}), ident)
        # an unfiltered workload: a profile taken under some filter is not that workload's
        meta = {"codebase": "arrow-rs", "commit": ARROW, "bench": "metadata"}
        with tempfile.TemporaryDirectory() as d:
            self.assertIsNone(attribute.profile_filter(self.prof(d, {"case_filter": None}), meta))
            self.assertIsNone(attribute.profile_filter(os.path.join(d, "no-host"), meta))
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaisesRegex(attribute.ManifestError, "case filter"):
                attribute.profile_filter(self.prof(d, {"case_filter": "^x"}), meta)

    def test_parenthesised_ids_match_the_reader_filter(self):
        ident = {"codebase": "arrow-rs", "commit": ARROW, "bench": "arrow_reader"}
        f = attribute.config_filter("arrow-rs", "arrow_reader")
        with tempfile.TemporaryDirectory() as d:
            p = self.prof(d, {"case_filter": f}, {"c1": "arrow_array_reader/FixedLenByteArray(2)/plain encoded, mandatory, no NULLs"})
            self.assertEqual(attribute.profile_filter(p, ident), f)
        with tempfile.TemporaryDirectory() as d:
            p = self.prof(d, {"case_filter": f}, {"c1": "arrow_array_reader/FixedLenByteArray(16)/plain encoded, mandatory, no NULLs"})
            with self.assertRaisesRegex(attribute.ManifestError, "FixedLenByteArray"):
                attribute.profile_filter(p, ident)

    def test_attribute_main_records_the_filter(self):
        with tempfile.TemporaryDirectory() as d:
            b = write(os.path.join(d, "bins", "bench"), "x")
            write(b + ".meta.json", {"codebase": "arrow-rs", "commit": ARROW, "bench": "arrow_writer"})
            prof = self.prof(d, {"case_filter": self.WRITER}, {"c1": "bool/default"})
            out = os.path.join(d, "out.json")
            counts = {k: 0 for k in attribute.BUCKETS}
            with mock.patch.dict(os.environ, ENV), mock.patch.object(attribute, "Context", lambda b: None), \
                    mock.patch.object(attribute, "process_script", lambda ctx, s, cg: (4, counts, {}, [], [])):
                self.assertEqual(attribute.main(["attribute.py", prof, b, out]), 0)
                with open(out) as fh:
                    self.assertEqual(json.load(fh)["case_filter"], self.WRITER)
                os.unlink(out)
                write(os.path.join(prof, "host.json"), {"case_filter": None})
                self.assertEqual(attribute.main(["attribute.py", prof, b, out]), 2)
                self.assertFalse(os.path.exists(out))


class CallersPerCodebase(unittest.TestCase):
    def test_source_marker_is_a_parameter(self):
        src = "/w/arrow-rs-r3-wt/abc/parquet/src/file/metadata/reader.rs:120 (discriminator 3)"
        self.assertEqual(callers.short_source(src, "/parquet/"), "parquet/src/file/metadata/reader.rs:120")
        # the CQLite marker does not cut an arrow-rs path
        self.assertEqual(callers.short_source(src, "/cqlite-core/"), src.replace(" (discriminator 3)", ""))
        self.assertEqual(callers.short_source("/s/cqlite-core/src/a.rs:10", "/cqlite-core/"), "cqlite-core/src/a.rs:10")
        # std and registry paths are cut for every codebase
        self.assertEqual(callers.short_source("/rustc/x/library/alloc/src/vec.rs:1", "/parquet/"), "library/alloc/src/vec.rs:1")
        self.assertEqual(callers.short_source("/h/.cargo/registry/src/index.crates.io-1/bytes-1.0/src/b.rs:7", "/parquet/"),
                         "bytes-1.0/src/b.rs:7")

    def run_main(self, d, binary):
        prof = os.path.join(d, "prof-br")
        write(os.path.join(prof, "c1.script"), "")
        out = os.path.join(d, "out.json")
        seen = {}

        def fake_process(actx, script, case, delta, plt):
            seen["marker"] = callers.SOURCE_MARKER
            site = callers.format_site("parquet::file::reader::read", "/w/x/parquet/src/file/reader.rs:9")
            return [(case, "allocator", True, site)]

        old = callers.SOURCE_MARKER
        try:
            with mock.patch.dict(os.environ, ENV), \
                    mock.patch.object(attribute, "Context", lambda b: None), \
                    mock.patch.object(callers, "exec_segment_delta", lambda b: 0), \
                    mock.patch.object(callers, "plt_ranges", lambda b: []), \
                    mock.patch.object(callers, "process_script", fake_process):
                rc = callers.main(["callers.py", prof, binary, out])
        finally:
            callers.SOURCE_MARKER = old
        return rc, out, seen

    def test_main_takes_marker_and_commit_from_the_binary(self):
        with tempfile.TemporaryDirectory() as d:
            rc, out, seen = self.run_main(d, fake_binary(d))
            self.assertEqual(rc, 0)
            self.assertEqual(seen["marker"], attribute.codebase_config("arrow-rs")["source_marker"])
            with open(out) as fh:
                r = json.load(fh)
            self.assertEqual((r["codebase"], r["commit"], r["branch"]), ("arrow-rs", ARROW, True))
            self.assertNotIn("cqlite_commit", r)
            self.assertEqual(r["sites"]["allocator"][0]["site"], "parquet::file::reader::read (parquet/src/file/reader.rs:9)")

    def test_main_refuses_without_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            rc, out, _ = self.run_main(d, fake_binary(d, manifest=False))
            self.assertEqual(rc, 2)
            self.assertFalse(os.path.exists(out))


class ProfileRecord(unittest.TestCase):
    def tree(self, d, codebase="arrow-rs", tag="A", commit=ARROW, branch=False):
        """A fake machsmith root with one profiled workload; returns the root."""
        binary = write(os.path.join(d, "work", "r3-bins", codebase, "abc", "metadata"), "bin\n")
        sha = profile_record.sha256(binary)
        res = os.path.join(d, "round3", "results", "profile", codebase)
        write(os.path.join(res, "binaries.json"),
              {"metadata": {"path": os.path.relpath(binary, d), "sha256": sha, "commit": commit}})
        write(os.path.join(d, "work", "r3-profile", codebase, tag, "metadata", "host.json"),
              {"bin": binary, "codebase": codebase, "branch": branch, "core": 3})
        attr = {"samples": 10, "case_samples": {"c": 10}, "bucket_samples": {"allocator": 1}, "brstack_empty_pct": 0.0}
        write(os.path.join(res, tag, "metadata.json"), attr)
        return d

    def test_paths_and_body_are_per_codebase(self):
        with tempfile.TemporaryDirectory() as d:
            root = self.tree(d)
            self.assertEqual(profile_record.profile_dir(root, "arrow-rs", "A"),
                             os.path.join(root, "work", "r3-profile", "arrow-rs", "A"))
            self.assertEqual(profile_record.results_dir(root, "arrow-rs"),
                             os.path.join(root, "round3", "results", "profile", "arrow-rs"))
            body = profile_record.build_body(root, "arrow-rs", "A", [])
            self.assertEqual((body["codebase"], body["tag"], body["commit"]), ("arrow-rs", "A", ARROW))
            self.assertNotIn("cqlite_commit", body)
            w = body["workloads"]["metadata"]
            self.assertEqual(w["results"], "round3/results/profile/arrow-rs/A/metadata.json")
            self.assertEqual(w["dir"], "work/r3-profile/arrow-rs/A/metadata")
            self.assertEqual(w["case_samples"], {"c": 10})

    def test_notes_name_the_codebase_and_cite_round_3(self):
        for cb in ("cqlite", "arrow-rs"):
            for tag in ("A", "B", "C", "A-br", "B-br", "C-br"):
                note = profile_record.note(cb, tag)
                self.assertIn(cb, note, tag)
                self.assertNotRegex(note, r"\bR\d+\b", "round 2 rulings do not describe a round 3 profile")
        self.assertIn("flat profile A", profile_record.note("cqlite", "A"))
        self.assertIn("branch-stack", profile_record.note("arrow-rs", "B-br"))
        self.assertNotEqual(profile_record.note("cqlite", "A"), profile_record.note("arrow-rs", "A"))
        self.assertEqual(profile_record.note("cqlite", "scratch"), "")

    def test_refuses_another_codebases_profile(self):
        with tempfile.TemporaryDirectory() as d:
            root = self.tree(d)
            host = os.path.join(root, "work", "r3-profile", "arrow-rs", "A", "metadata", "host.json")
            with open(host) as fh:
                h = json.load(fh)
            h["codebase"] = "cqlite"
            write(host, h)
            with self.assertRaisesRegex(SystemExit, "codebase"):
                profile_record.build_body(root, "arrow-rs", "A", ["metadata"])

    def test_refuses_a_test_mode_profile(self):
        with tempfile.TemporaryDirectory() as d:
            root = self.tree(d)
            host = os.path.join(root, "work", "r3-profile", "arrow-rs", "A", "metadata", "host.json")
            with open(host) as fh:
                h = json.load(fh)
            h["test_mode"] = True
            write(host, h)
            with self.assertRaisesRegex(SystemExit, "test_mode"):
                profile_record.build_body(root, "arrow-rs", "A", ["metadata"])
            h["test_mode"] = False
            write(host, h)
            self.assertEqual(profile_record.build_body(root, "arrow-rs", "A", ["metadata"])["codebase"], "arrow-rs")

    def test_records_and_checks_the_case_filter(self):
        with tempfile.TemporaryDirectory() as d:
            root = self.tree(d)
            body = profile_record.build_body(root, "arrow-rs", "A", ["metadata"])
            self.assertIn("case_filter", body["workloads"]["metadata"])
            self.assertIsNone(body["workloads"]["metadata"]["case_filter"])
            host = os.path.join(root, "work", "r3-profile", "arrow-rs", "A", "metadata", "host.json")
            with open(host) as fh:
                h = json.load(fh)
            h["case_filter"] = "^something"
            write(host, h)
            with self.assertRaisesRegex(SystemExit, "case filter"):
                profile_record.build_body(root, "arrow-rs", "A", ["metadata"])

    def test_refuses_a_short_profile(self):
        with tempfile.TemporaryDirectory() as d:
            root = self.tree(d)
            host = os.path.join(root, "work", "r3-profile", "arrow-rs", "A", "metadata", "host.json")
            with open(host) as fh:
                h = json.load(fh)
            h["short"] = True
            write(host, h)
            with self.assertRaisesRegex(SystemExit, "R3_PROFILE_SHORT"):
                profile_record.build_body(root, "arrow-rs", "A", ["metadata"])

    def test_refuses_changed_binary(self):
        with tempfile.TemporaryDirectory() as d:
            root = self.tree(d)
            write(os.path.join(root, "work", "r3-bins", "arrow-rs", "abc", "metadata"), "other\n")
            with self.assertRaisesRegex(SystemExit, "sha256"):
                profile_record.build_body(root, "arrow-rs", "A", ["metadata"])

    def test_cli_takes_the_codebase_first(self):
        p = subprocess.run([sys.executable, os.path.join(HERE, "profile_record.py"), "A", "/nonexistent/out.json"],
                           env=dict(os.environ, **ENV), capture_output=True, text=True)
        self.assertNotEqual(p.returncode, 0)
        self.assertIn("profile_record.py <codebase> <tag> <out.json>", p.stderr + p.stdout)


if __name__ == "__main__":
    unittest.main()
