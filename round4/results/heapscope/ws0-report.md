# heapscope: work/r4/hs/ws0.bin

- binary: `work/target/r4-heapscope/perfprof/ws0-scan-bench`
- allocations: 119,545,750 (17.95 GiB requested), reallocs 644,908, exact
- sampled: 1 in 64: 1,867,903 records (2 still live at exit); buffer overflow drops: 0

## Top 20 allocation sites (by count; counts and bytes scaled by 64)

| # | site | allocs | % | bytes | live at exit | top lifetime LCA frames (share of freed) |
|---|---|---|---|---|---|---|
| 1 | `cqlite_core::storage::sstable::reader::value_borrow::borrow_active::{closure#0} (reader/value_borrow.rs:96)` | 31,544,000 | 26.4 | 3,735 MiB | 0 | `::poll (calls at task/raw.rs:273)` 66%; `::drive_partition_sliding::` 34% |
| 2 | `::into_owned::compact (src/types.rs:?)` | 17,314,240 | 14.5 | 2,065 MiB | 0 | `[ext] (calls at )` 100% |
| 3 | `::parse_with_depth (schema/cql_type_parser.rs:253)` | 12,808,768 | 10.7 | 74 MiB | 0 | `::parse_with_depth` 100% |
| 4 | `::parse_with_depth (schema/cql_type_parser.rs:212)` | 12,769,856 | 10.7 | 73 MiB | 0 | `::parse_with_depth` 100% |
| 5 | `::parse_clustering_value (row_decoder/row_framing.rs:1410)` | 12,731,264 | 10.6 | 801 MiB | 0 | `::parse_clustering_value` 100% |
| 6 | `::parse_value_from_raw_bytes_reporting (raw_value/reporting.rs:115)` | 12,618,112 | 10.6 | 72 MiB | 0 | `::parse_value_from_raw_bytes_reporting` 100% |
| 7 | `::parse_clustering_prefix (row_decoder/row_framing.rs:1343)` | 6,356,352 | 5.3 | 970 MiB | 0 | `::parse_row_data_with_offset_impl` 100%; `::parse_clustering_prefix` 0% |
| 8 | `::parse_row_data_with_offset_impl (row_decoder/row_data.rs:75)` | 6,347,392 | 5.3 | 3,729 MiB | 0 | `::poll (calls at task/raw.rs:273)` 66%; `::drive_partition_sliding::` 33%; `::parse_row_data_with_offset_impl` 1% |
| 9 | `cqlite_core::query::select_executor::row_build::build_row_from_scan_cached (select_executor/row_build.rs:246)` | 3,470,592 | 2.9 | 3,072 MiB | 0 | `[ext] (calls at )` 100% |
| 10 | `::is_complex_column (row_decoder/udt.rs:567)` | 737,600 | 0.6 | 3 MiB | 0 | `::is_complex_column` 100% |
| 11 | `::from_type (row_decoder/cell_kind.rs:72)` | 728,960 | 0.6 | 3 MiB | 0 | `::build::{closure#0}::{closure#1} (calls at row_decoder/mod.rs:237)` 100% |
| 12 | `::build::{closure#0}::{closure#1} (row_decoder/mod.rs:218)` | 724,352 | 0.6 | 17 MiB | 0 | `::drive_partition_sliding::` 53%; `[ext] (calls at )` 47% |
| 13 | `::build::{closure#1} (row_decoder/mod.rs:252)` | 169,856 | 0.1 | 5 MiB | 0 | `::drive_partition_sliding::` 51%; `[ext] (calls at )` 49% |
| 14 | `::new (src/types.rs:1707)` | 161,024 | 0.1 | 3 MiB | 0 | `::parse_one_partition_with_timestamps::` 76%; `::poll (calls at task/raw.rs:273)` 23%; `[ext] (calls at )` 1% |
| 15 | `::on_data_row (row_decoder/timestamp_policy.rs:267)` | 89,024 | 0.1 | 691 MiB | 0 | `::drive_partition_sliding::` 100% |
| 16 | `::new:: (src/types.rs:1786)` | 85,184 | 0.1 | 3 MiB | 0 | `::parse_one_partition_with_timestamps::` 100% |
| 17 | `cqlite_core::storage::sstable::reader::parsing::row_decoder::partition_shadow::clustering_reversed_flags (row_decoder/partition_shadow.rs:33)` | 84,160 | 0.1 | 0 MiB | 0 | `::parse_one_partition_with_timestamps::` 100% |
| 18 | `::parse_partition_header_full (row_decoder/row_framing.rs:735)` | 83,968 | 0.1 | 1 MiB | 0 | `::parse_partition_header_full` 100% |
| 19 | `::build (row_decoder/mod.rs:253)` | 83,712 | 0.1 | 3 MiB | 0 | `::drive_partition_sliding::` 100% |
| 20 | `::build::{closure#0} (row_decoder/mod.rs:243)` | 82,176 | 0.1 | 90 MiB | 0 | `::drive_partition_sliding::` 100% |

## Top 20 lifetime LCA frames over all sites (share of freed sampled allocations)

- `::parse_with_depth`: 21.4%
- `::poll (calls at task/raw.rs:273)`: 21.1%
- `[ext] (calls at )`: 17.8%
- `::drive_partition_sliding::`: 11.2%
- `::parse_clustering_value`: 10.6%
- `::parse_value_from_raw_bytes_reporting`: 10.6%
- `::parse_row_data_with_offset_impl`: 5.4%
- `::is_complex_column`: 0.6%
- `::build::{closure#0}::{closure#1} (calls at row_decoder/mod.rs:237)`: 0.6%
- `::parse_one_partition_with_timestamps::`: 0.2%
- `::columns_for`: 0.1%
- `::parse_partition_header_full`: 0.1%
- `::build`: 0.1%
- `::new (calls at row_decoder/timestamp_policy.rs:40)`: 0.1%
- `::insert`: 0.1%
- `::feed_uncompressed_pieces`: 0.0%
- `cqlite_core::query::select_executor::row_build::build_row_from_scan_cached`: 0.0%
- `::run_task::{closure#0}`: 0.0%
- `::parse_clustering_prefix`: 0.0%
- `ws0_scan_bench::run::{closure#0}`: 0.0%
