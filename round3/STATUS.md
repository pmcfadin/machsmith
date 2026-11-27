# Round 3 status

One row per task of `docs/plans/2026-11-27-round-3/README.md`. Updated in every task's commit.
Ledger: `round3/results/ledger.jsonl` (not created yet).

| task | state | commit | ledger ids | notes |
|---|---|---|---|---|
| 1 Scaffold `round3/` from round 2's tooling | done | this row's commit (`round3: task 1, scaffold round3/ from round2 tooling`) | none | names only (`R3_*`, `r3`, `R3-NNNNNN`); `R3_BASE` unset until Task 6; tests green in `work/target/r3-dev`: 64 Rust, 50 Python, 8 + 15 shell checks; `work/target/r3-tool` not built |
| 2 Generalise the referee and its scripts | done | this row's commit (`round3: task 2, referee generalised (codebases, session counts, probe kind)`) | none | `codebases.json` (cqlite, arrow-rs); `--codebase` on `r3 run`, `nullband`, `build.sh`, `test.sh`, `profile.sh`, `preflight.sh`; manifests `codebase` + `commit`; session counts and null band by target-set size (D3-4); kind `probe`; `check_citations.py` on both ledgers; `test.sh` no longer builds the referee. Tests in `work/target/r3-dev`: 88 Rust, 73 Python, 14 + 15 + 39 shell checks. Not run: `profile.sh` under perf, `test.sh` in `cqlite-gate` mode, any real measurement. Incident: a pre-change `test.sh HEAD` was run by mistake during this task; it built `work/target/r3-tool` and ran a CQLite gate (no ledger record); see the task report |

Task 1 review (controller, 2026-11-27): `round2/` and `round3/` tracked tooling compared file by file after normalising the renames; 45 files each, the only differences are `R3_BASE` unset with `r3_require_base`, `check_citations.py` defaults, and comment wording. No behaviour change found.

| 2 Generalise the referee | done | `71d8531` | — | codebases.json, session counts by target-set size, kind `probe`, two-ledger citation check; DECISIONS D3-11; incident D3-8 |
| 3 Detector, static half | done | `45adf70` | — | `round3/detector/`; on cqlite-core at `7f9abe36`: 668 maps, 1140 sites, 268 unattributed (production: 356, 452, 28); DECISIONS D3-10 |
