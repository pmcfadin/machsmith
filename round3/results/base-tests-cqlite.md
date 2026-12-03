# CQLite base suite: tests that fail in every run

Codebase `cqlite`, base commit `d2ae6d8d8f6dcfc93b2dad889e00f0b4fb8e38e1` (branch `r3/base` in
`work/cqlite-r3`), rustc 1.97.1.

**List: empty.** No gate component failed in any of the five base runs. A CQLite branch is
therefore blocked by any gate result other than `RESULT: PASS`.

## The five runs

Each run is `round3/test.sh cqlite r3/base` in mode `gate`: CQLite's own full agent gate
(`scripts/agent-gate.sh` through `scripts/flow/gate-detached.sh`) in the worktree
`work/cqlite-r3-wt/d2ae6d8d8f6d-test`, cargo target dir
`/home/dev/.cache-dev/targets/machsmith-r3/r3-test-cqlite/d2ae6d8d8f6d`, dataset root
`work/cqlite-datasets-r3` (the gate counted 149 `Data.db` files there). The gate certified in the
clone; round 2's fallback (R11) was not needed. The runs were made one after another on 2026-12-03
between 08:00 and 08:57 UTC, outside the window (D3-23), not spread over the day as the plan
asked. The first run built everything (1810 s); the later ones reused the build (302 to 483 s).

| ledger id | result | took | summary (`work/r3-gate/cqlite/`) |
|---|---|---|---|
| R3-000025 | PASS | 1810 s | `d2ae6d8d8f6d.20261203T080024Z-503653.summary` |
| R3-000026 | PASS | 302 s | `d2ae6d8d8f6d.20261203T083034Z-1255115.summary` |
| R3-000027 | PASS | 363 s | see the record's `log` |
| R3-000028 | PASS | 483 s | see the record's `log` |
| R3-000029 | PASS | 483 s | see the record's `log` |

In each run the gate's `tooling-tests` component was SKIP (no harness path in the diff) and 15
components declare a census gap; these are the gate's own statements in each summary. In run 2
`core-tests` reported 6949 tests passed.
