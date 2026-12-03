## Workload `arrow_reader`

- binary: `work/r3-bins/arrow-rs/f90e061326bd/arrow_reader`, sha256 `7e2e98d82f1e31a125eab602d8f4b0ee533d339411e2f6a17e96b25b48e74663`
- static half: `round3/results/detector/arrow-rs-f90e0613/static.json`, sha256 `ba06026a102b6b308b747ed1cc541bc18c55e703066e71c7209044ab30bd1231` (machsmith-detector 0.1.0)
- profiles: `work/r3-profile/arrow-rs/A/arrow_reader`, `work/r3-profile/arrow-rs/B/arrow_reader`, `work/r3-profile/arrow-rs/C/arrow_reader`
- cases: 47; threshold 3.0% of a case in every profile
- findings with samples: 0 of 48 static findings (48 sites); shown hot: 0

No finding has any sample.

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r3-profile/arrow-rs/A/arrow_reader` | 4791814 | 1065 | 273 | 0 | 0 | 918 | 0 | 116 | 0 | 0 | 31 | 4767 | 8342 | 0 | 417 |
| `work/r3-profile/arrow-rs/B/arrow_reader` | 4767304 | 1104 | 302 | 0 | 0 | 922 | 0 | 149 | 0 | 0 | 33 | 5837 | 8910 | 0 | 411 |
| `work/r3-profile/arrow-rs/C/arrow_reader` | 4778206 | 1062 | 289 | 0 | 0 | 899 | 0 | 136 | 0 | 0 | 27 | 5756 | 9242 | 0 | 417 |

## Workload `arrow_writer`

- binary: `work/r3-bins/arrow-rs/f90e061326bd/arrow_writer`, sha256 `fdab761ab7141b63bf4e36a6ff759d414d8155d7230031e6781934cc2cba03d6`
- static half: `round3/results/detector/arrow-rs-f90e0613/static.json`, sha256 `ba06026a102b6b308b747ed1cc541bc18c55e703066e71c7209044ab30bd1231` (machsmith-detector 0.1.0)
- profiles: `work/r3-profile/arrow-rs/A/arrow_writer`, `work/r3-profile/arrow-rs/B/arrow_writer`, `work/r3-profile/arrow-rs/C/arrow_writer`
- cases: 29; threshold 3.0% of a case in every profile
- findings with samples: 7 of 48 static findings (48 sites); shown hot: 0

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `parquet/src/file/properties.rs:327` | `WriterProperties::column_properties` | get | `ColumnPath` | `column_dictionary_page_size_limit` | 0.0079 | no | 0/29 | no | 209/209 | 0.0256 |
| 2 | `parquet/src/file/properties.rs:307` | `WriterProperties::column_properties` | get | `ColumnPath` | `column_data_page_size_limit` | 0.0071 | no | 0/29 | no | 223/223 | 0.0133 |
| 3 | `parquet/src/file/properties.rs:521` | `WriterProperties::column_properties` | get | `ColumnPath` | `compression` | 0.0000 | no | 0/29 | no | 2/2 | 0.0008 |
| 4 | `parquet/src/file/properties.rs:532` | `WriterProperties::column_properties` | get | `ColumnPath` | `dictionary_enabled` | 0.0000 | no | 0/29 | no | 1/1 | 0.0008 |
| 5 | `parquet/src/file/properties.rs:543` | `WriterProperties::column_properties` | get | `ColumnPath` | `statistics_enabled` | 0.0000 | no | 0/29 | no | 5/5 | 0.0024 |
| 6 | `parquet/src/file/properties.rs:556` | `WriterProperties::column_properties` | get | `ColumnPath` | `write_page_header_statistics` | 0.0000 | no | 0/29 | no | 23/23 | 0.0024 |
| 7 | `parquet/src/file/properties.rs:572` | `WriterProperties::column_properties` | get | `ColumnPath` | `bloom_filter_properties` | 0.0000 | no | 0/29 | no | 7/7 | 0.0008 |

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r3-profile/arrow-rs/A/arrow_writer` | 3581279 | 222960 | 53352 | 174 | 0 | 106484 | 2453 | 23386 | 0 | 0 | 90463 | 4992 | 4151 | 0 | 206866 |
| `work/r3-profile/arrow-rs/B/arrow_writer` | 3596338 | 221957 | 53296 | 136 | 0 | 105295 | 2564 | 23170 | 0 | 0 | 90792 | 4978 | 4049 | 0 | 205809 |
| `work/r3-profile/arrow-rs/C/arrow_writer` | 3596528 | 220764 | 52174 | 160 | 0 | 105509 | 2728 | 22901 | 0 | 0 | 89466 | 5096 | 4122 | 0 | 207506 |

## Workload `metadata`

- binary: `work/r3-bins/arrow-rs/f90e061326bd/metadata`, sha256 `33704f01dc59b24fb1ceb4a340f11706573464b4c6e6aa1006cdf12726398e36`
- static half: `round3/results/detector/arrow-rs-f90e0613/static.json`, sha256 `ba06026a102b6b308b747ed1cc541bc18c55e703066e71c7209044ab30bd1231` (machsmith-detector 0.1.0)
- profiles: `work/r3-profile/arrow-rs/A/metadata`, `work/r3-profile/arrow-rs/B/metadata`, `work/r3-profile/arrow-rs/C/metadata`
- cases: 16; threshold 3.0% of a case in every profile
- findings with samples: 0 of 48 static findings (48 sites); shown hot: 0

No finding has any sample.

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r3-profile/arrow-rs/A/metadata` | 1579209 | 2 | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 1 | 3278 | 5143 | 0 | 1 |
| `work/r3-profile/arrow-rs/B/metadata` | 1601321 | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 3902 | 4551 | 0 | 2 |
| `work/r3-profile/arrow-rs/C/metadata` | 1606088 | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 3678 | 4299 | 0 | 1 |

