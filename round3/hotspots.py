#!/usr/bin/env python3
"""Group shares over profiles A, B, C and the mechanical target set (spec sections 5 and 6).

usage: hotspots.py <codebase> <out.json> <out.md>

For every group of round3/results/profile/<codebase>/groups-<workload>.json: its workload share in
each profile, the lowest, confirmed (at least 3% in all three), and its target cases: the cases
where its share is at least 3% in all three profiles. A function absent from a listing (top_self
keeps 40 functions, per_case_top_self every function at 1% or more) is below the floor there and
is shown as null. H2 is read from h2-group-<workload>.json (h2_group.py).
"""
import glob
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FLOOR = 3.0
TAGS = ("A", "B", "C")


def main(argv):
    if len(argv) != 4:
        sys.exit(__doc__)
    cb = argv[1]
    base = os.path.join(ROOT, "round3", "results", "profile", cb)
    out = {"codebase": cb, "floor": FLOOR, "workloads": {}}
    for gf in sorted(glob.glob(os.path.join(base, "groups-*.json"))):
        g = json.load(open(gf))
        w = g["workload"]
        prof = {t: json.load(open(os.path.join(base, t, w + ".json"))) for t in TAGS}
        h2p = os.path.join(base, "h2-group-%s.json" % w)
        h2 = json.load(open(h2p)) if os.path.exists(h2p) else None
        cases = sorted(prof["A"]["per_case"])
        rows = []
        for grp in g["groups"]:
            name, kind = grp["name"], grp["kind"]
            shares, per_case = {}, {c: {} for c in cases}
            for t in TAGS:
                p = prof[t]
                if kind == "bucket":
                    shares[t] = p["workload"].get(name, 0.0)
                    for c in cases:
                        per_case[c][t] = p["per_case"][c].get(name, 0.0)
                elif kind == "physical-functions":
                    shares[t] = h2[t]["h2_share"]
                    for c in cases:
                        per_case[c][t] = h2[t]["per_case"].get(c)
                else:
                    shares[t] = next((f["share"] for f in p["top_self"] if f["function"] == name), None)
                    for c in cases:
                        per_case[c][t] = next((f["share"] for f in p["per_case_top_self"][c]
                                               if f["function"] == name), None)
            vals = [shares[t] for t in TAGS]
            lowest = None if None in vals else min(vals)
            targets = [c for c in cases
                       if all(per_case[c][t] is not None and per_case[c][t] >= FLOOR for t in TAGS)]
            rows.append({"name": name, "kind": kind, "shares": shares, "lowest": lowest,
                         "highest": None if None in vals else max(vals),
                         "confirmed": lowest is not None and lowest >= FLOOR,
                         "target_cases": targets,
                         "target_case_lowest": {c: min(per_case[c][t] for t in TAGS) for c in targets}})
        rows.sort(key=lambda r: -(r["lowest"] or 0.0))
        out["workloads"][w] = {"cases": len(cases), "groups": rows}
    with open(argv[2], "w") as fh:
        json.dump(out, fh, indent=1, sort_keys=True)
        fh.write("\n")
    with open(argv[3], "w") as fh:
        fh.write("# Hot spots of %s: group shares in profiles A, B, C\n\n" % cb)
        fh.write("Written by `round3/hotspots.py`. Shares are percentages of the workload's samples. "
                 "Confirmed: at least 3% in all three. Target cases: share at least 3% in all three. "
                 "`-` is below the listing.\n")
        for w, d in out["workloads"].items():
            fh.write("\n## %s (%d cases)\n\n| group | kind | A | B | C | lowest | confirmed | target cases |\n|---|---|---|---|---|---|---|---|\n" % (w, d["cases"]))
            for r in d["groups"]:
                f = lambda v: "-" if v is None else "%.2f" % v
                fh.write("| `%s` | %s | %s | %s | %s | %s | %s | %d |\n" % (
                    r["name"].replace("|", "\\|"), r["kind"], f(r["shares"]["A"]), f(r["shares"]["B"]),
                    f(r["shares"]["C"]), f(r["lowest"]), "yes" if r["confirmed"] else "no", len(r["target_cases"])))


if __name__ == "__main__":
    main(sys.argv)
