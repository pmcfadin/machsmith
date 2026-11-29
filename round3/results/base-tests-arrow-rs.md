# arrow-rs base suite: tests that fail in every run

Codebase `arrow-rs` (`parquet` crate), base commit `f90e061326bd821a7af09281d9e92de6f3b603d9`
(tag `59.3.0`, branch `r3/base` in `work/arrow-rs-r3`), rustc 1.97.1.

**List: empty.** No test failed in all five base runs; no test failed in any of them.

This file and `intermittent-arrow-rs.md` are committed before any arrow-rs branch is tested
(spec section 6, plan Task 7). A branch is blocked by any test failure outside these two lists;
since both are empty, any failing test blocks an arrow-rs branch. No test joins either list after a
branch has been tested.

## The five runs

Each run is `round3/test.sh arrow-rs r3/base`: the `test.command` of `round3/codebases.json`,
`cargo test -p parquet --no-fail-fast` followed by `cargo test -p parquet --all-features --no-fail-fast`
(D3-16; CI's example runs and check matrix are not included), in the worktree
`work/arrow-rs-r3-wt/f90e061326bd-test`, cargo target dir
`/home/dev/.cache-dev/targets/machsmith-r3/r3-test-arrow-rs/f90e061326bd`. The runs were made one
after another on 2026-11-29 between 08:06 and 08:10 UTC, outside the quiet window (D3-23), each
`nice -n 10`, with 20 seconds between runs. Each record was appended by the pinned referee (sha256
`d0fc0bdeaaa8205b23935b6fd5a9a6906f49747e9ce6ac28445a0bb5a8a22c02`, in every record's `referee`).

| ledger id | recorded (UTC) | passed | failed | ignored | exit | log (`work/r3-gate/arrow-rs/`) |
|---|---|---|---|---|---|---|
| R3-000001 | 2026-11-29T08:07:28Z | 3136 | 0 | 13 | 0 | `f90e061326bd.20261129T080623Z-714042.tests.log` |
| R3-000002 | 2026-11-29T08:07:58Z | 3136 | 0 | 13 | 0 | `f90e061326bd.20261129T080739Z-738430.tests.log` |
| R3-000003 | 2026-11-29T08:08:38Z | 3136 | 0 | 13 | 0 | `f90e061326bd.20261129T080819Z-746606.tests.log` |
| R3-000004 | 2026-11-29T08:09:18Z | 3136 | 0 | 13 | 0 | `f90e061326bd.20261129T080858Z-754113.tests.log` |
| R3-000005 | 2026-11-29T08:09:58Z | 3136 | 0 | 13 | 0 | `f90e061326bd.20261129T080938Z-767720.tests.log` |

Passed and failed are the records' `tests_passed` and `tests_failed` (the sum over every
`test result:` line of the log, 24 lines per run). The ledger record does not carry an ignored
count; the ignored column is the same sum taken from each run's log, which is under `work/` and not
committed. The counts match Task 5's one earlier base run (3136 passed, 0 failed, 13 ignored, D3-16).
