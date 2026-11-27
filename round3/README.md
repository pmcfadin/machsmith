# round3

Round 3 of machsmith: do round 2's rules generalise to a second codebase, and can their gain be
predicted before the fix is written? The tooling here started as a copy of `round2/` (referee,
build, test, profile and attribution scripts) with the names changed to `r3` / `R3_*`. Rounds 1 and
2 (`experiment/`, `tools/`, `round2/`) are frozen: read them, never change them.

- Spec: `docs/specs/2026-11-26-round-3-design.md`
- Plan: `docs/plans/2026-11-27-round-3/README.md`
- Decisions: `DECISIONS.md` (append only, ids `D3-n`)
- Status: `STATUS.md` (one row per task)
- Results: `results/` (`ledger.jsonl` will be append-only, ids `R3-NNNNNN`; it does not exist yet)

A citation of the form "DECISIONS Rn" or "ruling Rn" in the copied code and comments refers to
`round2/DECISIONS.md`. Round 3's own decisions are `D3-n`.

## Usage

```
. round3/env.sh
cd round3 && msx_cargo r3-dev test -j 8        # referee development build and tests
cd round3 && python3 -m unittest                # Python tool tests
bash round3/test_preflight.sh && bash round3/test_testsh_detect.sh
```

`env.sh` unsets `CARGO_TARGET_DIR`; `msx_cargo <name>` builds into `work/target/<name>`. Never
build into the shared cargo target dir, and never build or test while `work/r3.lock` is held
(`r3_require_unlocked`).

Development uses `work/target/r3-dev`. The pinned referee build, `work/target/r3-tool`, is made
once in Task 9 and must not be built before then. `test.sh` builds `r3-tool` and `preflight.sh` and
`profile.sh` look for `work/target/r3-tool/debug/r3`, so none of the three is run before Task 9.

`R3_BASE` (the round 3 CQLite base commit) is unset until Task 6 records it in `DECISIONS.md`; a
script that needs it calls `r3_require_base`, which fails with a message while it is unset.

perf is pinned to `/usr/lib/linux-tools/7.0.0-42-generic/perf` (perf 7.0.14) through `R3_PERF` and
the `round3/bin/perf` shim that `env.sh` puts first on `PATH` (the pin of `round2/DECISIONS.md`
R26).

## State after Task 1

The copy changes names only. Workloads (`read`, `decode`, `partition_lookup`), session counts, the
`cqlite_commit` manifest check, the CQLite datasets root and the CQLite package and features are
still hard-coded as in round 2; Task 2 generalises them. `r3 --help` (`referee/src/bin/r3.rs`) lists
the commands, which are round 2's.
