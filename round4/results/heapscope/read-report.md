# heapscope: work/r4/hs/read.bin

- binary: `work/target/r4-heapscope/perfprof/deps/read-2f877cb8aa4e496f`
- allocations: 245,716,480 (35.39 GiB requested), reallocs 8,245,567, exact
- sampled: 1 in 64: 3,839,320 records (8 still live at exit); buffer overflow drops: 0

## Top 12 allocation sites (by count; counts and bytes scaled by 64)

| # | site | allocs | % | bytes | live at exit | top lifetime LCA frames (share of freed) |
|---|---|---|---|---|---|---|
| 1 | `::parse_value_from_raw_bytes_reporting (raw_value/reporting.rs:115)` | 15,877,504 | 6.5 | 75 MiB | 0 | `::parse_value_from_raw_bytes_reporting` 100% |
| 2 | `cqlite_core::storage::sstable::reader::value_borrow::borrow_active::{closure#0} (reader/value_borrow.rs:96)` | 14,831,488 | 6.0 | 2,287 MiB | 0 | `::execute_sstable_scan::{closure#0}` 50%; `::drain_scan_window_blocking::{closure#0}` 20%; `::poll (calls at task/raw.rs:273)` 17% |
| 3 | `::parse_with_depth (schema/cql_type_parser.rs:212)` | 14,333,824 | 5.8 | 68 MiB | 0 | `::parse_with_depth` 100% |
| 4 | `::parse_with_depth (schema/cql_type_parser.rs:253)` | 14,084,480 | 5.7 | 67 MiB | 0 | `::parse_with_depth` 100% |
| 5 | `::is_complex_column (row_decoder/udt.rs:567)` | 13,698,560 | 5.6 | 76 MiB | 0 | `::is_complex_column` 100% |
| 6 | `::build::{closure#0}::{closure#1} (row_decoder/mod.rs:218)` | 13,322,816 | 5.4 | 360 MiB | 0 | `[ext] (calls at )` 67%; `::execute_sstable_scan::{closure#0}` 24%; `read::bench_get_partition::{closure#2}::{closure#0}` 5% |
| 7 | `::from_type (row_decoder/cell_kind.rs:72)` | 13,022,784 | 5.3 | 72 MiB | 0 | `::build::{closure#0}::{closure#1} (calls at row_decoder/mod.rs:237)` 100% |
| 8 | `::parse_clustering_prefix (row_decoder/row_framing.rs:1343)` | 12,083,520 | 4.9 | 1,844 MiB | 0 | `::skip_row_framing` 56%; `::parse_row_data_with_offset_impl` 44% |
| 9 | `::parse_clustering_value (row_decoder/row_framing.rs:1410)` | 11,767,808 | 4.8 | 741 MiB | 0 | `::parse_clustering_value` 100% |
| 10 | `::clone (schema/mod.rs:243)` | 9,332,544 | 3.8 | 49 MiB | 0 | `::scan_single_partition_clustering::{closure#0}` 71%; `::execute_inner::{closure#0}::{closure#0}` 28%; `[ext] (calls at )` 1% |
| 11 | `::clone (schema/mod.rs:239)` | 9,324,800 | 3.8 | 58 MiB | 0 | `::execute_inner::{closure#0}::{closure#0}` 72%; `::scan_single_partition_clustering::{closure#0}` 27%; `[ext] (calls at )` 1% |
| 12 | `::into_owned::compact (src/types.rs:?)` | 8,466,624 | 3.4 | 1,112 MiB | 0 | `read::bench_full_scan::{closure#0}::{closure#0}` 45%; `read::bench_type_heavy::{closure#0}::{closure#0}` 24%; `[ext] (calls at )` 22% |

## Top 12 lifetime LCA frames over all sites (share of freed sampled allocations)

- `::parse_with_depth`: 11.6%
- `::execute_inner::{closure#0}::{closure#0}`: 7.9%
- `::execute_sstable_scan::{closure#0}`: 7.1%
- `::parse_value_from_raw_bytes_reporting`: 6.5%
- `::scan_single_partition_clustering::{closure#0}`: 6.1%
- `::is_complex_column`: 5.6%
- `[ext] (calls at )`: 5.6%
- `::build::{closure#0}::{closure#1} (calls at row_decoder/mod.rs:237)`: 5.3%
- `::parse_clustering_value`: 4.8%
- `::execute_select_query::{closure#0}`: 3.3%
- `read::bench_full_scan::{closure#0}::{closure#0}`: 2.8%
- `::skip_row_framing`: 2.8%
