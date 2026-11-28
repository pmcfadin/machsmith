# Detector recall check (Task 4; spec section 9, D3-7 a, D3-19)

**Result: PASS**, at the second and last attempt the spec allows.

- First attempt (`86fbef7`, caller = the frame outside the *outermost* group frame): PASS, lowest
  share per case 59.90% to 67.46%.
- Review of that commit changed the caller rule before the freeze (D3-19): a sample is a group
  sample only when its *innermost* frame is a group frame, and the caller is the first frame that
  is not one. This file is the rerun under that rule, with the other review fixes. Nothing was
  adjusted after the rerun.

On CQLite at round 2's base `7f9abe36`, with round 2's two flat profiles of `partition_lookup`
(A, R2-000011; B, R2-000012), the detector must report the `.get` on `IndexData::key_lookup` in
`IndexReader::lookup_partition` and rank it first, "hot" meaning at least 3% of a case in both
profiles. It does: the finding `cqlite-core/src/storage/sstable/index_reader/mod.rs:287` is rank 1
and shown hot in all 6 cases. It is the only finding with a sample in this workload, so "first"
is a trivial ranking here: the check shows that the site is found and shown hot, not that the
ranking separates it from anything.

| case | lowest share, first attempt | lowest share, this run | this run, A / B | with library leaf frames (not counted), A / B |
|---|---|---|---|---|
| `cache_operations/borrow_trait_lookup` | 61.1164 | 37.8767 | 51.4051 / 37.8767 | 65.5374 / 61.1164 |
| `index_lookup_cold/position_0` | 59.8986 | 39.5577 | 50.3040 / 39.5577 | 68.4277 / 59.8986 |
| `index_lookup_warm/hot_keys` | 64.9285 | 47.6293 | 52.7862 / 47.6293 | 64.9285 / 70.8129 |
| `lookup_distribution/random_access` | 66.8550 | 42.0166 | 42.0166 / 46.2410 | 66.8550 / 69.1437 |
| `lookup_distribution/sequential_access` | 62.2621 | 44.5364 | 44.5364 / 45.6609 | 62.2621 / 67.3748 |
| `lookup_throughput/1000_lookups` | 67.4627 | 46.7709 | 47.5076 / 46.7709 | 67.4627 / 70.2417 |

All shares are percentages of the case's samples and are lower bounds. Every attributed sample of
the site matched its exact line (287); none came from a range, the function-level match or the
out-of-line rule. The drop from the first attempt is entirely the library helpers inlined into
hashing (`rotate_left`, `wrapping_add`, pointer reads, the slice comparison): under the new rule
an instruction whose innermost frame is one of those is not a group sample. With them added back
the share is the first attempt's, to the last digit.

No profile was recorded for this check and nothing was built in the CQLite worktree. The rules
(attribution, hot, ranking) are in `round3/detector/README.md`, "Hot half".

## Commands

Detector at the commit that adds this version of the file; run from
`/home/dev/projects/machsmith`, after `. round3/env.sh` and the release build of
`round3/detector`:

```sh
O=round3/results/detector/cqlite-7f9abe36
for w in partition_lookup read decode; do
  round3/detector/scan.sh work/cqlite-r2-wt/7f9abe366325 cqlite-core \
      work/r2-bins/7f9abe366325/$w work/r2-profile/A/$w work/r2-profile/B/$w --out $O
done
python3 -B round3/detector/hotjoin/report.py --top 8 \
    --expect $O/hot-partition_lookup.json IndexData::key_lookup get lookup_partition \
    $O/hot-partition_lookup.json $O/hot-read.json $O/hot-decode.json
```

The sections from "Workload `partition_lookup`" on are that last command's output; only the two
headings of `read` and `decode` and the words "Recall check" were edited. `scan.sh` for
`partition_lookup` was then run once more; `hot-partition_lookup.json` was byte-identical.

## Inputs

| input | path | sha256 |
|---|---|---|
| source tree | `work/cqlite-r2-wt/7f9abe366325` (CQLite `7f9abe3663254724439dbe71aff77bb93faa1c2d`, read-only worktree) | n/a |
| static half output | `round3/results/detector/cqlite-7f9abe36/static.json` | `3add3acf0908a84b444b9947a6f7460048098c30dcf7fdce1349551938590b1c` |
| bench binary | `work/r2-bins/7f9abe366325/partition_lookup` | `49e87a24603f36adb7bb1464ced722dafeb9aefb429b4e4fd2a87f892aeecbd0` |
| bench binary | `work/r2-bins/7f9abe366325/read` | `773f4a2e008777c473cb19a99cf0c6bf6ecd25b68f7ae82e99896b1e42396018` |
| bench binary | `work/r2-bins/7f9abe366325/decode` | `c617b96ad11897fc1dda725f17c5cd585214b4b9c458524a309a3cd0f1288d07` |
| profiles | `work/r2-profile/{A,B}/{partition_lookup,read,decode}` (the `.script` and `.mmap` files round 2's `profile.sh` wrote; A is R2-000011 for `partition_lookup`, B is R2-000012) | n/a |

The three binary hashes equal those in `round2/results/profile/binaries.json`, and each profile's
recorded build id equals its binary's (the join refuses to run otherwise). The static half's
counts on `cqlite-core` are unchanged (668 maps, 1163 sites, 228 unattributed, 1526 unresolved);
`static.json` changed because it now also lists access calls per function.

Outputs: `round3/results/detector/cqlite-7f9abe36/{static.json,hot-partition_lookup.json,hot-read.json,hot-decode.json}`.

## How to read the tables

- **score % (lower bound)**: the highest, over the cases, of the finding's lowest share across the
  two profiles. A share counts the samples the rule attributes to the finding and nothing else;
  the true share of the map operation is higher (README, "Limits of the hot half").
- **shown hot**: at least 3% of a case in both profiles on that lower bound. "no" means not shown
  hot; it does not mean the site is cold.
- **exact-line / attributed samples**: how many of the finding's attributed samples (all cases,
  both profiles) matched the line of the method name.
- **highest share with shared callees / with library leaf frames**: for information; neither is a
  bound and neither decides anything.
- The bucket table counts every group sample by where it went, then the samples outside the group
  that the join counts but does not attribute.
- The `read` and `decode` tables are round 2's base profiles put through the same command. They
  are here to show the join on workloads where the known site is not exercised; they are not
  round 3 results and are not cited as such.

## Workload `partition_lookup`

- binary: `work/r2-bins/7f9abe366325/partition_lookup`, sha256 `49e87a24603f36adb7bb1464ced722dafeb9aefb429b4e4fd2a87f892aeecbd0`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `3add3acf0908a84b444b9947a6f7460048098c30dcf7fdce1349551938590b1c` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/partition_lookup`, `work/r2-profile/B/partition_lookup`
- cases: 6; threshold 3.0% of a case in every profile
- findings with samples: 1 of 1152 static findings (1163 sites); shown hot: 1

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) | highest share with library leaf frames % (not counted) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/index_reader/mod.rs:287` | `IndexData::key_lookup` | get | `Arc<[u8]>` | `lookup_partition` | 47.6293 | yes | 6/6 | no | 527798/527798 | 65.5571 | 70.8129 |

(One finding has samples: its rank is trivial.)

Samples, summed over the cases of each profile. The first nine columns after `samples` are the group (`group_samples` and where each of its samples went); the last five are outside the group:

| profile | samples | group_samples | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | library leaf frames | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/partition_lookup` | 554577 | 330426 | 265443 | 0 | 0 | 0 | 9 | 0 | 64974 | 0 | 135271 | 0 | 0 | 0 | 49942 |
| `work/r2-profile/B/partition_lookup` | 596812 | 320870 | 262355 | 0 | 0 | 0 | 3 | 0 | 58510 | 2 | 161591 | 0 | 0 | 0 | 77175 |

**Recall check: PASS.** Rank 1 of 1 (a trivial ranking: no other finding has a sample) is `IndexData::key_lookup` `.get` in `lookup_partition` (cqlite-core/src/storage/sstable/index_reader/mod.rs:287), shown hot, score 47.6293 (lower bound).

## Workload `read` (round 2 base profiles, used for this check only: not a result)

- binary: `work/r2-bins/7f9abe366325/read`, sha256 `773f4a2e008777c473cb19a99cf0c6bf6ecd25b68f7ae82e99896b1e42396018`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `3add3acf0908a84b444b9947a6f7460048098c30dcf7fdce1349551938590b1c` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/read`, `work/r2-profile/B/read`
- cases: 9; threshold 3.0% of a case in every profile
- findings with samples: 33 of 1152 static findings (1163 sites); shown hot: 0

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) | highest share with library leaf frames % (not counted) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/reader/parsing/row_decoder/mod.rs:200` | `resolve_lookup` | entry | `&'a str` | `build` | 1.3668 | no | 0/9 | no | 5460/5461 | 3.8613 | 2.6438 |
| 2 | `cqlite-core/src/schema/udt_registry.rs:102` | `UdtRegistry::udts` | get | `String` | `get_udt` | 0.7334 | no | 0/9 | no | 1523/1523 | 2.2491 | 1.1467 |
| 3 | `cqlite-core/src/storage/sstable/reader/parsing/row_decoder/mod.rs:214` | `resolve_lookup` | get | `&'a str` | `build` | 0.6166 | no | 0/9 | no | 2823/2823 | 2.3866 | 1.0607 |
| 4 | `cqlite-core/src/query/select_executor/predicate.rs:78` | `QueryRow::values` | get | `Arc<str>` | `evaluate_leaf` | 0.5796 | no | 0/9 | no | 2345/2345 | 1.9643 | 1.1641 |
| 5 | `cqlite-core/src/query/select_executor/lookup.rs:162` | `seen` | insert | `Vec<u8>` | `classify_partition_lookup` | 0.2815 | no | 0/9 | no | 10/1862 | 1.3195 | 0.3274 |
| 6 | `cqlite-core/src/schema/registry.rs:599` | `SchemaRegistry::schemas` | get | `String` | `find_schema_by_table` | 0.0464 | no | 0/9 | no | 307/307 | 2.4405 | 0.1807 |
| 7 | `cqlite-core/src/storage/sstable/mod.rs:1384` | `table_readers` | get | `String` | `resolve_reader_list` | 0.0352 | no | 0/9 | no | 244/244 | 1.5168 | 0.0680 |
| 8 | `cqlite-core/src/storage/sstable/mod.rs:1411` | `table_readers` | contains_key | `String` | `fully_qualified_match` | 0.0310 | no | 0/9 | no | 283/283 | 1.5158 | 0.1689 |

(25 more findings with samples are in the JSON.)

Samples, summed over the cases of each profile. The first nine columns after `samples` are the group (`group_samples` and where each of its samples went); the last five are outside the group:

| profile | samples | group_samples | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | library leaf frames | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/read` | 915373 | 33302 | 7379 | 0 | 0 | 6399 | 2161 | 0 | 17356 | 7 | 29154 | 70 | 0 | 0 | 8479 |
| `work/r2-profile/B/read` | 914912 | 33616 | 7541 | 0 | 0 | 6585 | 2200 | 0 | 17283 | 7 | 29255 | 49 | 0 | 0 | 8230 |

## Workload `decode` (round 2 base profiles, used for this check only: not a result)

- binary: `work/r2-bins/7f9abe366325/decode`, sha256 `c617b96ad11897fc1dda725f17c5cd585214b4b9c458524a309a3cd0f1288d07`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `3add3acf0908a84b444b9947a6f7460048098c30dcf7fdce1349551938590b1c` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/decode`, `work/r2-profile/B/decode`
- cases: 31; threshold 3.0% of a case in every profile
- findings with samples: 1 of 1152 static findings (1163 sites); shown hot: 0

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) | highest share with library leaf frames % (not counted) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/reader/component_loading.rs:406` | `components` | insert | `unknown` | `detect_component_files` | 0.0000 | no | 0/31 | no | 1/1 | 0.0010 | 0.0010 |

(One finding has samples: its rank is trivial.)

Samples, summed over the cases of each profile. The first nine columns after `samples` are the group (`group_samples` and where each of its samples went); the last five are outside the group:

| profile | samples | group_samples | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | library leaf frames | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/decode` | 3115056 | 183 | 1 | 0 | 0 | 0 | 134 | 0 | 31 | 17 | 73 | 0 | 0 | 0 | 0 |
| `work/r2-profile/B/decode` | 3196030 | 201 | 0 | 0 | 0 | 0 | 153 | 0 | 21 | 27 | 70 | 2 | 0 | 0 | 0 |

