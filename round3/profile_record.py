#!/usr/bin/env python3
"""Build the body of a `kind: profile` ledger record for one profile tag of one codebase.

Usage: profile_record.py <codebase> <tag> <out.json> [workload ...]

Reads work/r3-profile/<codebase>/<tag>/<workload>/host.json and the attribution file
round3/results/profile/<codebase>/<tag>/<workload>.json. Default workloads: every
subdirectory of work/r3-profile/<codebase>/<tag>/ that has a host.json. Exits non-zero if
a host.json has test_mode true or is a short profile (R3_PROFILE_SHORT), if
a profiled binary's sha256 differs from round3/results/profile/<codebase>/binaries.json
(entries {path, sha256, commit}), if a host.json names another codebase, or if the
workloads were not all built from one commit.

For a branch-stack tag (host.json has "branch": true) the attribution file is
the callers JSON (callers.py): the record carries its samples, bucket_samples
and brstack_empty_pct, and no case_samples or chain stats.
"""
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import attribute  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Round 3 tags (plan file map: profile/<codebase>/{A,B,C,A-br,B-br,C-br}); spec section 5.
NOTES = {
    "A": "flat profile A of {codebase} (round 3 spec section 5)",
    "B": "flat profile B of {codebase}, on A's core at a different time (round 3 spec section 5, D3-3)",
    "C": "flat profile C of {codebase}, on A's core at a different time (round 3 spec section 5, D3-3)",
    "A-br": "branch-stack profile A of {codebase}, structural evidence only (round 3 spec section 7)",
    "B-br": "branch-stack profile B of {codebase}, structural evidence only (round 3 spec section 7)",
    "C-br": "branch-stack profile C of {codebase}, structural evidence only (round 3 spec section 7)",
}


def note(codebase, tag):
    return NOTES.get(tag, "").format(codebase=codebase)


def profile_dir(root, codebase, tag):
    """profile.sh's output for a tag: <root>/work/r3-profile/<codebase>/<tag>."""
    return os.path.join(root, "work", "r3-profile", codebase, tag)


def results_dir(root, codebase):
    """Committed attribution results: <root>/round3/results/profile/<codebase>."""
    return os.path.join(root, "round3", "results", "profile", codebase)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def rel(root, path):
    path = os.path.abspath(os.path.join(root, path))
    return os.path.relpath(path, root)


def workload_entry(root, codebase, tag, workload, binaries):
    wdir = os.path.join(profile_dir(root, codebase, tag), workload)
    with open(os.path.join(wdir, "host.json")) as f:
        host = json.load(f)
    if host.get("codebase") != codebase:
        raise SystemExit(
            f"profile_record: {wdir}/host.json is for codebase {host.get('codebase')!r}, not {codebase}"
        )
    if host.get("test_mode"):
        raise SystemExit(f"profile_record: {wdir}/host.json has test_mode true: a test-mode profile is never recorded")
    if host.get("short"):
        raise SystemExit(f"profile_record: {wdir}/host.json is a short profile (R3_PROFILE_SHORT): never recorded")
    want = attribute.config_filter(codebase, workload)
    if (host.get("case_filter") or None) != want:
        raise SystemExit(
            f"profile_record: {wdir}/host.json has case filter {host.get('case_filter')!r}, "
            f"but {codebase} {workload} has {want!r} in codebases.json"
        )
    bin_path = rel(root, host["bin"])
    actual = sha256(os.path.join(root, bin_path))
    expected = binaries[workload]["sha256"]
    if actual != expected:
        raise SystemExit(
            f"profile_record: {bin_path} sha256 {actual} != binaries.json {expected}"
        )
    results = os.path.join(results_dir(root, codebase), tag, f"{workload}.json")
    with open(results) as f:
        attr = json.load(f)
    entry = {
        "dir": rel(root, wdir),
        "bin": bin_path,
        "sha256": actual,
        "host": host,
        "results": rel(root, results),
        "case_filter": want,
        "samples": attr["samples"],
    }
    if host.get("branch"):
        entry["bucket_samples"] = attr["bucket_samples"]
        entry["brstack_empty_pct"] = attr["brstack_empty_pct"]
    else:
        entry["case_samples"] = attr["case_samples"]
        if attr.get("callgraph"):
            for k in ("chain_reaches_root", "median_chain_depth"):
                entry[k] = attr[k]
    return entry


def build_body(root, codebase, tag, workloads):
    if not workloads:
        tdir = profile_dir(root, codebase, tag)
        workloads = sorted(
            w for w in os.listdir(tdir)
            if os.path.isfile(os.path.join(tdir, w, "host.json"))
        )
    if not workloads:
        raise SystemExit(f"profile_record: no workloads with host.json under {codebase}/{tag}")
    with open(os.path.join(results_dir(root, codebase), "binaries.json")) as f:
        binaries = json.load(f)
    commits = sorted({binaries[w]["commit"] for w in workloads})
    if len(commits) != 1:
        raise SystemExit(f"profile_record: workloads {workloads} were built from different commits {commits}")
    return {
        "codebase": codebase,
        "tag": tag,
        "note": note(codebase, tag),
        "commit": commits[0],
        "workloads": {w: workload_entry(root, codebase, tag, w, binaries) for w in workloads},
    }


def main(argv):
    err = attribute.require_env()
    if err:
        print("profile_record: %s" % err, file=sys.stderr)
        raise SystemExit(2)
    if len(argv) < 4:
        raise SystemExit(__doc__)
    codebase, tag, out = argv[1], argv[2], argv[3]
    try:
        attribute.codebase_config(codebase)
    except attribute.ManifestError as e:
        raise SystemExit("profile_record: %s" % e)
    body = build_body(ROOT, codebase, tag, argv[4:])
    with open(out, "w") as f:
        json.dump(body, f, indent=2, sort_keys=True)
        f.write("\n")


if __name__ == "__main__":
    main(sys.argv)
