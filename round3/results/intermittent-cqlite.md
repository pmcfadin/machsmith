# CQLite base suite: tests that fail in some runs but not all

Codebase `cqlite`, base commit `d2ae6d8d8f6dcfc93b2dad889e00f0b4fb8e38e1` (branch `r3/base` in
`work/cqlite-r3`), rustc 1.97.1.

**List: empty.** In five base runs (R3-000025, R3-000026, R3-000027, R3-000028, R3-000029) the full
gate ended `RESULT: PASS` every time, so no component failed in some runs and passed in others.

This file and `base-tests-cqlite.md` are committed before any CQLite branch is tested (spec section
6, plan Task 7). No test joins this list after a branch has been tested. Five runs cannot show a
test that fails less often than about one run in five; such a failure on a branch blocks the branch
and is a stop-and-ask point, not a late addition to this list.
