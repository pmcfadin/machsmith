# H3 regroup: allocator samples in `read`, grouped by the type being built

Round 3 task 12 (spec section 7, "H3 (allocator in read), one grouping attempt"). Method fixed
beforehand in `H3-regroup-method.md`; mapping and numbers in `H3-regroup.json`. Inputs:
`A-br/read.json`, `B-br/read.json`, `C-br/read.json` (ledger R3-000012, R3-000013, R3-000014), CQLite
at d2ae6d8d8f6d. Structural evidence only (DECISIONS R23).

## Verdict

**H3 closed: no rule.**

No type group holds 25% of the allocator bucket in any of the three profiles. The largest, `Column`,
holds 11.05 / 10.87 / 10.79% (lowest 10.79).

## Table

Share of all allocator-bucket samples of the profile (A 55588, B 54820, C 55067 samples). Each column
sums to 100.

| group | A | B | C | lowest |
|---|---:|---:|---:|---:|
| Column | 11.05 | 10.87 | 10.79 | 10.79 |
| String | 9.25 | 9.39 | 9.27 | 9.25 |
| Box<future of QueryEngine::execute_inner> | 5.30 | 6.93 | 9.02 | 5.30 |
| Arc<str> | 2.67 | 2.74 | 2.78 | 2.67 |
| HashMap<Arc<str>, Value> | 2.52 | 2.62 | 2.54 | 2.52 |
| Vec<(Arc<str>, Value)> (RowCells) | 1.82 | 1.85 | 1.92 | 1.82 |
| SSTablePredicate | 1.53 | 1.57 | 1.69 | 1.53 |
| Vec<u8> | 1.17 | 1.18 | 1.24 | 1.17 |
| RowKey | 0.95 | 1.01 | 1.08 | 0.95 |
| Value | 0.98 | 0.88 | 0.98 | 0.88 |
| TableId | 0.62 | 0.65 | 0.69 | 0.62 |
| (String, String) | 0.62 | 0.57 | 0.61 | 0.57 |
| TableSchema | 0.56 | 0.57 | 0.61 | 0.56 |
| **all type groups** | **39.04** | **40.83** | **43.20** | **39.04** |
| bytes, owner unknown | 6.10 | 6.19 | 6.24 | 6.10 |
| hash table, types unknown | 2.20 | 2.26 | 2.15 | 2.15 |
| unmapped | 1.24 | 1.27 | 1.26 | 1.24 |
| small sites | 0.00 | 0.00 | 0.00 | 0.00 |
| outside top 25 | 13.61 | 13.82 | 13.60 | 13.60 |
| inconsistent stacks | 33.28 | 30.98 | 29.09 | 29.09 |
| no caller | 4.52 | 4.63 | 4.46 | 4.46 |
| no branch records | 0.01 | 0.01 | 0.01 | 0.01 |
| **not credited to any type** | **60.96** | **59.17** | **56.80** | **56.80** |

Notes on the rows:

- The three profiles list the same 25 sites, and every one of them is at or above 0.5% in all three.
  So "small sites" is empty and no site had to be counted as 0 in a profile where it was missing.
- unmapped is two sites: `row_decoder/mod.rs:214` (a borrowed-key map lookup) and `parser/vint.rs:57`
  (a copy into a stack array). Neither line allocates.
- `Column` is four sites: the derived `Clone` of its `name` and `data_type` fields
  (`schema/mod.rs:239`, `:243`), `[Column]::to_vec`, and `drop_glue::<Column>`.
- `String` is three sites: `convert_while_ascii` (the body of `to_lowercase` and its siblings, 7.4%),
  the end of `is_complex_column` (`udt.rs:605`), and `parse_table_id` (`row_build.rs:26`).

## What limits the result

- **57 to 61% of the bucket has no type.** 29 to 33% of allocator samples have branch stacks that do
  not lead to the leaf (inconsistent), 4.5% have no caller, and 13.6 to 13.8% are credited to sites
  outside the top 25, which `callers.py` reports as one number without names. The table describes the
  other 39 to 43%.
- **The verdict is not proven by the bounds.** If every credited sample without a type (bytes unknown,
  hash table unknown, unmapped, outside top 25) belonged to `Column`, it would hold 34.20 / 34.42 /
  34.03%. With the inconsistent and no-caller samples too, the ceiling is 72.01 / 70.04 / 67.58%. The
  data cannot rule out a 25% group; it only fails to show one.
- **Among typed samples only**, `Column` is 28.31 / 26.62 / 24.96% and `String` 23.69 / 23.00 /
  21.45%. This denominator is not the criterion's.
- **The `Box<future>` group moves between profiles** (5.30 / 6.93 / 9.02), while the inconsistent row
  falls by about the same amount (33.28 / 30.98 / 29.09). The other groups are stable within 0.3
  points. The site is the `Box::pin(self.execute_inner(cql))` line in `QueryEngine::execute`;
  `callers.py` credits to that line whatever was inlined into it, which can include dropping the
  future and what it holds. The group name is the type on the line, not a claim that all of its samples
  are that one box.
- **Library sites are mapped from the symbol name alone.** The Rust standard library source is not
  installed for toolchain 1.97.1 on this host, so the lines in `library/...` were not read. The one
  dependency line read is hashbrown `raw.rs:3114`.
- **Three sites are mapped from a closing-brace line** (the drop at the end of a scope): `udt.rs:605`
  to `String` (1.27 / 1.37 / 1.24), `types.rs:1330` to `Value` (0.98 / 0.88 / 0.98), and per-case only
  `row_build.rs:261` and `complex_column.rs:1531`. If these are judged unmapped instead, `String` falls
  to about 8.0% and the verdict is unchanged.
- `convert_while_ascii` (7.4%) is `String` by its return type, but the JSON does not say which CQLite
  lines call it; it has no CQLite frame in its inline chain.
- The inputs are three profiles of the same commit and binary; they show stability of the shares, not
  independence of the method.

## Descriptive views (fixed in the method, not part of the verdict)

**By the standard-library type that directly owns the buffer** (no lift to the CQLite type):

| group | A | B | C | lowest |
|---|---:|---:|---:|---:|
| String | 15.23 | 15.23 | 15.38 | 15.23 |
| Box<future of QueryEngine::execute_inner> | 5.30 | 6.93 | 9.02 | 5.30 |
| Arc<str> | 3.29 | 3.39 | 3.47 | 3.29 |
| HashMap<Arc<str>, Value> | 2.52 | 2.62 | 2.54 | 2.52 |
| Vec<Column> | 2.09 | 2.08 | 1.96 | 1.96 |
| Vec<(Arc<str>, Value)> (RowCells) | 1.82 | 1.85 | 1.92 | 1.82 |
| Vec<u8> | 1.17 | 1.18 | 1.24 | 1.17 |
| Arc<[u8]> | 0.95 | 1.01 | 1.08 | 0.95 |
| bytes::Bytes | 0.98 | 0.88 | 0.98 | 0.88 |
| bytes, owner unknown | 6.10 | 6.19 | 6.24 | 6.10 |
| unresolved: drop of a struct with several heap fields | 5.68 | 5.65 | 5.62 | 5.62 |
| hash table, types unknown | 2.20 | 2.26 | 2.15 | 2.15 |
| unmapped | 1.24 | 1.27 | 1.26 | 1.24 |

Its largest group, `String`, is at 15.2% and does not reach 25% in any profile either.

**Per case.** Shares of the case's allocator samples that carry branch records; only the top 10 sites
per case are in the input, so each case's groups cover the fraction in the last column. The two type
groups with the highest lowest share are shown; all groups are in `H3-regroup.json` (`per_case`).

| case | first group | A / B / C | second group | A / B / C | top 10 cover, A / B / C |
|---|---|---:|---|---:|---:|
| clustering_point_bti | String | 6.07 / 6.70 / 5.78 | Box<future> | 3.81 / 3.94 / 4.12 | 39.3 / 39.1 / 39.3 |
| clustering_range_bti | String | 3.65 / 3.87 / 4.03 | Value | 3.05 / 4.69 / 2.86 | 36.9 / 37.9 / 38.9 |
| clustering_slice | String | 17.63 / 16.90 / 17.55 | RowCells | 13.82 / 14.65 / 13.96 | 41.0 / 40.1 / 40.7 |
| full_scan | HashMap<Arc<str>, Value> | 8.56 / 9.44 / 9.21 | RowCells | 5.52 / 5.65 / 5.89 | 55.7 / 57.6 / 56.7 |
| get_partition_big | Column | 39.92 / 39.36 / 39.33 | Box<future> | 7.95 / 7.73 / 8.03 | 62.5 / 61.8 / 61.8 |
| get_partition_bti | Column | 18.07 / 17.51 / 17.98 | Box<future> | 12.34 / 26.54 / 27.40 | 44.5 / 58.2 / 59.4 |
| point_lookup_repeated | Column | 17.21 / 17.47 / 17.86 | Box<future> | 12.07 / 12.13 / 27.01 | 42.5 / 43.6 / 58.9 |
| scan_partition_dense_stream | String | 15.83 / 16.01 / 15.13 | Arc<str> | 10.72 / 10.39 / 10.61 | 42.0 / 42.4 / 41.8 |
| type_heavy | String | 15.03 / 14.81 / 15.63 | Value | 4.72 / 4.02 / 4.44 | 39.5 / 38.6 / 39.5 |

Two facts from the per-case tables, stated without applying the criterion to them (the method fixed
the criterion at workload level):

- In `get_partition_big`, `Column` holds 39.92 / 39.36 / 39.33% of that case's allocator samples. In
  the two point-lookup cases it holds 17 to 18%. In the other six cases it is under 5% or absent from
  the top 10.
- The `Box<future>` group jumps within a case between profiles (`get_partition_bti` 12.34 / 26.54 /
  27.40, `point_lookup_repeated` 12.07 / 12.13 / 27.01), so its shares are not stable evidence.

## Compared with round 2

Round 2 grouped by call site and found no site with 25% of the bucket (R2-000015). Grouping by type
merges sites (four into `Column`, three into `String`), which lifts the largest group from 9.0% (the
largest single site, in C) to 11.1%, still under half the threshold.
