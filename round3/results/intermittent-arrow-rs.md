# arrow-rs base suite: tests that fail in some runs but not all

Codebase `arrow-rs` (`parquet` crate), base commit `f90e061326bd821a7af09281d9e92de6f3b603d9`
(tag `59.3.0`, branch `r3/base`), rustc 1.97.1.

**List: empty.** In five base runs (R3-000001, R3-000002, R3-000003, R3-000004, R3-000005) no test
failed in any run, so no test failed in some runs and passed in others. Each run: 3136 passed,
0 failed, 13 ignored.

This file and `base-tests-arrow-rs.md` are committed before any arrow-rs branch is tested (spec
section 6, plan Task 7); the per-run table, the command and the conditions are in
`base-tests-arrow-rs.md`. No test joins this list after a branch has been tested. Five runs cannot
show a test that fails less often than about one run in five; such a failure on a branch blocks the
branch and is a stop-and-ask point, not a late addition to this list.
