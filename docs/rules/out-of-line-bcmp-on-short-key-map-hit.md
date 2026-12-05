# Rule: out-of-line-bcmp-on-short-key-map-hit

Next-ranked confirmed group after H2 across both codebases, by lowest share (35.67 of CQLite's
`partition_lookup`; the largest arrow-rs group is 14.12, `round3/results/profile/arrow-rs/HOTSPOTS.md`;
`read`'s allocator bucket at 29.95 is H3, closed with no rule, D3-32). Round 3, slot 4 (spec
section 7; ranking recorded in D3-36). Pre-registered: this file is committed before branch
`r3/out-of-line-bcmp-on-short-key-map-hit` has any code. Ledger ids refer to
`round3/results/ledger.jsonl`. Source paths are relative to `cqlite-core/` at the round 3 base
`d2ae6d8d8f6d` (`work/cqlite-r3-wt/d2ae6d8d8f6d/`).

## Pattern

A hash map keyed by variable-length byte strings sits on a per-request lookup path, and the keys
are short (a few machine words). Every hit ends with one key equality check. Because the length is
not known at compile time, `<[u8] as PartialEq>::eq` compiles to a length compare followed by an
indirect call to libc's `bcmp`. For a 16-byte key the call, libc's size dispatch and its masked
vector compare cost more than the two word compares the equality needs, and the call forces the
caller to spill and reload the probe state around it.

Here: `IndexReader::lookup_partition(&self, key_digest: &[u8])`
(`src/storage/sstable/index_reader/mod.rs:280`) calls `MaterializedIndex::entry_index`
(`index_reader/lazy.rs:73`), which is `self.fast_lookup.get(key_digest).copied()` on the private
`fast_lookup: FxHashMap<Arc<[u8]>, usize>` (`lazy.rs:52`; round 2's fix for H1, already in the
base). In the base bench binary (`work/r3-bins/cqlite/d2ae6d8d8f6d/partition_lookup`, `objdump -d`):

- `lookup_partition` has exactly one call to `bcmp`: `call *%r12` at `0x219dba`, with `%r12` loaded
  from the GOT slot `bcmp@GLIBC_2.2.5` at `0x219d3c`. It is reached after the stored length has
  compared equal to the looked-up length (`0x219d8f`), and its second argument is the stored
  `Arc<[u8]>` pointer plus 16 (the key bytes behind the two reference counts).
- Around the call the function saves five values of probe state to the stack (`0x219d64` to
  `0x219d79`) and reloads them afterwards (`0x219dcc` to `0x219df1`).
- The bench closure of `lookup_throughput/1000_lookups` holds an inlined copy of the same lookup with
  its own single `bcmp` call. No other function on a timed path calls `bcmp`.
- libc resolves `bcmp` to the routine at `libc.so.6 + 0x198680`. For a length of at most 32 it is
  ten instructions: `endbr64`, a size test, a mask built with `bzhi` and `kmovd`, a masked 32-byte
  load of one key, a masked compare against the other, a mask move, a test and `ret`.

The bench's fixture has 10 partitions (every `*.run.log` under
`work/r3-profile/cqlite/A/partition_lookup/` prints "Loaded 10 partition key digests"), each with a
16-byte key (the first `Index.db` entry starts `00 10`, a key length of 16; file
`work/cqlite-datasets-r3/sstables/test_timeseries/sensor_data-*/nb-1-big-Index.db`, 217 bytes).
Every lookup in the bench is a hit on one of those 10 keys, so the expected count is one `bcmp` of
16 bytes per lookup. That count is read off the source, not measured; the probe measures it.

## Precondition

The rule applies when all three hold:

1. the map is private to the crate (so its key type and equality can change), or the equality is
   reached through a private function;
2. most lookups end in an equality check on a key no longer than a small bound (16 bytes here; the
   bound is a choice of the fix), and
3. the lookups are hits, or misses whose 7-bit tag matches by chance; a miss that the tag rejects
   never reaches the compare and has nothing to gain.

In the `partition_lookup` bench (2) and (3) hold by construction (10 keys of 16 bytes, hits only).
Whether they hold in real use depends on the table's partition key: a `uuid`, `bigint` or `int`
key is 16, 8 or 4 bytes; a text or composite key is whatever it is (the field comment at
`index_reader/mod.rs:55` mentions a 38-byte composite key).

## Detection

- **Source:** a `HashMap` / `FxHashMap` whose key is `Arc<[u8]>`, `Vec<u8>`, `Box<[u8]>`, `String`
  or `Arc<str>`, looked up with a borrowed slice from a function the profile shows hot, where the
  schema or the data says the keys are short and of varying or runtime-known length.
- **MIR:** a call to `<[u8] as PartialEq>::eq` (or `equal_same_length`) on two slices neither of
  whose lengths is a constant, inside a `hashbrown` find closure inlined into a hot function.
- **Machine code:** in the profile, libc's `bcmp` / `memcmp` (here listed as `__bcmp_ifunc_target`)
  holds a large share of a workload whose own code is a hash-map probe, and nearly all of its
  samples lie in the routine's short-length path; in the hot function, an indirect `call` to `bcmp`
  inside the probe loop with register saves and reloads on both sides of it.

## Evidence

Flat profiles A, B, C of CQLite at `d2ae6d8d8f6d`: R3-000009, R3-000010, R3-000011 (each record
covers `decode`, `partition_lookup` and `read`; the `partition_lookup` directories are
`work/r3-profile/cqlite/{A,B,C}/partition_lookup`).

- **Group share of the workload: 36.38 (A) / 35.67 (B) / 37.91 (C); lowest 35.67; confirmed**
  (at least 3% in all three; group `__bcmp_ifunc_target`, kind `function`, in
  `round3/results/profile/cqlite/hotspots.json`). It is the largest group of the workload; the next
  is `<rustc_hash::FxHasher as Hasher>::write` at 7.61 / 7.68 / 7.55 (`HOTSPOTS.md`).
- **Callers were not measured.** The three profiles are flat (`host.json`: `callgraph: false`,
  `branch: false`), so each `.script` line is one leaf address with no stack, and there is no
  branch-stack profile of this workload (`work/r3-profile/cqlite/A-br/` holds `read` only). The
  caller is established from the binary instead: the two call sites listed under "Pattern" are the
  only ones on a timed path, so all of the group's samples belong to the map's key equality. In five
  cases the caller is the out-of-line `lookup_partition`; in `lookup_throughput/1000_lookups` it is
  the copy inlined into the bench closure (`physical_symbols` of the neighbouring groups in
  `round3/results/profile/cqlite/A/partition_lookup.json` name both functions).
- **Where the samples fall inside `bcmp`** (leaf address minus the libc mapping in each case's
  `.mmap`, all six cases summed, as a share of the workload's samples; computed for this entry by a
  throwaway script from `work/r3-profile/cqlite/{A,B,C}/partition_lookup/*.script`, which reproduces
  the three group shares above exactly; the script is `round3/bcmp_split.py`):

| part of the routine | libc offsets | A | B | C |
|---|---|---|---|---|
| arrival: `endbr64`, size test, branch | `0x198680` to `0x198688` | 5.89 | 6.21 | 6.34 |
| mask set-up: `bzhi`, `kmovd`, masked load | `0x19868a` to `0x198698` | 1.67 | 1.99 | 1.95 |
| compare: masked compare, mask move, test, branch | `0x19869e` to `0x1986ab` | 28.82 | 27.47 | 29.63 |
| total | | 36.38 | 35.67 | 37.91 |

  Arrival plus mask set-up is 20.8% (A) / 23.0% (B) / 21.9% (C) of the group. The event is
  `cycles:u` without precise sampling (`round3/profile.sh:134`), so a sample can land one or more
  instructions after the one that was slow. The split is a rough guide, not a measurement of what
  each instruction costs.
- **What the compare samples are was not established.** The compare is the last step of each
  lookup's chain (hash, probe, load of the bucket, load of the stored key bytes through the `Arc`
  pointer, compare, branch). Samples there can be the compare itself or time spent waiting for the
  loads before it. No counter or annotated profile separates the two.
- Round 2, for context only (older base, SipHash still in place, not used in any number below):
  `__bcmp_ifunc_target` was 9.01 / 12.93 of the workload and was counted inside H1, "not confirmed
  on its own" (`docs/rules/default-siphash-on-hot-map.md`,
  `docs/results/2026-11-round-2-cqlite-hotspots.md`). H1's entry said in advance that it predicted
  no change in the key compare. No rule or proposal in round 2 targeted the compare.

## Target workload and target cases

Workload `partition_lookup` (bench target `partition_lookup`, `benches/partition_lookup.rs`,
6 cases). Target cases by the mechanical rule only (spec section 6): the group's share is at least
3% in A, B and C. That is **6 of 6 cases**, exactly `target_cases` of group `__bcmp_ifunc_target` in
`hotspots.json`, written to
`round3/results/targets/out-of-line-bcmp-on-short-key-map-hit.json`. No call-site narrowing is used.

Per-case group share (`per_case_top_self` in
`round3/results/profile/cqlite/{A,B,C}/partition_lookup.json`; "lowest" equals
`target_case_lowest` in `hotspots.json`):

| case | A | B | C | lowest | highest |
|---|---|---|---|---|---|
| `lookup_throughput/1000_lookups` | 45.51 | 46.49 | 46.22 | 45.51 | 46.49 |
| `lookup_distribution/sequential_access` | 36.73 | 37.61 | 41.44 | 36.73 | 41.44 |
| `index_lookup_warm/hot_keys` | 37.48 | 33.81 | 38.09 | 33.81 | 38.09 |
| `lookup_distribution/random_access` | 33.90 | 32.81 | 36.82 | 32.81 | 36.82 |
| `index_lookup_cold/position_0` | 33.41 | 31.61 | 32.16 | 31.61 | 33.41 |
| `cache_operations/borrow_trait_lookup` | 31.10 | 31.48 | 32.51 | 31.10 | 32.51 |

Null: none usable. The round 3 null of `partition_lookup`, R3-000021, failed the noise gate
("4 sessions rejected (max 3 replaced)"; D3-35: "backs nothing"), so `b` and `T` for this target
set are not known. With 6 target cases the protocol session count is 20 (spec section 6, D3-4).
`T` is at least 0.05, so `1 − T` is at most 0.95. For scale only: round 2's `T` for this workload
was 0.0832 (`docs/rules/README.md`, R2-000031 in `round2/results/ledger.jsonl`), which would put
`1 − T` at 0.917.

## Fix sketch (words only)

Compare short keys in line; keep libc for long ones. The map read by `lookup_partition` is the
private `fast_lookup`, so its key type and its equality are free to change:

1. **Inline equality for short keys.** Give the private map a key equality that, after the length
   check it already does, compares keys of up to a small bound (16 bytes covers `uuid`, `timeuuid`,
   `bigint`, `int`) with fixed-width word loads, and calls the ordinary slice equality for anything
   longer. Same answer for every pair of keys; no call, no spill and reload of probe state for
   short keys.
2. **Short keys stored in the table itself** (on top of 1): keep keys up to the bound inline in the
   private map's entry instead of behind the `Arc` pointer, so the stored side of the compare needs
   no second load. Longer keys keep the `Arc`.

Either way the result for every input must be identical to today's: the same index for every key in
`key_lookup`, `None` for every key not in it, including empty keys, keys longer than the bound, and
keys that share a prefix or differ only in length. The existing test
`fast_lookup_matches_key_lookup` (`lazy.rs:511`) states that contract. Whether a hit is decided by
anything less than a full byte comparison is not open: a compare of hashes or of a prefix alone
would be a wrong answer on a collision, and is not this rule.

What the fix cannot do: skip the comparison. One full equality check of the looked-up key against
the stored key per hit is inherent to a hash-map lookup. The rule only changes how a short one is
carried out.

## Public API

| item | visibility | consequence |
|---|---|---|
| `IndexReader::lookup_partition(&self, &[u8]) -> Option<&PartitionIndexEntry>` (`index_reader/mod.rs:280`) | `pub` | signature and results stay; the bench and three production callers use it |
| `IndexData::key_lookup: HashMap<Arc<[u8]>, usize>` (`mod.rs:134`) | `pub` field of a `pub` struct | keeps its type and contents; not read by `lookup_partition` since round 2's fix |
| `PartitionIndexEntry::key_digest: Arc<[u8]>` (`mod.rs:59`) | `pub` field | keeps its type |
| `MaterializedIndex` and its field `fast_lookup` (`lazy.rs:37`, `:52`) | `pub(super)` struct, private field | free to change: key type, hasher, layout |
| `MaterializedIndex::entry_index` (`lazy.rs:73`) | `pub(super)` | free to change, results identical |

Both routes of the fix sketch stay inside `index_reader/lazy.rs`. A route that changes the type of
`key_lookup` or of `key_digest` (for example to a fixed-size key) is a public-API change (a
proposal, spec section 3), not this rule. Not checked for this entry: whether CQLite's lints allow
the `unsafe` a borrowed-form key wrapper usually needs, and whether `hashbrown` may be added as a
direct dependency (`Cargo.toml` lists `rustc-hash` only); the fix agent has to find a route within
those.

## What a win would and would not mean

- The bench looks up 10 keys of 16 bytes, all present, in a map of 10 entries that fits in the
  first-level cache. A WON verdict is a result for that: "a hit on a short key in the Index.db
  lookup map got faster". It says nothing about keys longer than the fix's bound (they take today's
  path), about misses, or about a map too large for the cache, where the load of the stored key
  would dominate and the form of the compare would matter less.
- The production callers of `lookup_partition` are
  `reader/partition_lookup.rs:122`, `reader/partition_successor.rs:371` and
  `reader/data_access/big_promoted.rs:282`. The first is reached only after
  `ensure_materialized` on the fall-back path; the Summary-guided path returns before it
  (`partition_lookup.rs:100`). Each such call is followed by reading and decoding a partition from
  `Data.db`. How large the map lookup is in a real point read was not measured; the `read`
  cross-check says whether anything moved there.
- The absolute time at stake is small: one lookup in this bench is a hash, a probe and a compare of
  16 bytes. A large ratio here is a few instructions per lookup.

## P-share

Ratio per case ≈ `1 − s·f`, with `s` the group's share of that case and `f` the fraction of the
group the fix removes. The verdict statistic is the geometric mean over the 6 target cases. A share
is an upper bound on the gain: `f` = 1 would mean the compare costs nothing afterwards, which it
cannot (see "What the fix cannot do").

Assumed `f`, one value for all cases:

- **Low, `f` = 0.21.** Only what belongs to calling libc goes: the samples at the routine's arrival
  and mask set-up, 20.8% / 23.0% / 21.9% of the group in A / B / C (table under "Evidence";
  (5.89 + 1.67) / 36.38 = 0.208, (6.21 + 1.99) / 35.67 = 0.230, (6.34 + 1.95) / 37.91 = 0.219).
  The lowest, 0.208, taken as 0.21. Everything at the compare instructions stays, as if an inline
  compare cost the same as libc's and all waiting for the stored key's bytes remained.
- **High, `f` = 0.75.** The arrival and set-up go as above, and two thirds of the compare part goes
  too (0.21 + 0.79 × 2/3 = 0.74, taken as 0.75): two word compares replace the masked 32-byte load
  and compare, and the stored key is at hand sooner. Two thirds is an assumption; nothing measures
  it.

Arithmetic. Both ends use each case's **lowest** share over A, B and C (spec section 8, and as
slot 1's entry did), with the low and the high `f` (shares from the table under "Target workload and
target cases"):

| case | 1 − lowest × 0.21 | 1 − lowest × 0.75 |
|---|---|---|
| `lookup_throughput/1000_lookups` | 1 − 0.4551 × 0.21 = 0.904 | 1 − 0.4551 × 0.75 = 0.659 |
| `lookup_distribution/sequential_access` | 1 − 0.3673 × 0.21 = 0.923 | 1 − 0.3673 × 0.75 = 0.725 |
| `index_lookup_warm/hot_keys` | 1 − 0.3381 × 0.21 = 0.929 | 1 − 0.3381 × 0.75 = 0.746 |
| `lookup_distribution/random_access` | 1 − 0.3281 × 0.21 = 0.931 | 1 − 0.3281 × 0.75 = 0.754 |
| `index_lookup_cold/position_0` | 1 − 0.3161 × 0.21 = 0.934 | 1 − 0.3161 × 0.75 = 0.763 |
| `cache_operations/borrow_trait_lookup` | 1 − 0.3110 × 0.21 = 0.935 | 1 − 0.3110 × 0.75 = 0.767 |
| geometric mean | 0.926 | 0.735 |

- **P-share: predicted ratio (candidate / base, geometric mean over the 6 target cases)
  0.73 to 0.93.**
- Check with the workload's lowest share alone (35.67, R3-000010): 1 − 0.3567 × 0.21 = 0.925 and
  1 − 0.3567 × 0.75 = 0.732. The per-case form is the prediction; this line only shows the two agree.
- The highest shares are not used anywhere.
- `1 − T` is at most 0.95 (no usable null). The range is not entirely above it, so the rule is
  attempted. The margin at the near end is small: 0.926 against 0.95. If the null gives a `T` like
  round 2's 0.0832 (`1 − T` = 0.917), the part of the range from 0.917 to 0.93 would be a TIED
  result, and a `T` above 0.074 puts the low-`f` end inside the band.

Not predicted, and named now so it is not explained afterwards:

- The caller's saves and reloads around the call (see "Pattern") are outside the group; they are in
  `lookup_partition`'s own samples. An inline compare removes them. If the result is below 0.73,
  P-share did not hold, and this is the first suspect.
- `f` could be below 0.21: if the arrival samples are skid from the indirect call and most of the
  compare samples are waiting for loads, an inline compare inherits nearly all of them and the
  ratio lands above 0.93, possibly at 1.
- `f` is the same for every case. `lookup_throughput/1000_lookups` has the lookup inlined into the
  bench closure and the largest share; nothing here says its `f` equals the others'.
- Code layout. The lookup is short enough that a change in alignment of the probe loop can move a
  case by itself; the failed null (R3-000021) is the only evidence so far on how steady this
  workload is, and it is not usable.

## P-probe

**P-probe: predicted ratio 0.73 to 0.93, the same as P-share** (filled 2026-12-03 from by-hand
counter readings, before any fix code exists).

- Probe branch `r3-probe/out-of-line-bcmp-on-short-key-map-hit` at `8c9915f6eccc`; binary
  `work/r3-bins/cqlite/8c9915f6eccc/partition_lookup`, sha256 `f87b726d…7189`; readings in
  `round3/results/probe/out-of-line-bcmp-on-short-key-map-hit/counters.json` (one unmeasured run
  per case; counts, not times; no ledger record yet, the kind `probe` timing run needs a window).
- In all 6 target cases: every lookup is a hit, every looked-up key is 16 bytes or shorter, and
  there is exactly one compare per lookup, all in the 9 to 16 byte band, all equal. Misses, length
  mismatches and tag-collision compares read 0.
- So `h`, the fraction of lookups on which the precondition holds, is 1.0 and the probe changes
  nothing in the arithmetic above. As said in advance, this is a statement about the bench fixture
  (10 keys of 16 bytes, hits only), not independent support for the rule; counting cannot tell
  comparing from waiting, which is what separates the two ends of the range.
- To count compares the probe wraps the private map's key in a private type with one line of
  `unsafe`; its tests have not been run.

The plan as written before the readings:

Proposed counters (in `cqlite-core/src`, none in `benches/`):

| counter | where | what it counts |
|---|---|---|
| `lookups` | entry of `MaterializedIndex::entry_index` (`lazy.rs:73`) | lookups; the denominator for everything else |
| `lookup_hits` | same place, on `Some` | lookups that found the key; precondition 3 |
| `key_eq_calls` | the key equality of the private map (a counting equality on the probe branch's key type) | equality checks that got past the length compare, hits and tag collisions together; `key_eq_calls / lookups` is compares per lookup (expected 1.0) |
| `key_eq_len_le_8`, `key_eq_len_le_16`, `key_eq_len_le_32`, `key_eq_len_gt_32` | same place | the compared length, in bands; the share at or under the fix's bound is precondition 2 |
| `key_eq_true` | same place | compares that returned equal; `key_eq_calls − key_eq_true` is compares wasted on tag collisions |

How the range would follow: `h = (compares at or under the bound) / key_eq_calls` replaces the
assumption "every compare is of a short key" (P-share used `h` = 1), so `f_probe = h × f` with the
same low and high `f`. Limits, stated in advance:

- The referee runs the whole bench in each session, so counters are totals over all 6 cases,
  weighted by Criterion's iteration counts (`round3/probe/README.md`, "Reading the numbers").
  Per-case readings need the by-hand run that README describes.
- Counting cannot measure what separates the two ends of the range: how much of the compare part
  is the compare and how much is waiting for the stored key. The probe tightens `h`, not that. In
  this bench `h` is expected to be exactly 1 and `key_eq_calls / lookups` exactly 1, by the
  fixture's construction, so P-probe is expected to equal P-share; that would be a statement about
  the bench, not support for the rule.
- A counting equality replaces the inlined slice equality on the probe branch and adds work to a
  lookup of a few nanoseconds, so the probe binary should be clearly slower, never faster. A probe
  screen below `1 − T` would mean it removed work and counts as a fix attempt (plan, Phase C
  step 1).

## Falsifier

- **The rule does not pay** if the confirmation on the 6 target cases is not WON (TIED, LOST or
  INCONCLUSIVE), or if a cross-check on `read` or `decode` flags a REGRESSION
  (`docs/rules/README.md`, "Paid off").
- **P-share is wrong** if the confirmed point ratio is outside 0.73 to 0.93. Above 0.93: less of
  the group was removable than the arrival and set-up samples suggested; the compare samples were
  waiting, not comparing, and the inline compare inherited them. Below 0.73: the gain came from
  outside the group (the caller's saves and reloads, or layout), and the share was not the bound it
  was taken to be.
- **The pattern is misdescribed** if the probe reads `key_eq_calls / lookups` well away from 1 on
  the target cases (more than one compare per lookup means tag collisions or duplicates, less than
  one means lookups that never compare), or a share of compares at or under 16 bytes well below 1.
- A ratio above `1 − T` with `bcmp` still present at a similar share in a profile of the candidate
  would mean the fix did not take the short path; that is a failed attempt, not evidence against
  the rule. A ratio above `1 − T` with `bcmp` gone from the profile and its share reappearing in
  `lookup_partition` is evidence against the rule: the cost was the wait, not the call.

## Outcome

(appended after the confirmation run)

### Probe timing run (appended 2026-12-05; R3-000041)

- Kind `probe`, 5 sessions, probe binary `8c9915f6eccc` against the base. In every session every
  lookup was a hit, `key_eq_calls / lookups` read exactly 1, every compared key was at most 16
  bytes long and every compare returned true. Neither "pattern is misdescribed" condition is met.
  P-probe stays 0.73 to 0.93.
- The probe binary was slower than the base in every case (workload ratio 5.51, per case 4.33 to
  8.38), so it removed no work and is not a fix attempt.

### Screen (appended 2026-12-05; null R3-000039, T 0.05)

- Attempt 1 (`6cb668ba71c7`, gate PASS R3-000031): 0.6583 (0.6506 to 0.6667), R3-000042, 5
  sessions. Wholly below 1 − T, so under D3-40 this attempt went to confirmation. No second
  attempt was made.

### Confirmation (appended 2026-12-05; R3-000043, null R3-000039, T 0.05)

- Kind `confirm`, 20 sessions, none rejected, candidate `6cb668ba71c7` against the base.
- **Verdict on the 6 target cases (the whole workload): WON, ratio 0.6606 (0.6533 to 0.6675).**
  Per case the point ratio runs from 0.6113 (`lookup_throughput/1000_lookups`) to 0.6806
  (`lookup_distribution/random_access`). No case is flagged REGRESSION.
- **P-share (0.73 to 0.93): did not hold.** The confirmed point and the whole interval are below
  0.73: the gain is larger than the share of the compare predicted.
- **P-probe (0.73 to 0.93): did not hold**, for the same reason; the probe read `h` = 1.0 and so
  made the same prediction.
- **Paid off: yes** (a confirmed win beyond T).
- What the gain can and cannot be put down to: removing the whole group (`f` = 1, lowest shares)
  would give a geometric mean of 0.645; the confirmed 0.6606 corresponds to `f` of about 0.96,
  which the entry called out of reach for the compare alone. In two cases the gain is larger than
  the group's share at its highest: `index_lookup_cold/position_0` 0.6539 against 1 − 0.3341 =
  0.666, and `cache_operations/borrow_trait_lookup` 0.6722 against 1 − 0.3251 = 0.675. The fix
  also changed how keys of at most 16 bytes are hashed (two words fed to the hasher instead of a
  length-prefixed byte write), noted before any measurement (D3-37), and it removes the load of
  the key bytes through the `Arc`. This round has no run that separates these effects, so the
  rule is paid for as "hold short keys inline in the table", not as "the compare alone".
- Cross-check on `read` (R3-000044, 10 sessions, null R3-000020, T 0.05): workload ratio 1.0012
  (0.9932 to 1.0091), no REGRESSION flag in any of the 9 cases.
- Cross-check on `decode` (R3-000045, 10 sessions, 2 replaced on host load, null R3-000016,
  T 0.0549): workload ratio 0.9776 (0.9563 to 0.9957), no REGRESSION flag in any of the 31 cases.
- The ruler was calibrated on `decode` only (R3-000037 LOST, R3-000038 TIED), as the plan sets it
  (one calibration per codebase, on its busiest workload); `partition_lookup` has its own null
  (R3-000039) but no planted-change run.

### Corrections (appended 2026-12-05, from the final review)

- The outcome above says "two words fed to the hasher". The fix feeds three fixed-width values
  (the length and two words), as D3-37 and the diff say.
- "Paid off: yes" was written before the `decode` cross-check had finished; R3-000045 has since
  completed it with no REGRESSION flag.
