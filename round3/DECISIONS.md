# Round 3 decision ledger

Append rows; never edit a past row's decision. To change one, add a superseding row. Rulings are
numbered `D3-n` so they cannot be confused with ledger ids (`R3-NNNNNN`). Round 2's rulings
(`round2/DECISIONS.md`, R1 to R33) are inherited unless a row here says otherwise.

Spec: `docs/specs/2026-11-26-round-3-design.md`.

| # | decision | why | cost if wrong |
|---|---|---|---|
| D3-1 | **O1, second codebase (owner decision, 2026-11-26).** `apache/arrow-rs`, the `parquet` crate, at tag `59.3.0` = commit `f90e061326bd821a7af09281d9e92de6f3b603d9` (the version CQLite's `Cargo.lock` pins). Bench targets, at most these three: `arrow_reader`, `arrow_writer`, `metadata`. Clone: `work/arrow-rs-r3`. The controller offered three candidates (this one, `scylla-rust-driver`'s `scylla-cql`, `datafusion-physical-plan`) after checking only that each ships Criterion benches; no candidate's source was read or searched for hash maps before the choice, and no detector existed. Not yet verified: that the crate and these three benches build offline on rustc 1.97.1 and that its tests can gate a branch | CQLite's export path runs this code, so a win reaches CQLite's users; many pure-CPU Criterion cases with data generated in-process | the codebase may have no hot default-hasher map (reported as the result, spec C6); if a named bench target cannot be built or run offline it is dropped, not replaced, without the owner's say; large workspace, so long builds and test runs on a shared host |
