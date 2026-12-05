#!/usr/bin/env python3
"""Traceability check for the round 3 write-up and rule entries.

usage: check_citations.py [--ledger L] [--ledger-r2 L2] [--writeup W] [--rules DIR] [--referee-sha F]

Defaults: round3/results/ledger.jsonl, round2/results/ledger.jsonl, DEFAULT_WRITEUP (the round 3
write-up, which does not exist yet; its final name is docs/results/2026-12-round-3-<slug>.md) and
docs/rules.

1. Every `R3-NNNNNN` in the write-up and in every `*.md` under the rules directory must be the id of
   a record of the round 3 ledger, and every `R2-NNNNNN` the id of a record of the round 2 ledger.
   An id is looked up in its own round's ledger only.
2. In the write-up, a table that follows a `<!-- verdict-table -->` line is a verdict table. Each of
   its data rows must cite at least one ledger id, and every number in the row printed with three or
   more decimals must equal, rounded to the printed precision, some number in one of the records the
   row cites.
3. A verdict table may not cite both round 2 and round 3 ids, in one row or across its rows: the two
   rounds' numbers are never put in one comparison (round 3 plan, "Reporting").
4. A verdict-table row may not cite a record that is not a result: kind `probe` or `screen`, a
   `status` other than `OK` (a record without a status, such as a tests record, is accepted),
   `test_mode` true or `protocol_deviation` true.
5. Once round3/results/referee.sha256 exists (the pinned referee's sha256, first field of its first
   line; written when the referee is built), every cited round 3 record of a measurement kind
   (null, calibration, screen, confirm, crosscheck, proposal, probe) must carry that sha256 in
   `referee.sha256`: a number from another build of the referee is not a round 3 number.

Prints `OK` and exits 0, or prints each problem and exits 1. Standard library only.
"""
import argparse
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
ID_RX = re.compile(r"R[23]-\d{6}")
ROUND_OF = {"R2": "round 2", "R3": "round 3"}
NUM_RX = re.compile(r"(?<![\w.-])\d+\.\d{3,}(?![\w]|\.\d)")
MARKER = "<!-- verdict-table -->"
DEFAULT_LEDGER = os.path.join(HERE, "results", "ledger.jsonl")
DEFAULT_REFEREE_SHA = os.path.join(HERE, "results", "referee.sha256")
MEASUREMENT_KINDS = ("null", "calibration", "screen", "confirm", "crosscheck", "proposal", "probe")
SHA_RX = re.compile(r"^[0-9a-f]{64}$")
DEFAULT_LEDGER_R2 = os.path.join(ROOT, "round2", "results", "ledger.jsonl")
# Placeholder until the write-up has its slug: pass --writeup, or update this when it is named.
DEFAULT_WRITEUP = os.path.join(ROOT, "docs", "results", "2026-12-round-3-rules-that-generalise.md")


def load_ledger(path, prefix):
    """Records of one ledger by id; only ids of that ledger's own round (`prefix`) are kept."""
    records = {}
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            line = line.strip()
            if not line:
                continue
            rec = json.loads(line)
            rid = rec.get("id")
            if rid in records:
                raise SystemExit(f"{path}:{n}: duplicate id {rid}")
            if isinstance(rid, str) and rid.startswith(prefix + "-"):
                records[rid] = rec
    return records


def floats_in(obj, out):
    if isinstance(obj, bool):
        return
    if isinstance(obj, (int, float)):
        out.append(float(obj))
    elif isinstance(obj, dict):
        for v in obj.values():
            floats_in(v, out)
    elif isinstance(obj, list):
        for v in obj:
            floats_in(v, out)


def matches(printed, values):
    decimals = len(printed.split(".")[1])
    return any(f"{v:.{decimals}f}" == printed for v in values)


def is_separator(row):
    return bool(re.fullmatch(r"[\s|:-]+", row))


def pinned_referee(path, problems):
    """The pinned referee's sha256 from `path`, None when the file does not exist yet."""
    if not os.path.exists(path):
        return None
    with open(path, encoding="utf-8") as f:
        fields = [line.split()[0] for line in f if line.strip() and not line.startswith("#")]
    if not fields or not SHA_RX.match(fields[0]):
        problems.append(f"{path}: holds no sha256")
        return None
    return fields[0]


def check_ids(path, text, records, problems, referee=None):
    for n, line in enumerate(text.splitlines(), 1):
        for rid in ID_RX.findall(line):
            if rid not in records:
                problems.append(f"{path}:{n}: {rid} is not in the {ROUND_OF[rid[:2]]} ledger")
                continue
            rec = records[rid]
            if referee and rid.startswith("R3-") and rec.get("kind") in MEASUREMENT_KINDS:
                got = (rec.get("referee") or {}).get("sha256")
                if got != referee:
                    problems.append(f"{path}:{n}: {rid} was not written by the pinned referee "
                                    f"(record: {got}, pinned: {referee})")


def not_a_result(rec):
    """Why `rec` cannot back a verdict-table row, or None."""
    if rec.get("kind") in ("probe", "screen"):
        return "kind %s" % rec["kind"]
    if "status" in rec and rec["status"] != "OK":
        return "status %s" % rec["status"]
    for flag in ("test_mode", "protocol_deviation"):
        if rec.get(flag) is True:
            return flag
    return None


def check_verdict_tables(path, text, records, problems):
    lines = text.splitlines()
    tables = 0
    i = 0
    while i < len(lines):
        if lines[i].strip() != MARKER:
            i += 1
            continue
        i += 1
        while i < len(lines) and not lines[i].strip():
            i += 1
        start = i
        while i < len(lines) and lines[i].lstrip().startswith("|"):
            i += 1
        rows = [(n + 1, lines[n]) for n in range(start, i)]
        if len(rows) < 3 or not is_separator(rows[1][1]):
            problems.append(f"{path}:{start + 1}: no table after {MARKER}")
            continue
        tables += 1
        table_rounds = sorted({r[:2] for _, row in rows[2:] for r in ID_RX.findall(row)})
        if len(table_rounds) > 1:
            problems.append(f"{path}:{start + 1}: verdict table cites both round 2 and round 3 ledger ids")
        for n, row in rows[2:]:
            cited = ID_RX.findall(row)
            rounds = sorted({r[:2] for r in cited})
            if len(rounds) > 1:
                problems.append(f"{path}:{n}: verdict-table row cites both a round 2 and a round 3 ledger id "
                                f"({', '.join(cited)})")
            ids = [r for r in cited if r in records]
            if not ids:
                problems.append(f"{path}:{n}: verdict-table row cites no ledger id")
                continue
            values = []
            for rid in ids:
                why = not_a_result(records[rid])
                if why:
                    problems.append(f"{path}:{n}: {rid} cannot back a verdict-table row: {why}")
                floats_in(records[rid], values)
            for printed in NUM_RX.findall(row):
                if not matches(printed, values):
                    problems.append(f"{path}:{n}: {printed} is not in {', '.join(ids)}")
    if tables == 0:
        problems.append(f"{path}: no verdict table ({MARKER}) found")


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ledger", default=DEFAULT_LEDGER, help="the round 3 ledger (R3- ids)")
    ap.add_argument("--ledger-r2", default=DEFAULT_LEDGER_R2, help="the round 2 ledger (R2- ids)")
    ap.add_argument("--writeup", default=DEFAULT_WRITEUP)
    ap.add_argument("--rules", default=os.path.join(ROOT, "docs", "rules"))
    ap.add_argument("--referee-sha", default=DEFAULT_REFEREE_SHA, help="the pinned referee's sha256 file")
    args = ap.parse_args(argv[1:])

    records = load_ledger(args.ledger, "R3")
    records.update(load_ledger(args.ledger_r2, "R2"))
    problems = []
    referee = pinned_referee(args.referee_sha, problems)

    with open(args.writeup, encoding="utf-8") as f:
        text = f.read()
    check_ids(args.writeup, text, records, problems, referee)
    check_verdict_tables(args.writeup, text, records, problems)

    for dirpath, _dirs, files in sorted(os.walk(args.rules)):
        for name in sorted(files):
            if name.endswith(".md"):
                p = os.path.join(dirpath, name)
                with open(p, encoding="utf-8") as f:
                    check_ids(p, f.read(), records, problems, referee)

    if problems:
        for p in problems:
            print(p)
        return 1
    print("OK")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
