#!/usr/bin/env python3
"""Tests for check_citations.py. Run: python3 round3/test_check_citations.py"""
import json
import os
import subprocess
import sys
import tempfile
import unittest

TOOL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "check_citations.py")

LEDGER = [
    {"id": "R3-000001", "kind": "confirm", "T": 0.0832409, "verdicts": {"targets": {"interval": {"point": 0.44187, "lo": 0.43712, "hi": 0.44580}}}},
    {"id": "R3-000002", "kind": "tests", "tests_passed": 10},
    {"id": "R3-000003", "kind": "probe", "status": "OK", "target_interval": {"point": 0.97012}},
    {"id": "R3-000004", "kind": "screen", "status": "OK", "provisional": True, "T": 0.05},
    {"id": "R3-000005", "kind": "confirm", "status": "NOISE_GATE_FAILED"},
    {"id": "R3-000006", "kind": "confirm", "status": "OK", "test_mode": True, "T": 0.05},
    {"id": "R3-000007", "kind": "confirm", "status": "OK", "protocol_deviation": True, "T": 0.05},
    {"id": "R3-000008", "kind": "confirm", "status": "OK", "protocol_deviation": False, "T": 0.0612},
]

# The round 2 ledger (frozen). Its last line carries a round 3 id, which must not make that id citable.
LEDGER_R2 = [
    {"id": "R2-000042", "kind": "confirm", "T": 0.0881, "verdicts": {"targets": {"interval": {"point": 0.93164, "lo": 0.90011, "hi": 0.96412}}}},
    {"id": "R3-000077", "kind": "tests"},
]

TABLE = """# w

Cites R3-000002 in prose.

<!-- verdict-table -->

| rule | ratio | interval | T | record |
|---|---|---|---|---|
| a | %s | 0.4371 to 0.4458 | 0.0832 | R3-000001 |
"""


class CheckCitations(unittest.TestCase):
    def run_tool(self, writeup, rule="See R3-000002.\n"):
        with tempfile.TemporaryDirectory() as d:
            ledger = os.path.join(d, "ledger.jsonl")
            ledger_r2 = os.path.join(d, "ledger-r2.jsonl")
            for path, recs in ((ledger, LEDGER), (ledger_r2, LEDGER_R2)):
                with open(path, "w") as f:
                    for rec in recs:
                        f.write(json.dumps(rec) + "\n")
            w = os.path.join(d, "w.md")
            with open(w, "w") as f:
                f.write(writeup)
            rules = os.path.join(d, "rules", "proposals")
            os.makedirs(rules)
            with open(os.path.join(rules, "r.md"), "w") as f:
                f.write(rule)
            p = subprocess.run([sys.executable, TOOL, "--ledger", ledger, "--ledger-r2", ledger_r2, "--writeup", w,
                                "--rules", os.path.join(d, "rules")],
                               capture_output=True, text=True)
            return p.returncode, p.stdout

    def test_ok(self):
        self.assertEqual(self.run_tool(TABLE % "0.4419"), (0, "OK\n"))

    def test_wrong_ratio(self):
        code, out = self.run_tool(TABLE % "0.4420")
        self.assertEqual(code, 1)
        self.assertIn("0.4420 is not in R3-000001", out)

    def test_unknown_id_in_writeup(self):
        code, out = self.run_tool(TABLE % "0.4419" + "\nAlso R3-000099.\n")
        self.assertEqual(code, 1)
        self.assertIn("R3-000099 is not in the round 3 ledger", out)

    def test_unknown_id_in_rule(self):
        code, out = self.run_tool(TABLE % "0.4419", rule="R3-000098\n")
        self.assertEqual(code, 1)
        self.assertIn("R3-000098", out)

    def test_row_without_id(self):
        code, out = self.run_tool((TABLE % "0.4419").replace("R3-000001 |", "none |"))
        self.assertEqual(code, 1)
        self.assertIn("cites no ledger id", out)

    # ---- two ledgers: R2- ids are checked in round 2's, R3- ids in round 3's ----

    def row(self, cells):
        return (TABLE % "0.4419") + "| %s |\n" % " | ".join(cells)

    def test_r2_id_in_prose_and_rule(self):
        code, out = self.run_tool(TABLE % "0.4419" + "\nRound 2 measured R2-000042.\n", rule="See R2-000042 and R3-000002.\n")
        self.assertEqual((code, out), (0, "OK\n"))

    def test_unknown_r2_id(self):
        code, out = self.run_tool(TABLE % "0.4419" + "\nAlso R2-000099.\n")
        self.assertEqual(code, 1)
        self.assertIn("R2-000099 is not in the round 2 ledger", out)

    def test_unknown_r2_id_in_rule(self):
        code, out = self.run_tool(TABLE % "0.4419", rule="R2-000098\n")
        self.assertEqual(code, 1)
        self.assertIn("R2-000098 is not in the round 2 ledger", out)

    def test_id_is_looked_up_in_its_own_ledger_only(self):
        # R3-000077 exists only in the round 2 file, R2-000042 only there too: neither crosses over
        code, out = self.run_tool(TABLE % "0.4419" + "\nR3-000077\n")
        self.assertEqual(code, 1)
        self.assertIn("R3-000077 is not in the round 3 ledger", out)

    def test_verdict_row_citing_both_rounds_fails(self):
        code, out = self.run_tool(self.row(["h6", "0.4419", "0.9316", "0.0832", "R3-000001 beside R2-000042"]))
        self.assertEqual(code, 1)
        self.assertIn("cites both a round 2 and a round 3 ledger id", out)
        self.assertIn("R2-000042", out)
        self.assertIn("R3-000001", out)

    def test_verdict_row_citing_only_round_2_is_checked_against_it(self):
        ok = (TABLE % "0.4419") + ("\n<!-- verdict-table -->\n\n| rule | ratio | interval | T | record |\n|---|---|---|---|---|\n"
                                    "| h6 in round 2 | 0.9316 | 0.9001 to 0.9641 | 0.0881 | R2-000042 |\n")
        self.assertEqual(self.run_tool(ok), (0, "OK\n"))
        code, out = self.run_tool(ok.replace("0.9316", "0.9317"))
        self.assertEqual(code, 1)
        self.assertIn("0.9317 is not in R2-000042", out)

    def test_both_rounds_outside_a_verdict_table_is_allowed(self):
        text = TABLE % "0.4419" + "\nR3-000001 is reported beside R2-000042, never combined with it.\n"
        self.assertEqual(self.run_tool(text), (0, "OK\n"))

    # ---- review fixes: the mixed-round rule is per table; some records are never a verdict ----

    def test_verdict_table_with_rows_from_both_rounds_fails(self):
        text = self.row(["h6 in round 2", "0.9316", "-", "0.0881", "R2-000042"])
        code, out = self.run_tool(text)
        self.assertEqual(code, 1)
        self.assertIn("verdict table cites both round 2 and round 3 ledger ids", out)
        # two tables, one per round, are fine
        two = (TABLE % "0.4419") + "\n<!-- verdict-table -->\n\n| rule | ratio | record |\n|---|---|---|\n| h6 | 0.9316 | R2-000042 |\n"
        self.assertEqual(self.run_tool(two), (0, "OK\n"))

    def test_verdict_row_may_not_cite_a_non_result(self):
        for rid, why in (("R3-000003", "kind probe"), ("R3-000004", "kind screen"),
                         ("R3-000005", "status NOISE_GATE_FAILED"), ("R3-000006", "test_mode"),
                         ("R3-000007", "protocol_deviation")):
            code, out = self.run_tool(self.row(["x", "-", "-", "-", rid]))
            self.assertEqual(code, 1, rid)
            self.assertIn("%s cannot back a verdict-table row: %s" % (rid, why), out)
        # a clean confirmation, and a record with no status at all (a tests record), may be cited
        self.assertEqual(self.run_tool(self.row(["y", "-", "-", "0.0612", "R3-000008 R3-000002"])), (0, "OK\n"))
        # outside a verdict table a probe or screen may be mentioned
        self.assertEqual(self.run_tool(TABLE % "0.4419" + "\nThe probe was R3-000003, the screen R3-000004.\n"), (0, "OK\n"))

    def test_round_2_write_up_still_passes(self):
        """The frozen round 2 write-up against the frozen round 2 ledger: no new failure."""
        root = os.path.dirname(os.path.dirname(TOOL))
        doc = os.path.join(root, "docs", "results", "2026-11-round-2-cqlite-hotspots.md")
        with tempfile.TemporaryDirectory() as d:
            empty = os.path.join(d, "empty.jsonl")
            open(empty, "w").close()
            os.makedirs(os.path.join(d, "rules"))
            p = subprocess.run([sys.executable, TOOL, "--ledger", empty, "--writeup", doc, "--rules", os.path.join(d, "rules")],
                               capture_output=True, text=True)
        self.assertEqual((p.returncode, p.stdout), (0, "OK\n"))

    def test_default_ledgers(self):
        sys.path.insert(0, os.path.dirname(TOOL))
        import check_citations
        root = os.path.dirname(os.path.dirname(TOOL))
        self.assertEqual(check_citations.DEFAULT_LEDGER, os.path.join(root, "round3", "results", "ledger.jsonl"))
        self.assertEqual(check_citations.DEFAULT_LEDGER_R2, os.path.join(root, "round2", "results", "ledger.jsonl"))
        self.assertTrue(os.path.isfile(check_citations.DEFAULT_LEDGER_R2))

    def test_no_verdict_table(self):
        code, out = self.run_tool("# w\n\nR3-000001\n")
        self.assertEqual(code, 1)
        self.assertIn("no verdict table", out)


if __name__ == "__main__":
    unittest.main()
