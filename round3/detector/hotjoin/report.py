#!/usr/bin/env python3
"""Renders hot-join outputs as Markdown tables, and checks an expected first finding.

Usage: report.py [--top N] [--expect FILE MAP METHOD FUNCTION] hot-<workload>.json...

--expect names one hot-join output and the finding that must be ranked first in it and be hot:
the map's name, the access method and the enclosing function's name, as the static half reports
them. The expectation is data on the command line; nothing about any codebase is in this file.
Prints Markdown to stdout. Exit status 1 when an expectation fails.
"""
import argparse
import json
import os
import sys


def check_expect(doc, map_name, method, function_name):
    """-> (passed, text). Passed: the first-ranked finding is hot and has a site with these names."""
    if not doc["findings"]:
        return False, "no finding has any sample"
    first = doc["findings"][0]
    for s in first["sites"]:
        if s["map"]["name"] == map_name and s["method"] == method and s["function_name"] == function_name:
            if first["hot"]:
                return True, "rank 1 is `%s` `.%s` in `%s` (%s), hot, score %.4f" % (
                    map_name, method, function_name, first["id"], first["score"])
            return False, "rank 1 is the expected site (%s) but it is not hot (score %.4f)" % (first["id"], first["score"])
    for f in doc["findings"]:
        for s in f["sites"]:
            if s["map"]["name"] == map_name and s["method"] == method and s["function_name"] == function_name:
                return False, "the expected site (%s) is ranked %d, not 1" % (f["id"], f["rank"])
    return False, "the expected site is not among the findings with samples"


def table(header, rows):
    out = ["| " + " | ".join(header) + " |", "|" + "|".join("---" for _ in header) + "|"]
    out += ["| " + " | ".join(str(c) for c in r) + " |" for r in rows]
    return "\n".join(out)


def render(doc, top):
    lines = ["## Workload `%s`" % doc["name"], ""]
    i = doc["inputs"]
    lines += ["- binary: `%s`, sha256 `%s`" % (i["binary"]["path"], i["binary"]["sha256"]),
              "- static half: `%s`, sha256 `%s` (%s)" % (i["static"]["path"], i["static"]["sha256"], doc["static_tool_version"]),
              "- profiles: " + ", ".join("`%s`" % p for p in i["profiles"]),
              "- cases: %d; threshold %.1f%% of a case in every profile" % (len(doc["cases"]), doc["threshold_percent"]),
              "- findings with samples: %d of %d static findings (%d sites); hot: %d" % (
                  doc["counts"]["findings_with_samples"], doc["counts"]["static_findings"],
                  doc["counts"]["static_sites"], doc["counts"]["hot_findings"]),
              ""]
    rows = []
    for f in doc["findings"][:top]:
        s = f["sites"][0]
        upper = max(max(p["upper_bound_share"] for p in c["profiles"]) for c in f["per_case"].values())
        rows.append([f["rank"], "`%s`" % f["id"], "`%s`" % s["map"]["name"],
                     ", ".join(sorted({x["method"] for x in f["sites"]})), "`%s`" % s["key_type"],
                     "`%s`" % (s["function_name"] or ""), "%.4f" % f["score"], "yes" if f["hot"] else "no",
                     "%d/%d" % (len(f["hot_cases"]), len(doc["cases"])), "%.4f" % upper])
    if rows:
        lines += [table(["rank", "finding", "map", "method", "key", "function", "score %", "hot", "hot cases",
                         "highest upper bound %"], rows), ""]
        if len(doc["findings"]) > top:
            lines += ["(%d more findings with samples are in the JSON.)" % (len(doc["findings"]) - top), ""]
    else:
        lines += ["No finding has any sample.", ""]
    keys = ["group_samples", "attributed_to_sites", "hash_samples_unattributed", "hash_samples_unresolved",
            "hash_samples_no_site", "hash_samples_outside_tree", "hash_samples_no_line",
            "hash_samples_shared_callee", "hash_samples_no_caller"]
    rows = []
    for p in doc["profiles"]:
        tot = dict.fromkeys(keys, 0)
        libc, any_none = 0, False
        for c in p["cases"].values():
            for k in keys:
                tot[k] += c["buckets"][k]
            if c["libc_compare_samples"] is None:
                any_none = True
            else:
                libc += c["libc_compare_samples"]
        rows.append(["`%s`" % p["dir"], p["samples"]] + [tot[k] for k in keys] + ["n/a" if any_none else libc])
    lines += ["Samples, summed over the cases of each profile:", "",
              table(["profile", "samples"] + [k.replace("hash_samples_", "") for k in keys] + ["libc memcmp/bcmp"], rows), ""]
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--top", type=int, default=10)
    ap.add_argument("--expect", nargs=4, action="append", default=[], metavar=("FILE", "MAP", "METHOD", "FUNCTION"))
    ap.add_argument("files", nargs="+")
    args = ap.parse_args(argv)
    ok = True
    for path in args.files:
        with open(path) as fh:
            doc = json.load(fh)
        print(render(doc, args.top))
        for file, map_name, method, function in args.expect:
            if os.path.normpath(file) == os.path.normpath(path):
                passed, text = check_expect(doc, map_name, method, function)
                ok = ok and passed
                print("**Expectation: %s.** %s.\n" % ("PASS" if passed else "FAIL", text[0].upper() + text[1:]))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
