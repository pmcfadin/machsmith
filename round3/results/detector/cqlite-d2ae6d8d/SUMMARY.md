## Workload `partition_lookup`

- binary: `work/r3-bins/cqlite/d2ae6d8d8f6d/partition_lookup`, sha256 `782eb9ba54b99982e5d57e0b6b34b316a5e84238863d24d9ff5efe457c339ad6`
- static half: `round3/results/detector/cqlite-d2ae6d8d/static.json`, sha256 `40e0e68fe110f050df2e9259099dcb855390310de15910b55daf97bd8c753fc7` (machsmith-detector 0.1.0)
- profiles: `work/r3-profile/cqlite/A/partition_lookup`, `work/r3-profile/cqlite/B/partition_lookup`, `work/r3-profile/cqlite/C/partition_lookup`
- cases: 6; threshold 3.0% of a case in every profile
- findings with samples: 0 of 1228 static findings (1241 sites); shown hot: 0

No finding has any sample.

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r3-profile/cqlite/A/partition_lookup` | 598423 | 251872 | 105600 | 0 | 0 | 0 | 251844 | 25 | 0 | 0 | 3 | 0 | 0 | 0 | 217718 |
| `work/r3-profile/cqlite/B/partition_lookup` | 598155 | 260171 | 108621 | 0 | 0 | 0 | 260139 | 29 | 0 | 0 | 3 | 1 | 0 | 0 | 213343 |
| `work/r3-profile/cqlite/C/partition_lookup` | 597707 | 244369 | 96369 | 0 | 0 | 0 | 244332 | 37 | 0 | 0 | 0 | 0 | 0 | 0 | 226609 |

## Workload `read`

- binary: `work/r3-bins/cqlite/d2ae6d8d8f6d/read`, sha256 `fb6e0b121045919f3b265e0ced34de21054dcb28ee9a1bf43e81ec9fed8809eb`
- static half: `round3/results/detector/cqlite-d2ae6d8d/static.json`, sha256 `40e0e68fe110f050df2e9259099dcb855390310de15910b55daf97bd8c753fc7` (machsmith-detector 0.1.0)
- profiles: `work/r3-profile/cqlite/A/read`, `work/r3-profile/cqlite/B/read`, `work/r3-profile/cqlite/C/read`
- cases: 9; threshold 3.0% of a case in every profile
- findings with samples: 41 of 1228 static findings (1241 sites); shown hot: 0

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/reader/parsing/row_decoder/mod.rs:200` | `resolve_lookup` | entry | `&'a str` | `build` | 2.1943 | no | 0/9 | no | 15876/15876 | 6.3503 |
| 2 | `cqlite-core/src/schema/udt_registry.rs:102` | `UdtRegistry::udts` | get | `String` | `get_udt` | 1.1840 | no | 0/9 | no | 3835/3835 | 3.8299 |
| 3 | `cqlite-core/src/storage/sstable/reader/parsing/row_decoder/mod.rs:214` | `resolve_lookup` | get | `&'a str` | `build` | 0.7214 | no | 0/9 | no | 5565/5565 | 5.1422 |
| 4 | `cqlite-core/src/query/select_executor/predicate.rs:78` | `QueryRow::values` | get | `Arc<str>` | `evaluate_leaf` | 0.5874 | no | 0/9 | no | 3166/3166 | 2.6004 |
| 5 | `cqlite-core/src/query/select_executor/lookup.rs:162` | `seen` | insert | `Vec<u8>` | `classify_partition_lookup` | 0.3227 | no | 0/9 | no | 0/3329 | 2.1524 |
| 6 | `cqlite-core/src/schema/registry.rs:599` | `SchemaRegistry::schemas` | get | `String` | `find_schema_by_table` | 0.1029 | no | 0/9 | no | 1155/1155 | 4.1559 |
| 7 | `cqlite-core/src/storage/sstable/mod.rs:1409` | `table_readers` | contains_key | `String` | `fully_qualified_match` | 0.0545 | no | 0/9 | no | 597/597 | 2.6459 |
| 8 | `cqlite-core/src/storage/sstable/mod.rs:1382` | `table_readers` | get | `String` | `resolve_reader_list` | 0.0237 | no | 0/9 | no | 348/348 | 2.6459 |

(33 more findings with samples are in the JSON.)

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r3-profile/cqlite/A/read` | 914640 | 53266 | 26920 | 11237 | 0 | 0 | 6917 | 17783 | 0 | 17324 | 5 | 46 | 0 | 0 | 7588 |
| `work/r3-profile/cqlite/B/read` | 937030 | 69085 | 29603 | 11371 | 0 | 0 | 7637 | 18205 | 0 | 31869 | 3 | 57 | 0 | 0 | 7577 |
| `work/r3-profile/cqlite/C/read` | 911573 | 51473 | 26883 | 11448 | 0 | 0 | 6267 | 17698 | 0 | 16055 | 5 | 25 | 0 | 0 | 6849 |

## Workload `decode`

- binary: `work/r3-bins/cqlite/d2ae6d8d8f6d/decode`, sha256 `3e985c357bf80bd0eeda02f3ad24d272aefa74883cb1957daacd9186778757f7`
- static half: `round3/results/detector/cqlite-d2ae6d8d/static.json`, sha256 `40e0e68fe110f050df2e9259099dcb855390310de15910b55daf97bd8c753fc7` (machsmith-detector 0.1.0)
- profiles: `work/r3-profile/cqlite/A/decode`, `work/r3-profile/cqlite/B/decode`, `work/r3-profile/cqlite/C/decode`
- cases: 31; threshold 3.0% of a case in every profile
- findings with samples: 1 of 1228 static findings (1241 sites); shown hot: 0

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/reader/component_loading.rs:415` | `components` | insert | `unknown` | `detect_component_files` | 0.0000 | no | 0/31 | no | 1/1 | 0.0010 |

(One finding has samples: its rank is trivial.)

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r3-profile/cqlite/A/decode` | 3090758 | 216 | 68 | 1 | 0 | 0 | 0 | 157 | 0 | 23 | 35 | 1 | 0 | 0 | 0 |
| `work/r3-profile/cqlite/B/decode` | 3063160 | 238 | 67 | 0 | 0 | 0 | 0 | 192 | 0 | 10 | 36 | 0 | 0 | 0 | 0 |
| `work/r3-profile/cqlite/C/decode` | 3095214 | 230 | 69 | 0 | 0 | 0 | 0 | 163 | 0 | 24 | 43 | 0 | 0 | 0 | 0 |

