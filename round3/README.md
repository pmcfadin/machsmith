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
cd round3 && nice -n 10 bash -c '. ./env.sh; msx_cargo r3-dev test -j 8'   # referee development build and tests
cd round3 && python3 -m unittest                                         # Python tool tests
bash round3/test_preflight.sh && bash round3/test_testsh_detect.sh
bash round3/test_scripts.sh      # build.sh / test.sh / profile.sh on a fixture crate; needs the r3-dev binary
bash round3/probe/test_probe.sh  # the probe counter snippet (round3/probe/README.md)
```

`env.sh` unsets `CARGO_TARGET_DIR`; `msx_cargo <name>` builds into `work/target/<name>`. Never
build into the shared cargo target dir, and never build or test while `work/r3.lock` is held
(`r3_require_unlocked`).

Development uses `work/target/r3-dev`. The pinned referee, `work/target/r3-tool/debug/r3`, is built
exactly once (plan Task 9). `test.sh`, `preflight.sh` and `profile.sh` use it, or `$R3_BIN`, and
fail with a message when it is missing; none of them builds it.

### Codebases

`codebases.json` describes each codebase: `clone`, `worktrees` (relative to the machsmith root),
`package`, `features`, `workloads`, `env` (the bench's environment), `base_commit`, `source_marker`
(where `callers.py` cuts source paths) and `test` (`mode` and `command` for `test.sh`). The referee
and every script read this file; nothing about a codebase is compiled in except the CQLite
datasets-root refusal. An optional `toolchain` is exported by `build.sh` as `RUSTUP_TOOLCHAIN`, so
that a checkout's own `rust-toolchain.toml` does not choose the compiler (arrow-rs's file names
1.96.1; without the override rustup downloads it); the manifest records `rustc -V`. arrow-rs
(Task 5): features `arrow,test_common,experimental`; `env` points `PARQUET_TEST_DATA` and
`ARROW_TEST_DATA` at the clone's two submodules, because worktrees have none; `test.command` is its
CI's two `cargo test -p parquet` runs and sets `RUSTUP_TOOLCHAIN` itself. The `metadata` bench opens
`../parquet-testing/data/alltypes_tiny_pages.parquet` relative to its working directory, so it runs
only from `work/arrow-rs-r3/parquet` (or a directory placed likewise).

```
round3/build.sh <codebase> <rev> <bench>         # -> work/r3-bins/<codebase>/<sha12>/<bench> + .meta.json
round3/test.sh <codebase> <rev>                  # appends a kind "tests" record
round3/preflight.sh <codebase>
round3/profile.sh <codebase> <bin> <workload> <tag>   # -> work/r3-profile/<codebase>/<tag>/<workload>/
python3 round3/attribute.py <dir> <bin> <out.json>    # codebase and commit come from <bin>.meta.json
python3 round3/callers.py <dir> <bin> <out.json>
python3 round3/profile_record.py <codebase> <tag> <out.json> [workload ...]
python3 round3/check_citations.py [--ledger L] [--ledger-r2 L2] [--writeup W] [--rules DIR]
```

`build.sh` refuses to reuse a worktree with uncommitted changes. `test.sh` keeps each run's logs as
`work/r3-gate/<codebase>/<sha12>.<UTC time>-<pid>.*`. `check_citations.py` fails a verdict table
that cites both rounds, and a verdict-table row that cites a probe, a screen, a record whose status
is not `OK`, or one with `test_mode` or `protocol_deviation` true. `profile_record.py` refuses a
test-mode profile.

A build manifest is `{codebase, commit (40 hex), branch, bench, package, features, sha256,
built_at}`; a run record keeps both arms' manifests as `base.rev` and `cand.rev`. Pinned binaries
are listed per codebase in `results/profile/<codebase>/binaries.json` (`{path, sha256, commit}` per
workload); attribution results go under `results/profile/<codebase>/<tag>/`.

### The referee

```
r3 run --kind <null|calibration|screen|confirm|crosscheck|proposal|probe> --codebase C --workload W
       --base <bin> --cand <bin> [--sessions N] [--targets f.json] [--rule id] [--null R3-NNNNNN]
r3 nullband --null R3-NNNNNN --codebase C --workload W [--targets f.json]
r3 report R3-NNNNNN | r3 quiet-wait | r3 choose-core | r3 ledger-append --kind <tests|profile> --body-file f
```

- `--workload` must be one of the codebase's. A run is refused when an arm's manifest names another
  codebase than `--codebase`. The datasets-root refusal applies to `cqlite` only; a bench process
  gets the inherited environment minus `CQLITE_DATASETS_ROOT`, plus exactly the codebase's `env`.
- Outside test mode each arm's manifest `bench` must be `--workload`, and the base arm's manifest
  `commit` must be the codebase's `base_commit`; a codebase whose `base_commit` is null cannot be
  measured. A null with `protocol_deviation: true` backs nothing. A `--targets` file is a non-empty
  array of distinct case ids, each a case of the null. A codebase's `env` may not set
  `R3_PROBE_OUT`, `CRITERION_HOME` or `R3_PAD`.
- Session counts (D3-4): null 40; confirm and calibration 40 when the target set has 1 to 3 cases
  and 20 when it has 4 or more (no `--targets` = the whole workload = the null's case count);
  screen 5; probe 5; cross-check 10; proposal 20. `--sessions N` with another count runs and is
  stamped `protocol_deviation: true`. Records carry `target_cases`, `sessions_protocol`,
  `sessions_requested` and, wherever there is a b, `band_sessions`. A confirm or calibration at
  an off-protocol count records `target_interval`, `workload_interval` and per-case results, and
  no `verdict` or `verdicts` (D3-13).
- The band (D3-13): `b` on the target statistic and on the whole-workload statistic come from as
  many leading valid null sessions as the run's protocol session count. Confirm and calibration:
  40 for 1 to 3 target cases, 20 for 4 or more. Proposal: 20 on any target set. Cross-check: 20.
  Screen: what its confirmation would use. `nullband` prints both the 20- and the 40-session band
  of a target set and which each kind uses. A null with fewer valid sessions than the run's band
  needs is refused (`status: refused`, no verdict). `T = max(0.05, 2b)` and the verdict table are
  round 2's.
- Kind `probe` (spec section 8): 5 sessions, the same sessions and noise gate, `--null` optional.
  Each bench process gets `R3_PROBE_OUT=<scratch>/s<attempt>/<role>.probe.json`; the record's
  `probe_counters` has, per valid session, each arm's parsed file (null when the bench wrote none).
  A file over 64 KiB is stored as `{"error": "too large", "bytes": N}`.
  The record has per-case `results`, `target_interval`, `workload_interval`, and no `verdict`,
  `verdicts`, `b_*` or `T`. A probe is never a result.
- `R3_TEST_MODE=1` is refused on the real ledger; only in test mode may `R3_CODEBASES` name another
  codebases file.

`R3_BASE` (the round 3 CQLite base commit) is unset until Task 6 records it in `DECISIONS.md`; a
script that needs it calls `r3_require_base`, which fails with a message while it is unset.
`codebases.json` has `base_commit` per codebase (`cqlite`: null until Task 6).

perf is pinned to `/usr/lib/linux-tools/7.0.0-42-generic/perf` (perf 7.0.14) through `R3_PERF` and
the `round3/bin/perf` shim that `env.sh` puts first on `PATH` (the pin of `round2/DECISIONS.md`
R26).
