# Detector recall check (Task 4; spec section 9, D3-7 a, D3-19, D3-20)

**Result: PASS.** This is the third run of the check. All three passed; the caller rule was
changed between them, and this file reports each.

On CQLite at round 2's base `7f9abe36`, with round 2's two flat profiles of `partition_lookup`
(A, R2-000011; B, R2-000012), the detector must report the `.get` on `IndexData::key_lookup` in
`IndexReader::lookup_partition` and rank it first, "hot" meaning at least 3% of a case in both
profiles. In every run the finding `cqlite-core/src/storage/sstable/index_reader/mod.rs:287` is
rank 1 and shown hot in all 6 cases. It is the only finding with a sample in this workload, so
"first" is a trivial ranking: the check shows that the site is found and shown hot, not that the
ranking separates it from anything.

## The three runs

| run | commit | caller rule | why the rule changed | lowest share per case |
|---|---|---|---|---|
| 1 | `86fbef7` | group = any sample with a group frame; caller = the frame outside the **outermost** group frame | n/a (builder's first rule) | 59.90 to 67.46 |
| 2 | `445fb85` | group = samples whose **innermost** frame is a group frame; caller = first non-group frame outward (D3-19) | review, from synthetic fixtures: rule 1 credited closure bodies run inside `or_insert_with` to the map site, and lost lookups made by closures under `collect` or `fold` | 37.88 to 47.63 |
| 3 | this commit | as run 2, **plus** samples whose innermost frames are standard-library leaf code directly inside a group frame (D3-20) | owner ruling after run 2: the literal D3-19 rule also dropped `rotate_left`, `wrapping_add`, pointer reads and the slice comparison inlined into SipHash and the probe, which are hashing; D3-19 had named only user `Hash` / `PartialEq` bodies as its cost | 59.90 to 67.46 |

Run 3's rule was decided after seeing run 2's numbers on CQLite, the codebase the detector is
tuned on. The spec allows two attempts; the third run was authorised by the owner (D3-20) as a
rerun after a correction to a controller rule. No rule was changed after run 3.

Lowest share of the known site per case (percent of the case's samples, the minimum of profiles A
and B; a lower bound in every run):

| case | run 1 (`86fbef7`) | run 2 (`445fb85`) | run 3 (this commit) | run 3, A / B | run 3 with shared callees (not a bound), A / B |
|---|---|---|---|---|---|
| `cache_operations/borrow_trait_lookup` | 61.1164 | 37.8767 | 61.1164 | 65.5374 / 61.1164 | 81.7968 / 74.3797 |
| `index_lookup_cold/position_0` | 59.8986 | 39.5577 | 59.8986 | 68.4277 / 59.8986 | 84.2535 / 74.8838 |
| `index_lookup_warm/hot_keys` | 64.9285 | 47.6293 | 64.9285 | 64.9285 / 70.8129 | 85.4765 / 85.8433 |
| `lookup_distribution/random_access` | 66.8550 | 42.0166 | 66.8550 | 66.8550 / 69.1437 | 83.8483 / 84.6527 |
| `lookup_distribution/sequential_access` | 62.2621 | 44.5364 | 62.2621 | 62.2621 / 67.3748 | 83.5287 / 81.8978 |
| `lookup_throughput/1000_lookups` | 67.4627 | 46.7709 | 67.4627 | 67.4627 / 70.2417 | 84.0598 / 83.3589 |

Runs 1 and 3 agree to the last digit on this site: every one of its samples has either a group
frame or a library leaf helper innermost, and no closure or tree code runs inside this `get`. The
two rules differ elsewhere: on `read`, run 1 had 17,517 `no_site` and 36,400 `outside_tree`
samples (A and B together) against 16,945 and 35,283 in run 3; and they differ on the closure
cases of the test fixture.

In run 3 every attributed sample of the site matched its exact line (287); none came from a
range, the function-level match or the out-of-line rule (`hot_depends_on_inference` is false).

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

The sections from "Workload `partition_lookup`" on are that last command's output for run 3; only
the two headings of `read` and `decode` and the words "Recall check" were edited. `scan.sh` for
`partition_lookup` was then run once more; `hot-partition_lookup.json` was byte-identical. The
outputs of runs 1 and 2 are in git at `86fbef7` and `445fb85`, same paths.

## Inputs

| input | path | sha256 |
|---|---|---|
| source tree | `work/cqlite-r2-wt/7f9abe366325` (CQLite `7f9abe3663254724439dbe71aff77bb93faa1c2d`, read-only worktree) | n/a |
| static half output | `round3/results/detector/cqlite-7f9abe36/static.json` | `3add3acf0908a84b444b9947a6f7460048098c30dcf7fdce1349551938590b1c` |
| bench binary | `work/r2-bins/7f9abe366325/partition_lookup` | `49e87a24603f36adb7bb1464ced722dafeb9aefb429b4e4fd2a87f892aeecbd0` |
| bench binary | `work/r2-bins/7f9abe366325/read` | `773f4a2e008777c473cb19a99cf0c6bf6ecd25b68f7ae82e99896b1e42396018` |
| bench binary | `work/r2-bins/7f9abe366325/decode` | `c617b96ad11897fc1dda725f17c5cd585214b4b9c458524a309a3cd0f1288d07` |
| profiles | `work/r2-profile/{A,B}/{partition_lookup,read,decode}` (the `.script` and `.mmap` files round 2's `profile.sh` wrote; A is R2-000011 for `partition_lookup`, B is R2-000012) | n/a |
| detector binary | `work/target/r3-detector/release/machsmith-detector` | `e958d7692454b401e2320ca1b442fbfa6359461462e6e341c5e587898e199522` |
| symboliser binary | `work/target/r3-detector/release/machsmith-hotsym` | `8b16959a0f7190c83d9ee2592304f5b2509731a126a8995958b44232af909de4` |

The three bench binary hashes equal those in `round2/results/profile/binaries.json`, and each
profile's recorded build id equals its binary's (the join refuses to run otherwise). The static
half's counts on `cqlite-core` are 668 maps, 1163 sites, 228 unattributed, 1526 unresolved, as in
Task 3; `static.json` is the same file as in run 2.

Outputs: `round3/results/detector/cqlite-7f9abe36/{static.json,hot-partition_lookup.json,hot-read.json,hot-decode.json}`.

## How to read the tables

- **score % (lower bound)**: the highest, over the cases, of the finding's lowest share across the
  two profiles. A share counts the samples the rule attributes to the finding and nothing else;
  the true share of the map operation is higher (README, "Limits of the hot half").
- **shown hot**: at least 3% of a case in both profiles on that lower bound. "no" means not shown
  hot; it does not mean the site is cold.
- **exact-line / attributed samples**: how many of the finding's attributed samples (all cases,
  both profiles) matched the line of the method name.
- **highest share with shared callees**: for information; not a bound, decides nothing.
- The bucket table counts every group sample by where it went (`of which library leaf` is a
  breakdown of `group_samples`, not a further bucket), then the samples outside the group that the
  join counts but does not attribute.
- The `read` and `decode` tables are round 2's base profiles put through the same command. They
  are here to show the join on workloads where the known site is not exercised; they are not
  round 3 results and are not cited as such.

## Workload `partition_lookup`

- binary: `work/r2-bins/7f9abe366325/partition_lookup`, sha256 `49e87a24603f36adb7bb1464ced722dafeb9aefb429b4e4fd2a87f892aeecbd0`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `3add3acf0908a84b444b9947a6f7460048098c30dcf7fdce1349551938590b1c` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/partition_lookup`, `work/r2-profile/B/partition_lookup`
- cases: 6; threshold 3.0% of a case in every profile
- findings with samples: 1 of 1152 static findings (1163 sites); shown hot: 1

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/index_reader/mod.rs:287` | `IndexData::key_lookup` | get | `Arc<[u8]>` | `lookup_partition` | 67.4627 | yes | 6/6 | no | 762553/762553 | 85.8433 |

(One finding has samples: its rank is trivial.)

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/partition_lookup` | 554577 | 465697 | 135271 | 366041 | 0 | 0 | 0 | 13 | 0 | 99643 | 0 | 0 | 0 | 0 | 49942 |
| `work/r2-profile/B/partition_lookup` | 596812 | 482461 | 161591 | 396512 | 0 | 0 | 0 | 5 | 0 | 85941 | 3 | 0 | 0 | 0 | 77175 |

**Recall check: PASS.** Rank 1 of 1 (a trivial ranking: no other finding has a sample) is `IndexData::key_lookup` `.get` in `lookup_partition` (cqlite-core/src/storage/sstable/index_reader/mod.rs:287), shown hot, score 67.4627 (lower bound).

## Workload `read` (round 2 base profiles, used for this check only: not a result)

- binary: `work/r2-bins/7f9abe366325/read`, sha256 `773f4a2e008777c473cb19a99cf0c6bf6ecd25b68f7ae82e99896b1e42396018`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `3add3acf0908a84b444b9947a6f7460048098c30dcf7fdce1349551938590b1c` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/read`, `work/r2-profile/B/read`
- cases: 9; threshold 3.0% of a case in every profile
- findings with samples: 33 of 1152 static findings (1163 sites); shown hot: 0

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/reader/parsing/row_decoder/mod.rs:200` | `resolve_lookup` | entry | `&'a str` | `build` | 2.6001 | no | 0/9 | no | 10238/10242 | 5.7980 |
| 2 | `cqlite-core/src/schema/udt_registry.rs:102` | `UdtRegistry::udts` | get | `String` | `get_udt` | 1.1381 | no | 0/9 | no | 2332/2332 | 3.1680 |
| 3 | `cqlite-core/src/query/select_executor/predicate.rs:78` | `QueryRow::values` | get | `Arc<str>` | `evaluate_leaf` | 0.9688 | no | 0/9 | no | 3635/3635 | 2.9059 |
| 4 | `cqlite-core/src/storage/sstable/reader/parsing/row_decoder/mod.rs:214` | `resolve_lookup` | get | `&'a str` | `build` | 0.9549 | no | 0/9 | no | 4252/4252 | 3.2307 |
| 5 | `cqlite-core/src/query/select_executor/lookup.rs:162` | `seen` | insert | `Vec<u8>` | `classify_partition_lookup` | 0.3733 | no | 0/9 | no | 10/2494 | 1.7277 |
| 6 | `cqlite-core/src/schema/registry.rs:599` | `SchemaRegistry::schemas` | get | `String` | `find_schema_by_table` | 0.1313 | no | 0/9 | no | 1050/1050 | 3.1978 |
| 7 | `cqlite-core/src/storage/sstable/mod.rs:1411` | `table_readers` | contains_key | `String` | `fully_qualified_match` | 0.0883 | no | 0/9 | no | 674/674 | 2.0224 |
| 8 | `cqlite-core/src/storage/sstable/mod.rs:1384` | `table_readers` | get | `String` | `resolve_reader_list` | 0.0551 | no | 0/9 | no | 432/432 | 2.0224 |

(25 more findings with samples are in the JSON.)

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/read` | 915373 | 62456 | 29154 | 12430 | 0 | 0 | 8381 | 17665 | 0 | 23969 | 11 | 70 | 0 | 0 | 8479 |
| `work/r2-profile/B/read` | 914912 | 62871 | 29255 | 12764 | 0 | 0 | 8564 | 17618 | 0 | 23917 | 8 | 49 | 0 | 0 | 8230 |

## Workload `decode` (round 2 base profiles, used for this check only: not a result)

- binary: `work/r2-bins/7f9abe366325/decode`, sha256 `c617b96ad11897fc1dda725f17c5cd585214b4b9c458524a309a3cd0f1288d07`
- static half: `round3/results/detector/cqlite-7f9abe36/static.json`, sha256 `3add3acf0908a84b444b9947a6f7460048098c30dcf7fdce1349551938590b1c` (machsmith-detector 0.1.0)
- profiles: `work/r2-profile/A/decode`, `work/r2-profile/B/decode`
- cases: 31; threshold 3.0% of a case in every profile
- findings with samples: 1 of 1152 static findings (1163 sites); shown hot: 0

| rank | finding | map | method | key | function | score % (lower bound) | shown hot | hot cases | hot depends on inference | exact-line / attributed samples | highest share with shared callees % (not a bound) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `cqlite-core/src/storage/sstable/reader/component_loading.rs:406` | `components` | insert | `unknown` | `detect_component_files` | 0.0000 | no | 0/31 | no | 1/1 | 0.0010 |

(One finding has samples: its rank is trivial.)

Samples, summed over the cases of each profile. `group_samples` is the group; `of which library leaf` is the part of it whose innermost frames are standard-library helpers; the next eight columns say where each group sample went; the last four are outside the group:

| profile | samples | group_samples | of which library leaf | attributed_to_sites | unattributed | unresolved | no_site | outside_tree | no_line | shared_callee | no_caller | no debug info | unknown symbol | script lines not parsed | libc memcmp/bcmp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `work/r2-profile/A/decode` | 3115056 | 256 | 73 | 1 | 0 | 0 | 0 | 183 | 0 | 43 | 29 | 0 | 0 | 0 | 0 |
| `work/r2-profile/B/decode` | 3196030 | 271 | 70 | 0 | 0 | 0 | 1 | 199 | 0 | 31 | 40 | 2 | 0 | 0 | 0 |

