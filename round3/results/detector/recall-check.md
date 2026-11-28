# Detector recall check (Task 4; spec section 9, D3-7 a)

**Result: PASS**, at the first attempt of the join rule (no second attempt was used).

On CQLite at round 2's base `7f9abe36`, with round 2's two flat profiles of `partition_lookup`
(A, R2-000011; B, R2-000012), the detector must report the `.get` on `IndexData::key_lookup` in
`IndexReader::lookup_partition` and rank it first, "hot" meaning at least 3% of a case in both
profiles. It does: the finding `cqlite-core/src/storage/sstable/index_reader/mod.rs:287` is rank 1
of 1, hot in all 6 cases, lowest share per case 59.90% to 67.46%.

No profile was recorded for this check and nothing was built in the CQLite worktree. The rules
(attribution, hot, ranking) are in `round3/detector/README.md`, "Hot half". The same scan was run
over round 2's `read` and `decode` profiles A and B; their tables are below, as found.

## Commands

Detector at the commit that adds this file; run from `/home/dev/projects/machsmith`, after
`. round3/env.sh` and the release build of `round3/detector`:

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

The tables below are that last command's output, unedited. `scan.sh` for `partition_lookup` was run
twice; the two `hot-partition_lookup.json` were byte-identical.

## Inputs

| input | path | sha256 |
|---|---|---|
| source tree | `work/cqlite-r2-wt/7f9abe366325` (CQLite `7f9abe3663254724439dbe71aff77bb93faa1c2d`, read-only worktree) | n/a |
| static half output | `round3/results/detector/cqlite-7f9abe36/static.json` | `8821886cd1b6fc7fc4ec646d52eded3b555b5ce4abcf1607fdcfbf10016acdb4` |
| bench binary | `work/r2-bins/7f9abe366325/partition_lookup` | `49e87a24603f36adb7bb1464ced722dafeb9aefb429b4e4fd2a87f892aeecbd0` |
| bench binary | `work/r2-bins/7f9abe366325/read` | `773f4a2e008777c473cb19a99cf0c6bf6ecd25b68f7ae82e99896b1e42396018` |
| bench binary | `work/r2-bins/7f9abe366325/decode` | `c617b96ad11897fc1dda725f17c5cd585214b4b9c458524a309a3cd0f1288d07` |
| profiles | `work/r2-profile/{A,B}/{partition_lookup,read,decode}` (the `.script` and `.mmap` files round 2's `profile.sh` wrote; A is R2-000011 for `partition_lookup`, B is R2-000012) | n/a |

The three binary hashes equal those in `round2/results/profile/binaries.json`. The static half's
counts on `cqlite-core` are unchanged from Task 3 (668 maps, 1163 sites, 228 unattributed, 1526
unresolved).

Outputs: `round3/results/detector/cqlite-7f9abe36/{static.json,hot-partition_lookup.json,hot-read.json,hot-decode.json}`.

## How to read the tables

- **score %**: the highest, over the cases, of the finding's lowest share across the two profiles.
  A share counts only samples attributed to the finding with certainty (inlined into the caller's
  line, or in an out-of-line function with one live caller).
- **highest upper bound %**: the largest share the finding would have in any case and profile if
  every shared out-of-line function it is a candidate for were all its own. Not used for "hot".
- The bucket table counts every sample whose inline chain has a hashing or hash-table frame
  (`group_samples`) by where it went. `libc memcmp/bcmp` is outside the group: counted, never
  attributed.

## Workload `partition_lookup`

- binary: `work/r2-bins/7f9abe366325/partition_lookup`, sha256 `49e87a24603f36adb7bb1464ced722dafeb9aefb429b4e4fd2a87f892aeecbd0`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `8821886cd1b6fc7fc4ec646d52eded3b555b5ce4abcf1607fdcfbf10016acdb4` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/partition_lookup`, `work/r2-profile/B/partition_lookup`
- cases: 6; threshold 3.0% of a case in every profile
- findings with samples: 1 of 1152 static findings (1163 sites); hot: 1

| rank | finding | map | method | key | function | score % | hot | hot cases | highest upper bound % |
|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/index_reader/mod.rs:287` | `IndexData::key_lookup` | get | `Arc<[u8]>` | `lookup_partition` | 67.4627 | yes | 6/6 | 85.8433 |

Samples, summed over the cases of each profile:

| profile | samples | group_samples | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/partition_lookup` | 554577 | 465702 | 366041 | 0 | 0 | 0 | 18 | 0 | 99643 | 0 | 49942 |
| `work/r2-profile/B/partition_lookup` | 596812 | 482462 | 396512 | 0 | 0 | 0 | 6 | 0 | 85941 | 3 | 77175 |

**Recall check: PASS.** Rank 1 is `IndexData::key_lookup` `.get` in `lookup_partition` (cqlite-core/src/storage/sstable/index_reader/mod.rs:287), hot, score 67.4627.

## Workload `read`

- binary: `work/r2-bins/7f9abe366325/read`, sha256 `773f4a2e008777c473cb19a99cf0c6bf6ecd25b68f7ae82e99896b1e42396018`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `8821886cd1b6fc7fc4ec646d52eded3b555b5ce4abcf1607fdcfbf10016acdb4` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/read`, `work/r2-profile/B/read`
- cases: 9; threshold 3.0% of a case in every profile
- findings with samples: 33 of 1152 static findings (1163 sites); hot: 0

| rank | finding | map | method | key | function | score % | hot | hot cases | highest upper bound % |
|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/reader/parsing/row_decoder/mod.rs:200` | `resolve_lookup` | entry | `&'a str` | `build` | 2.6001 | no | 0/9 | 5.7980 |
| 2 | `cqlite-core/src/schema/udt_registry.rs:102` | `UdtRegistry::udts` | get | `String` | `get_udt` | 1.1381 | no | 0/9 | 3.1680 |
| 3 | `cqlite-core/src/query/select_executor/predicate.rs:78` | `QueryRow::values` | get | `Arc<str>` | `evaluate_leaf` | 0.9688 | no | 0/9 | 2.9059 |
| 4 | `cqlite-core/src/storage/sstable/reader/parsing/row_decoder/mod.rs:214` | `resolve_lookup` | get | `&'a str` | `build` | 0.9549 | no | 0/9 | 3.2307 |
| 5 | `cqlite-core/src/query/select_executor/lookup.rs:162` | `seen` | insert | `Vec<u8>` | `classify_partition_lookup` | 0.3733 | no | 0/9 | 1.7286 |
| 6 | `cqlite-core/src/schema/registry.rs:599` | `SchemaRegistry::schemas` | get | `String` | `find_schema_by_table` | 0.1313 | no | 0/9 | 3.1978 |
| 7 | `cqlite-core/src/storage/sstable/mod.rs:1411` | `table_readers` | contains_key | `String` | `fully_qualified_match` | 0.0883 | no | 0/9 | 2.0224 |
| 8 | `cqlite-core/src/storage/sstable/mod.rs:1384` | `table_readers` | get | `String` | `resolve_reader_list` | 0.0551 | no | 0/9 | 2.0224 |

(25 more findings with samples are in the JSON.)

Samples, summed over the cases of each profile:

| profile | samples | group_samples | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/read` | 915373 | 63176 | 12431 | 0 | 0 | 8657 | 18105 | 0 | 23972 | 11 | 8479 |
| `work/r2-profile/B/read` | 914912 | 63848 | 12765 | 0 | 0 | 8860 | 18295 | 0 | 23918 | 10 | 8230 |

## Workload `decode`

- binary: `work/r2-bins/7f9abe366325/decode`, sha256 `c617b96ad11897fc1dda725f17c5cd585214b4b9c458524a309a3cd0f1288d07`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `8821886cd1b6fc7fc4ec646d52eded3b555b5ce4abcf1607fdcfbf10016acdb4` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/decode`, `work/r2-profile/B/decode`
- cases: 31; threshold 3.0% of a case in every profile
- findings with samples: 1 of 1152 static findings (1163 sites); hot: 0

| rank | finding | map | method | key | function | score % | hot | hot cases | highest upper bound % |
|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/reader/component_loading.rs:406` | `components` | insert | `unknown` | `detect_component_files` | 0.0000 | no | 0/31 | 0.0010 |

Samples, summed over the cases of each profile:

| profile | samples | group_samples | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/decode` | 3115056 | 274 | 1 | 0 | 0 | 0 | 198 | 0 | 43 | 32 | 0 |
| `work/r2-profile/B/decode` | 3196030 | 288 | 0 | 0 | 0 | 1 | 215 | 0 | 31 | 41 | 0 |

