# Rule: type-string-parse-per-decoded-value

Hot spot H2 of CQLite's `decode` workload (`round3/results/profile/cqlite/HOTSPOTS.md`; round 2's
H2, `round2/DECISIONS.md` R22). Round 3, slot 1 (spec section 7). Pre-registered: this file is
committed before branch `r3/type-string-parse-per-decoded-value` has any code. Ledger ids refer to
`round3/results/ledger.jsonl`. Source paths are relative to `cqlite-core/` at the round 3 base
`d2ae6d8d8f6d` (`work/cqlite-r3-wt/d2ae6d8d8f6d/`).

## Pattern

A value decoder is handed the column's CQL type as a string with every value. For each value it
parses the string into a type tree, converts the tree into a second tree that selects the decode
routine, decodes, and drops both trees. The type is fixed for the column, so every value after the
first repeats work whose result was already known.

Here: `SSTableReader::parse_value_with_schema_type(&self, value_data, data_type: &str)`
(`src/storage/sstable/reader/parsing/value_parsing.rs:427`) starts with
`ComparatorType::from_data_type(data_type)?` (line 433). That call is
`CqlType::parse` (`src/schema/cql_type_parser.rs:94`) followed by `ComparatorType::from_cql_type`
(`src/types/comparator.rs:125`). Per value, for a primitive type name, `parse_with_depth`
(`cql_type_parser.rs:103`) does:

- a whitespace trim (line 111);
- five case-insensitive prefix tests (`frozen<`, `list<`, `set<`, `map<`, `tuple<`);
- the vector probe `cql_vector_kind` (line 203), which trims again and scans the leading identifier
  (`split_leading_identifier`, `src/schema/vector_type.rs:186`);
- `to_lowercase()` into a new `String` and up to 24 string compares (line 212);
- a second `to_lowercase()` into another `String` and a second run of compares (line 253);
- then `from_cql_type` builds a `ComparatorType`, the caller matches on it, and both values are
  dropped.

For a collection type the same is done once per node of the type (`list<int>` is two nodes), with a
`Box` per child in each tree.

## Precondition

The rule applies when both hold:

1. the decode entry is called more than once with a type string it has already resolved (same
   bytes), and
2. resolving the string is a pure function of the string: `from_data_type` consults no registry and
   no reader state (`comparator.rs:201-208`; the bench's own header says the same,
   `benches/decode_bench.rs` "UDT note").

In the `decode` bench (1) holds by construction: each `decode/type_*` case decodes one fixed
buffer with one fixed type string per iteration (`benches/decode_bench.rs:404-409`), and the two
row cases cycle through 20 and 10 fixed `(type, bytes)` pairs (lines 416-458, 518-527). How often
it holds is what the probe counts (P-probe below).

## Detection

- **Source:** a function that takes a type name or type expression as `&str` and calls a parser
  (`parse`, `from_str`, `from_type_string`, `from_data_type`) on it before doing per-value work,
  reached from a per-value or per-cell loop; or `to_lowercase()` / `trim()` on a schema string in
  such a function.
- **MIR:** a call to `CqlType::parse` (or any `fn(&str) -> Result<TypeTree>`) whose argument is a
  function parameter or a field of a schema struct, in a function reached from a decode loop, with
  the result dropped in the same function.
- **Machine code:** in the profile, a string parser's physical function, `str::to_lowercase`,
  `str::trim_matches` and inlined `[u8]` equality against `.rodata` names together hold a large
  share of a workload that is supposed to decode bytes; `malloc`/`free` pairs per call in a path
  that returns a fixed-width value.

## Evidence

Flat profiles A, B, C of `decode` at `d2ae6d8d8f6d`: R3-000009, R3-000010, R3-000011. The group is
R22's six physical functions, written down in round 2 and so before round 3's profile B
(`round3/h2_group.py`, output `round3/results/profile/cqlite/h2-group-decode.json`).

- **Group share of the workload: 66.99 (A) / 66.28 (B) / 69.15 (C); lowest 66.28; confirmed**
  (at least 3% in all three; `round3/results/profile/cqlite/hotspots.json`).
- Members, by leaf physical function (`h2-group-decode.json`):

| member | A | B | C |
|---|---|---|---|
| `CqlType::parse_with_depth` | 33.79 | 32.91 | 37.84 |
| `SSTableReader::decode_value_for_bench` | 21.66 | 21.07 | 22.15 |
| `str::to_lowercase` | 4.52 | 4.73 | 3.88 |
| `vector_type::split_leading_identifier` | 3.24 | 3.42 | 2.09 |
| `ComparatorType::from_cql_type` | 2.47 | 2.57 | 2.41 |
| `str::trim_matches` | 1.32 | 1.57 | 0.79 |

- By inlined function (`top_self` in `round3/results/profile/cqlite/{A,B,C}/decode.json`):
  `equal_same_length` (the name compares, mostly inside `parse_with_depth`) 20.06 / 21.08 / 23.37;
  `<Result<ComparatorType, Error> as Try>::branch` 18.59 / 18.42 / 19.26, with physical homes
  `decode_value_for_bench` and `from_cql_type`; `CqlType::parse_with_depth` itself
  11.28 / 9.35 / 12.64.
- `decode_value_for_bench` is a one-line forwarder (`reader/parsing/bench_shim.rs:24`); its samples
  are `parse_value_with_schema_type` inlined into it. Most of its 21 to 22 points are the
  `Try::branch` frame above, that is, the `?` at `value_parsing.rs:433` that takes the
  `ComparatorType` out of the returned `Result`. Whether those samples are the cost of moving and
  dropping the comparator or skid from the call that returns it was **not established**: no
  disassembly or annotated profile was read for this entry.
- Outside the group and not counted in it: the allocator bucket, 5.40 / 6.14 / 4.07 of the workload
  (`HOTSPOTS.md`), which includes the two lower-cased `String`s and the `Box`es of the type trees,
  and also the allocations of the decoded `Value`s.
- Round 2, for context only (older base `7f9abe36`, not used in any number below): 64.31 / 61.12 /
  69.63 (R2-000011, R2-000012, R2-000014 in `round2/results/ledger.jsonl`).

## Target workload and target cases

Workload `decode` (bench target `decode`, `benches/decode_bench.rs`, 31 cases). Target cases by the
mechanical rule only (spec section 6): the group's share is at least 3% in A, B and C. That is
**30 of 31 cases**, exactly `target_cases` of group `H2` in `hotspots.json`, written to
`round3/results/targets/type-string-parse-per-decoded-value.json`. The one case left out is
`decode/vint_decode` (0.002 / 0.005 / 0.002; it never calls the decode entry). No call-site
narrowing is used.

Per-case group share (`h2-group-decode.json`), sorted by lowest:

| case | A | B | C | lowest |
|---|---|---|---|---|
| `decode/wide_row_primitives` | 88.06 | 85.51 | 86.32 | 85.51 |
| `decode/type_double` | 80.59 | 81.74 | 81.99 | 80.59 |
| `decode/type_float` | 79.69 | 79.33 | 78.91 | 78.91 |
| `decode/type_counter` | 78.43 | 79.93 | 80.46 | 78.43 |
| `decode/type_boolean` | 78.26 | 84.52 | 80.74 | 78.26 |
| `decode/type_bigint` | 78.15 | 82.59 | 81.85 | 78.15 |
| `decode/type_date` | 80.47 | 77.16 | 80.36 | 77.16 |
| `decode/type_timestamp` | 78.84 | 76.13 | 80.03 | 76.13 |
| `decode/type_tinyint` | 75.59 | 83.81 | 77.67 | 75.59 |
| `decode/type_timeuuid` | 83.44 | 75.58 | 82.32 | 75.58 |
| `decode/type_smallint` | 75.10 | 80.44 | 83.16 | 75.10 |
| `decode/type_uuid` | 80.22 | 72.71 | 80.80 | 72.71 |
| `decode/text_heavy` | 73.65 | 73.31 | 72.06 | 72.06 |
| `decode/type_int` | 71.25 | 79.95 | 79.10 | 71.25 |
| `decode/type_time` | 76.98 | 70.16 | 76.88 | 70.16 |
| `decode/type_blob` | 67.92 | 70.89 | 69.01 | 67.92 |
| `decode/type_duration` | 72.32 | 67.02 | 80.55 | 67.02 |
| `decode/type_ascii` | 67.60 | 66.90 | 71.65 | 66.90 |
| `decode/type_text` | 65.56 | 71.18 | 70.46 | 65.56 |
| `decode/type_varchar` | 71.76 | 65.29 | 70.35 | 65.29 |
| `decode/type_decimal` | 68.95 | 62.78 | 74.53 | 62.78 |
| `decode/type_tuple` | 60.15 | 64.92 | 64.00 | 60.15 |
| `decode/type_varint` | 67.82 | 59.55 | 71.49 | 59.55 |
| `decode/type_udt` | 63.11 | 59.30 | 60.92 | 59.30 |
| `decode/type_inet` | 60.43 | 56.14 | 61.96 | 56.14 |
| `decode/type_set` | 56.30 | 53.65 | 62.58 | 53.65 |
| `decode/type_list` | 54.85 | 51.69 | 56.76 | 51.69 |
| `decode/type_map` | 46.93 | 46.91 | 49.13 | 46.91 |
| `decode/type_frozen` | 36.98 | 37.17 | 37.60 | 36.98 |
| `decode/type_json` | 37.31 | 29.39 | 40.26 | 29.39 |

Null: none yet. The ledger has no round 3 null (records R3-000001 to R3-000014 are tests and
profiles), so `b` and `T` for this target set are not known. With 30 target cases the protocol
session count is 20 (spec section 6, D3-4). `T` is at least 0.05, so `1 − T` is at most 0.95.

## Fix sketch (words only)

Resolve a type string to its decode routine once, not once per value. Two routes that keep every
signature on the path, in order of preference:

1. **No-allocation direct resolution for the common case.** Before the general parser runs, match
   the type string as given against the exact lower-case primitive names the parser accepts and
   produce the same `ComparatorType` the full path would, with no `String`, no prefix tests and no
   vector probe. Anything else (upper or mixed case, surrounding whitespace, `<`, a custom or UDT
   name) takes today's path unchanged. This removes the repeated work in 23 of the 30 target cases (the 21
   primitive `type_*` cases and the two row cases); the six collection cases and `type_json` still
   parse.
2. **A private memo of resolved type strings** owned by the reader (or by the decode module):
   string in, shared resolved comparator out; a miss runs today's path and stores the result.
   This covers collection types as well. Its per-value cost is one short-string lookup, and because
   the entry takes `&self` it needs interior mutability that is safe across threads.

Either way the result for every input must be identical to today's, including every error and its
message, the `Custom` fall-through arm, the `udt:` arm, alias names (`bool`, `integer`, `long`) and
the nesting-depth refusals. No inference from value bytes (CQLite's no-heuristics rule).

What the fix cannot do: hoist the parse out of the loop. The loop is in the bench and in the
caller; the entry is handed a `&str` each time and must turn it into a decode routine each time.
Some per-value work on the string therefore remains (see P-share, low end).

## Public API

Items on the path, and what each allows:

| item | visibility | consequence |
|---|---|---|
| `SSTableReader::decode_value_for_bench(&self, &[u8], &str) -> Result<Value>` (`bench_shim.rs:24`) | `pub`, `#[doc(hidden)]`, only under feature `bench-internals` | the bench calls it; signature and "forwards verbatim" contract stay; the fix does not edit it or anything under `benches/` |
| `SSTableReader` (`reader/types.rs:245`) | `pub` struct, all fields `pub(crate)` | a private field may be added (route 2) |
| `parse_value_with_schema_type`, `parse_column_value_enhanced` (`value_parsing.rs:427`, `:379`) | `pub(in crate::storage::sstable::reader)` | internal; free to change, but the shim forwards `&str`, so the `&str` parameter stays in practice |
| `ComparatorType::from_data_type`, `from_type_string`, `from_cql_type` (`comparator.rs:207`, `:201`, `:125`) | `pub` methods of a `pub` enum in `pub mod types` | signatures and results stay; a private helper may sit beside them |
| `ComparatorType` (`comparator.rs:19`) | `pub` enum, derives `Serialize`/`Deserialize` | no new variant, no changed variant |
| `CqlType::parse` (`cql_type_parser.rs:94`) and `CqlType` (`schema/mod.rs:260`) | `pub` fn, `pub` enum in `pub mod schema` | signature, accepted inputs, results and errors stay; no new variant |
| `CqlType::parse_with_depth` (`cql_type_parser.rs:103`) | private | free to change, results identical |
| `vector_type::cql_vector_kind` (`vector_type.rs:122`), `split_leading_identifier` (`:186`) | `pub(crate)`, private | free to change, results identical |
| `schema::Column::data_type: String` (`schema/mod.rs:243`) | `pub` field of a `pub` struct | keeps its type; no field may be added to `Column` to carry a parsed type |

A route that stores the parsed type in the schema, or changes the entry to take a parsed type, is a
public-API change (a proposal, spec section 3), not this rule.

## What a win would and would not mean

The bench entry is a verbatim forwarder to production code, so the per-value parse is in CQLite and
not written by the bench. But how much it matters outside this bench is not shown by this bench:

- The only production caller of `parse_value_with_schema_type` is `parse_column_value_enhanced`
  (`value_parsing.rs:397`), reached from two loops in `reader/parsing/block_entries.rs`: line 424
  (after the state-machine route and the `V5CompressedLegacy` route have both returned, lines
  193-225 and 228-321) and line 777 (`parse_block_entries_legacy`, also the state machine's fall-back for a
  remainder, line 604). That is the legacy / fall-back block path, not the path the `read` workload
  times.
- In `read`, `CqlType::parse_with_depth` is not among the 40 largest functions of A, B or C
  (`round3/results/profile/cqlite/{A,B,C}/read.json`, `top_self`); it appears there only as one of
  several physical homes of `equal_same_length` (3.59 / 2.08 / 3.59 summed over all homes). Its
  share of `read` as a physical function was not computed.
- The bench calls the entry with the same string back to back and skips what the production caller
  does first for each value (a column-name search through the schema). So the bench shows the
  parse at its largest possible share.

A WON verdict here is a result for the `decode` bench's entry: "the block-path value decode entry,
called with a type string, got faster". It is not a claim about reads of real SSTables; the `read`
cross-check says whether anything moved there.

## P-share

Ratio per case ≈ `1 − s·f`, with `s` the group's **lowest** share of that case over A, B and C
(`target_case_lowest` in `hotspots.json`, R3-000009 to R3-000011) and `f` the fraction of the group
the fix removes. The verdict statistic is the geometric mean over the 30 target cases. A share is
an upper bound on the gain: `f` = 1 would mean the group costs nothing afterwards.

Assumed `f`, one value for all cases:

- **High, `f` = 0.95.** All six functions' work goes (they are parse, lower-casing, the vector
  probe, the type-tree conversion and the comparator's hand-over) except 5% of the group that stays
  as the direct name match or memo lookup. 5% is an assumption; nothing measures it yet.
- **Low, `f` = 0.61.** Two things stay. (a) The `Try::branch` frame, 18.59 / 18.42 / 19.26 points
  of the workload (R3-000009, R3-000010, R3-000011): if it is the cost of handing over and dropping
  a comparator per value, a fix still pays it. (b) Of the rest, 15% stays as the cost of the
  replacement lookup (a short-string hash, a thread-safe read and a compare; an assumption). Per
  profile: (66.99 − 18.59) × 0.85 / 66.99 = 0.614; (66.28 − 18.42) × 0.85 / 66.28 = 0.614;
  (69.15 − 19.26) × 0.85 / 69.15 = 0.613. Taken as 0.61.

Arithmetic (per-case `1 − s·f` with the table's "lowest" column, then the geometric mean of the 30):

| `f` | geometric mean | lowest case ratio | highest case ratio |
|---|---|---|---|
| 0.61 | 0.5896 | 0.478 (`wide_row_primitives`, 1 − 0.8551 × 0.61) | 0.821 (`type_json`, 1 − 0.2939 × 0.61) |
| 0.95 | 0.3505 | 0.188 (`wide_row_primitives`) | 0.721 (`type_json`) |

- **P-share: predicted ratio (candidate / base, geometric mean over the 30 target cases)
  0.35 to 0.59.**
- Check with the workload's lowest share alone (66.28, R3-000010): 1 − 0.6628 × 0.95 = 0.370 and
  1 − 0.6628 × 0.61 = 0.596. The per-case form is the prediction; this line only shows the two
  agree.
- The highest share (69.15) is not used anywhere.
- `1 − T` is at most 0.95 (no null yet). The whole range is below it, so the rule is attempted.

Not predicted, and named now so it is not explained afterwards:

- Allocator time is outside the group (lowest 4.07 of the workload, R3-000011). The fix removes
  some of it (two `String`s per primitive value, the trees' `Box`es). If the result is below 0.35,
  P-share did not hold, and this is the first suspect.
- `f` is the same for every case. Collection cases (`list`, `set`, `map`, `tuple`, `udt`, `frozen`)
  parse more nodes per value, and route 1 of the fix sketch does not cover them at all; a fix by
  route 1 only would leave those six cases near 1 and land above the range's middle.
- If the fix agent uses route 1 only, `type_json` (`"json"`, the `Custom` fall-through) is also
  untouched.

## P-probe

**Filled on 2026-12-02 from counter readings, before any fix code exists.** The counters were read
by hand, one process per target case (`round3/results/probe/type-string-parse-per-decoded-value/counters.json`,
probe branch `r3-probe/type-string-parse-per-decoded-value` at `22ac5e205b54`, binary sha256
`ec432d62…b189`). The kind `probe` timing screen (5 sessions) had not run when this was written; its
ledger id is appended under "Outcome" when it has. The readings are counts, not timings, and do not
depend on that screen. The section below this paragraph down to "Proposed counters" replaces the
placeholder that stood here in commit `904051f`; nothing else in the entry is changed.

Readings per decoded value in each case's timed loop (set-up baseline subtracted; all exact integers):

| cases | `seen_before` / `decode_values` | `parse_nodes` | `lowercase_allocs` | `exact_primitive` |
|---|---|---|---|---|
| 23 cases (21 primitive `type_*`, `wide_row_primitives`, `text_heavy`) | 1.0 | 1 | 2 | 1.0 |
| `type_json` | 1.0 | 1 | 2 | 0 |
| `type_list`, `type_set` | 1.0 | 2 | 2 | 0 |
| `type_frozen` | 1.0 | 3 | 2 | 0 |
| `type_map`, `type_tuple` | 1.0 | 3 | 4 | 0 |
| `type_udt` | 1.0 | 4 | 6 | 0 |

`type_string_distinct` is 28 for the whole process, all from set-up.

**P-probe range: ratio 0.35 to 0.59**, the same as P-share. `h` = 1.0 in all 30 target cases, so
`f_probe = h × f = f` with the same two `f` (0.95 and 0.61). The probe confirms the assumption
P-share made and adds nothing to it: in this bench every value repeats a type string by
construction. What the counters add is a split P-share did not have: a fix that only matches
primitive names directly reaches 23 of the 30 cases and none of the other 7; a memo reaches all 30.
The counters do not measure the cost of the replacement lookup, which is what separates the two
ends of the range.

Proposed counters (`round3/probe/probe_counters.rs`; all in `cqlite-core/src`, none in `benches/`):

| counter | where | what it counts |
|---|---|---|
| `decode_values` | entry of `parse_value_with_schema_type` (`value_parsing.rs:427`) | values decoded through a type string; the denominator for everything else |
| `type_string_seen_before` | same place, before line 433 | values whose type string is byte-equal to one this process already resolved (a probe-only set of seen strings). This is precondition 1 |
| `type_string_distinct` | same place | first sightings, so `decode_values = seen_before + distinct`; says how small a memo would be |
| `type_string_exact_primitive` | same place | values whose type string is byte-equal to one of the lower-case primitive names matched at `cql_type_parser.rs:253-275`; the share fix route 1 can serve |
| `type_parse_nodes` | entry of `CqlType::parse_with_depth` (`cql_type_parser.rs:103`) | parser invocations including recursion; `type_parse_nodes / decode_values` is nodes parsed per value |
| `type_lowercase_allocs` | the two `to_lowercase()` calls (`cql_type_parser.rs:212`, `:253`) | `String`s built per value only to compare names |

How the range would follow: `h = type_string_seen_before / decode_values` replaces the assumption
"every parse is a repeat" (P-share used `h` = 1), so `f_probe = h × f` with the same low and high
`f`; `type_string_exact_primitive / decode_values` bounds what route 1 alone can remove. Two limits,
stated in advance:

- The referee runs the whole bench in each session, so counters are totals over all 31 cases,
  weighted by Criterion's iteration counts (`round3/probe/README.md`, "Reading the numbers").
  Per-case readings need the by-hand run that README describes. `decode/vint_decode` does not reach
  any of these counters.
- Counting cannot measure the cost of the replacement lookup (the 5% and 15% above). The probe
  tightens `h`, not that. In this bench `h` is expected to be within a few parts per million of 1,
  by the bench's construction, so P-probe is expected to differ little from P-share; that would be
  a statement about the bench, not support for the rule.
- The seen-strings set adds work, so the probe binary should be slower, never faster. A probe
  screen below `1 − T` would mean it removed work and counts as a fix attempt (plan, Phase C step 1).

## Falsifier

- **The rule does not pay** if the confirmation on the 30 target cases is not WON (TIED, LOST or
  INCONCLUSIVE), or if a cross-check on `read` or `partition_lookup` flags a REGRESSION
  (`docs/rules/README.md`, "Paid off").
- **P-share is wrong** if the confirmed point ratio is outside 0.35 to 0.59. Above 0.59: less of
  the group was removable than assumed (the replacement lookup costs more than 15% of what it
  replaces, or the fix served only primitive names). Below 0.35: the gain came from outside the
  group (allocator), and the share was not the bound it was taken to be.
- **The pattern is misdescribed** if the probe reads `type_string_seen_before / decode_values` well
  below 1 on the target cases (the entry is not being handed repeated strings), or
  `type_parse_nodes / decode_values` below 1 (values decoded without a parse).
- A ratio above `1 − T` with the group still present in a profile of the candidate would mean the
  fix did not remove the repeated parse; that is a failed attempt, not evidence against the rule.

## Outcome

(appended after the confirmation run)

### Probe timing run (appended 2026-12-03; R3-000017)

- Kind `probe`, 5 sessions, probe binary `22ac5e205b54` against the base. In every session
  `type_string_seen_before / decode_values` read 0.99999998 (28 distinct type strings over about
  1.27 to 1.29 billion decoded values) and `type_parse_nodes / decode_values` read 1.157 to 1.159.
  Neither "pattern is misdescribed" condition is met. P-probe stays 0.35 to 0.59.
- The probe binary was slower than the base in every case (point ratios 1.14 to 1.70 on the 30
  target cases), so it removed no work and is not a fix attempt.

### Screens (appended 2026-12-03; null R3-000016, T 0.0549)

- Attempt 1 (`8687c54d7df3`): 0.5276 (0.5147 to 0.5449), R3-000018.
- Attempt 2 (`1d5bb6174f19`): 0.6070 (0.6054 to 0.6087), R3-000019. Chosen under D3-33.
- These are 5-session screens, not the verdict. No confirmation has run: the branch has not passed
  the test gate.

### Confirmation (appended 2026-12-04; R3-000033, null R3-000016, T 0.0549)

- Kind `confirm`, 20 sessions, none rejected, candidate `01446a09faf1` (attempt 2 plus the
  formatting-only commit the owner allowed in D3-39; gate PASS R3-000032) against the base.
- **Verdict on the 30 target cases: WON, ratio 0.6151 (0.6043 to 0.6278).** Whole workload
  (31 cases): WON, 0.6253 (0.6148 to 0.6379). Per target case the point ratio runs from 0.3828
  (`decode/type_udt`) to 0.7689 (`decode/type_json`). No case is flagged REGRESSION; the one
  non-target case, `decode/vint_decode`, read 1.0273 (1.0101 to 1.0499), inside T.
- **P-share (0.35 to 0.59): did not hold.** The confirmed point is above 0.59, and so is the whole
  interval. The fix removed less than the share predicted; the entry's first suspect (per-value
  work on the string that the fix keeps) applies.
- **P-probe (0.35 to 0.59): did not hold**, for the same reason; the probe read `h` = 1.0, so it
  made the same prediction and missed by the same amount.
- **Paid off: yes** (a confirmed win beyond T), with the gain smaller than either predictor said.
- Cross-check on `read` (R3-000034, 10 sessions, null R3-000020, T 0.05): workload ratio 0.9935
  (0.9877 to 1.0001), no REGRESSION flag in any of the 9 cases. The `partition_lookup` cross-check
  has not run yet (that workload has no passing null).
- The verdict is provisional until the ruler calibration on `decode` has passed (planted slowdown
  LOST, planted no-op TIED); neither calibration run has been made yet.
- The screened binary (`1d5bb6174f19`, R3-000019) and the confirmed binary (`01446a09faf1`) differ
  by the formatting-only commit, allowed by the owner after the gate failure R3-000030.

### Ruler calibration (appended 2026-12-05; R3-000037, R3-000038)

- On `decode` against the same null, the planted slowdown read LOST, 1.1677 (1.1617 to 1.1727),
  and the planted no-op read TIED, 0.9993 (0.9863 to 1.0108). The ruler passes, so the WON verdict
  of R3-000033 is no longer provisional.

### Cross-check on `partition_lookup` (appended 2026-12-05; R3-000046, null R3-000039, T 0.05)

- First try R3-000040 failed the noise gate (four attempts in a row rejected on host load). Second
  try R3-000046, 10 sessions, none rejected: workload ratio 1.0027 (0.9657 to 1.0443), no
  REGRESSION flag in any of the 6 cases. Both cross-checks of this rule are now clean.

### Correction to the confirmation note (appended 2026-12-05, from the final review)

- The line above that says the entry's "first suspect … applies" is wrong on two counts. The
  entry's first suspect (the allocator) was named for a miss below 0.35. For a miss above 0.59 the
  Falsifier names the replacement lookup costing more than 15% of what it replaces, or the fix
  serving only primitive names. Neither was tested, so the cause of the miss is not established.
- "Paid off: yes" was written before the `partition_lookup` cross-check had run; R3-000046 has
  since completed it with no REGRESSION flag.
