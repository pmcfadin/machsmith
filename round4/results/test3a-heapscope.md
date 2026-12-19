# Test 3A: does an allocation-lifetime trace turn the allocator wall into scoped refactors?

Date: 19 December 2026. Tracer: `round4/alloc/r4_heapscope.rs` (a `#[global_allocator]` wrapper:
every allocation counted exactly, 1 in 64 sampled with alloc and free stacks), report:
`round4/heapscope.py`. Builds: branch `r4/heapscope` (= `r4/base` + the tracer, D4-5), CQLite's
`perfprof` profile (release codegen, symbols and line tables). Reports: `heapscope/ws0-report.md`,
`heapscope/read-report.md`. Counts, not timings: no measurement window needed, no noise.

## Answer (part A)

Yes, as attribution. Round 3 could only say the allocator held about 31% of `read`'s samples with no
single call site (`round3/results/profile/cqlite/H3-regroup.md`). The trace names the sites, and
the largest group needs no design work at all: **allocations whose whole life is inside the function
that made them** (the lifetime LCA is the allocating frame itself), mostly temporary strings.

| site (cqlite-core) | what it allocates | `ws0` share of allocations | `read` share | LCA |
|---|---|---|---|---|
| `raw_value/reporting.rs:115` `parse_value_from_raw_bytes_reporting` | `type_str.to_lowercase()` per decoded value, only to `match` it | 10.6% | 6.5% | itself |
| `schema/cql_type_parser.rs:212` and `:253` `parse_with_depth` | two more `to_lowercase()` per type parse, per value | 21.4% | 11.5% | itself |
| `row_decoder/row_framing.rs:1410` `parse_clustering_value` | `format!` of an error-context string per clustering value, used only on failure | 10.6% | 4.8% | itself |
| `row_decoder/udt.rs:567` `is_complex_column`, `row_decoder/cell_kind.rs:72` `from_type` | `to_lowercase()` per column per query build | 0.6% | 10.9% | itself / the build closure |

`ws0` (one warm pass, 4M rows): 119.5M allocations (about 30 per row), 17.95 GiB requested.
`read` (the referee's Criterion settings, 9 cases): 245.7M allocations, 35.4 GiB.

The first two rows are one fix: match the type string case-insensitively (`eq_ignore_ascii_case`,
or the memoised parsed type #4729 already introduced on the block path) instead of allocating a
lowercased copy; the `ws0` scan path (`execute_streaming` → `parse_value_from_raw_bytes_reporting`)
evidently does not go through #4729's memo. Together they are **about 32% of `ws0`'s allocations
and 18% of `read`'s**, with no lifetime question to answer. The third row is a lazy `format!`.

## What this does not answer yet

An allocation share is not a time share. Whether removing these temporaries gives a confirmed `ws0`
WON is the loop's question: a fix, the screen, then the referee overnight. Test 1 (tonight) gives the
ceiling first: if even the bump allocator barely moves `ws0`, allocation-count fixes will not either,
and these become cleanups, not speed-ups.

The remaining large sites are not temporaries: `value_borrow.rs:96` (cells owned for the row's
life, 26% of `ws0`), `types.rs` `into_owned::compact` (rows handed to the caller) and the row build
in `row_build.rs:246` live until the consumer drops the row, so a fix there is a design change
(reused row buffers, borrowed cells), closer to the public-API stop in design section 7.

## Tool notes

- A realloc continues its block's life (the sampled entry moves), so `Vec` growth does not end a
  lifetime; reallocs are counted separately (645K in `ws0`).
- `[ext]` frames are code outside the binary's `.text` (libc, the tokio worker's entry): an LCA of
  `[ext]` means the alloc and the free share no project frame, usually a value moved to another task.
- Self-test (`round4/alloc/selftest`): the traced and bump builds give the system allocator's
  checksum, and the reported LCAs match the test's known owners.
