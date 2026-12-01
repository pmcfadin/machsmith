#!/usr/bin/env python3
"""Hot-spot groups of one workload from its profile A (DECISIONS D3-27, D3-29).

usage: groups_from_a.py <A attribution json> <workload> <out.json> [<h2_group json>]

Rule: the buckets allocator, memcpy, decompression, checksum and sync are taken whole; every
function of top_self in any other bucket except bench_harness is its own group; a group is listed
when its workload share in profile A is at least 3%. With an h2_group.py output (tag A) the named
group H2 (R22's six physical functions) is added whatever its share. Nothing is merged or dropped
by hand.
"""
import json
import sys

WHOLE = ("allocator", "memcpy", "decompression", "checksum", "sync")
FLOOR = 3.0


def main(argv):
    if len(argv) not in (4, 5):
        sys.exit(__doc__)
    a = json.load(open(argv[1]))
    groups = [{"name": b, "kind": "bucket", "share_A": a["workload"][b]}
              for b in WHOLE if a["workload"].get(b, 0.0) >= FLOOR]
    groups += [{"name": f["function"], "kind": "function", "bucket": f["bucket"], "share_A": f["share"]}
               for f in a["top_self"]
               if f["bucket"] not in WHOLE + ("bench_harness",) and f["share"] >= FLOOR]
    if len(argv) == 5:
        h = json.load(open(argv[4]))["A"]
        groups.append({"name": "H2", "kind": "physical-functions", "members": sorted(h["members"]),
                       "share_A": h["h2_share"], "tool": "round3/h2_group.py"})
    groups.sort(key=lambda g: -g["share_A"])
    out = {"codebase": a["codebase"], "commit": a["commit"], "workload": argv[2],
           "written_before": "profile B of this workload", "rule": "D3-27, D3-29 (round3/groups_from_a.py)",
           "source": argv[1], "groups": groups}
    with open(argv[3], "w") as fh:
        json.dump(out, fh, indent=1, sort_keys=True)
        fh.write("\n")


if __name__ == "__main__":
    main(sys.argv)
