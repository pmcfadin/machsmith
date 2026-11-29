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
exactly once (plan Task 9). `test.sh`, `preflight.sh` and `profile.sh` use it and fail with a
message when it is missing; no script under `round3/` builds it (`test_scripts.sh` scans them all).
`$R3_BIN` may name another referee only in script-test mode (`R3_SCRIPT_TEST_DIR`, the self-tests'
switch), where the scripts say so loudly; anywhere else a non-pinned `R3_BIN` is refused. The same
goes for `preflight.sh`'s `R3_PREFLIGHT_*` overrides.

Every ledger record names the binary that wrote it: `referee: {exe, sha256}`. Once
`results/referee.sha256` exists, `preflight.sh` requires the pinned binary to have that sha256 and
`check_citations.py` fails any cited round 3 measurement record written by another build.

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
CI's two `cargo test -p parquet` runs and sets `RUSTUP_TOOLCHAIN` itself.

Two more keys describe what a workload is and where its bench runs:

- `filters`: per workload, a Criterion regex (D3-17). A workload is the bench target restricted to
  its filter. arrow-rs: `arrow_reader` 47 of 299 cases, `arrow_writer` (`/default$`) 29 of 174,
  `metadata` all 16, no filter; CQLite's workloads have none. The referee passes the filter as
  Criterion's positional filter to every bench process (all kinds, both arms) and records it as
  `case_filter`; a null whose `case_filter` differs from the run's is refused. No flag and no
  environment variable sets, changes or drops it; only `codebases.json` does. `profile.sh` lists
  and profiles only those cases; `attribute.py`, `callers.py` and `profile_record.py` refuse a
  profile whose `host.json` filter is not the configured one, or that holds a case outside it, and
  copy the filter into what they write.
- `bench_cwd`: the working directory of every bench process, relative to the clone (never `..`).
  arrow-rs: `parquet`, so all three benches run in `work/arrow-rs-r3/parquet` (the clone, where the
  submodules are populated; `metadata` opens `../parquet-testing/data/...` relative to it). A
  codebase without one (CQLite) runs its benches in its clone, `work/cqlite-r3`: never in whatever
  directory `r3` or `profile.sh` was started from. The referee and `profile.sh` apply it and
  record the directory as `bench_cwd` (and the referee its own starting directory as
  `invoked_cwd`); a directory that does not exist refuses the run. CQLite's three benches were
  read at `1c1462d3a` for this: they find datasets through `CQLITE_DATASETS_ROOT` and schemas
  through the compile-time `CARGO_MANIFEST_DIR` (the worktree the binary was built from, which
  therefore has to stay in place), and use no path relative to the working directory.

CQLite's dataset root (D3-14) is `work/cqlite-datasets-r3`, round 3's own copy, fetched once at the
base. The path is written in `codebases.json` and pinned in the referee (`run.rs`,
`DATASETS_ROOT`); `env.sh` exports it from `codebases.json` whatever the caller had, and
`preflight.sh` and `test.sh` (both modes) take it from the same place. Until the directory exists
and is not empty, `preflight.sh cqlite` fails.

```
round3/build.sh <codebase> <rev> <bench>         # -> work/r3-bins/<codebase>/<sha12>/<bench> + .meta.json
round3/test.sh <codebase> <rev>                  # appends a kind "tests" record
round3/prune-targets.sh <codebase> <sha12> <bench|test>   # deletes one per-commit cargo target dir
round3/preflight.sh <codebase>
round3/profile.sh <codebase> <bin> <workload> <tag>   # -> work/r3-profile/<codebase>/<tag>/<workload>/
python3 round3/attribute.py <dir> <bin> <out.json>    # codebase and commit come from <bin>.meta.json
python3 round3/callers.py <dir> <bin> <out.json>
python3 round3/profile_record.py <codebase> <tag> <out.json> [workload ...]
python3 round3/check_citations.py [--ledger L] [--ledger-r2 L2] [--writeup W] [--rules DIR]
```

Cargo target dirs are one per codebase and commit: `build.sh` builds in
`work/target/r3-bench-<codebase>/<sha12>` and `test.sh` in
`/home/dev/.cache-dev/targets/machsmith-r3/r3-test-<codebase>/<sha12>` (both print the dir and check
free space first). The reason: cargo names a workspace member's artifacts the same in every
checkout and trusts file times, so in one shared dir a revision whose files are older than another
revision's last build is handed that other revision's binary. `prune-targets.sh` removes exactly
one such dir and refuses anything else; pinned binaries in `work/r3-bins` stay. The arrow-rs
binaries in `work/r3-bins/arrow-rs/f90e061326bd/` were built in the earlier shared dir
(`work/target/r3-bench-arrow-rs/`, no `<sha12>` level) before any arrow-rs branch existed, so no
other revision's artifact could have been handed to them; they are not rebuilt.

`preflight.sh <codebase>` checks, for that codebase: the perf shim, the lock, `base_commit`
recorded, the dataset root (cqlite), `bench_cwd` (where configured), its `binaries.json`, and the
pinned referee, whose sha256 must be the one in `results/referee.sha256` once that file exists
(written when the referee is built, plan Task 9; first field of its first line).

`profile.sh` builds one exact regex per case from `--bench --list`. Criterion truncates listed ids
over 100 characters to end in `...`; such an id cannot be selected, so `profile.sh` stops on one
(three unfiltered `arrow_reader` ids are like that; D3-17's filter leaves them out), and on any id
whose exact regex does not select exactly that case.

`build.sh` builds with `cargo bench --locked --no-run`. It refuses a worktree that is not exactly
its commit, before and after the build (modified, untracked or ignored files: an ignored
`.cargo/config.toml` counts), and it never replaces an existing pinned binary by one with another
sha256 (it prints both and stops; remove the pinned file by hand if that is really meant).
`test.sh` refuses a reused `-test` worktree whose tracked files were modified (untracked leftovers
of a suite are tolerated). `profile.sh` lists its cases before the quiet wait and before it writes
`host.json`; `profile_record.py` refuses `R3_PROFILE_SHORT` profiles. `test.sh` keeps each run's logs as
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
  gets the inherited environment minus `CQLITE_DATASETS_ROOT`, plus exactly the codebase's `env`,
  the workload's case filter as its last argument, and the codebase's `bench_cwd` as its directory.
  Records carry `case_filter` and `bench_cwd` (null when there is none).
- A null record's `null_band_over_max` is decided by `b_workload`, its whole-workload band over
  all its valid sessions (D3-18); `b_workload_first20` is recorded beside it and does not count.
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
  codebases file. Outside test mode `r3 run` refuses any ledger but `round3/results/ledger.jsonl`
  and any lock but `work/r3.lock` (links are followed, dangling ones too); the record carries
  `lock`.
- Outside test mode also refused: arms whose manifests differ in `features` or `rustc`; a null
  whose base manifest `rustc` is not the run's; a null recorded in test mode; for `cqlite`, a
  dataset root that is not a non-empty directory.
- A proposal at an off-protocol session count, like a confirm or calibration, records intervals
  and no verdict.

A codebase's base commit is `base_commit` in `codebases.json` and nowhere else (`cqlite`: null
until Task 6 records it; until then no CQLite run and no `preflight.sh cqlite` passes).

perf is pinned to `/usr/lib/linux-tools/7.0.0-42-generic/perf` (perf 7.0.14) through `R3_PERF` and
the `round3/bin/perf` shim that `env.sh` puts first on `PATH` (the pin of `round2/DECISIONS.md`
R26).
