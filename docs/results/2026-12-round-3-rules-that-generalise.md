# Round 3: do the rules generalise, and can their gain be predicted? Results

5 December 2026. Every ratio, interval, band and threshold below is taken from the ledger record named beside it (`round3/results/ledger.jsonl`, ids `R3-NNNNNN`); profile shares, detector counts and probe readings come from the committed files named beside them; rulings are `D3-n` in `round3/DECISIONS.md`. `round3/check_citations.py` checks that every id exists, that every cited measurement was written by the one pinned referee build, and that every number printed to three or more decimals in the verdict tables appears in a record its row cites. A ratio is candidate time / base time on the project's own Criterion benchmark, so below 1 is faster. Correctness statements mean "tested by CQLite's own test gate", never proved. Round 2 numbers appear only where they are labelled as context; they come from another base and are never put in a comparison with round 3's. The two fix branches are local branches in `work/cqlite-r3`; neither has been pushed or merged.

## 1. Answer

The round asked three questions (`docs/specs/2026-11-26-round-3-design.md`, section 1).

1. **Does the one paid rule generalise through a detector? Not shown.** The detector for `default-siphash-on-hot-map` found the site round 2 fixed when run on round 2's base (the recall check, `round3/results/detector/recall-check.md`). Run on the round 3 bases it showed **no hot site in either codebase**: 0 of 48 access sites in arrow-rs `parquet` and 0 of 1241 in CQLite (`round3/results/detector/arrow-rs-f90e0613/SUMMARY.md`, `round3/results/detector/cqlite-d2ae6d8d/SUMMARY.md`). The round had four places ("slots") for fix attempts; slots 2 and 3, reserved for the best detector finding in each codebase, stayed empty (D3-35, D3-32). The rule did not find a second paying site. In one arrow-rs workload a large amount of hashing could not be tied to any site or ruled out (section 3), so "no hot site shown" is weaker there than "no hot site".
2. **Can the gain be predicted? Not in this round, by either predictor.** Two rules were attempted. In both, the counting probe read 1.0 (the precondition held on every call) and so gave exactly the range that profile share gave; **the probe added no predictive power**. Both predictions missed in both slots: once the gain was smaller than predicted (confirmed 0.6151 against 0.35 to 0.59, R3-000033) and once larger (confirmed 0.6606 against 0.73 to 0.93, R3-000043).
3. **Does CQLite's largest hot spot pay? Yes.** Memoising the per-value type-string parse (`type-string-parse-per-decoded-value`, hot spot H2) ran the 30 target cases of `decode` at ratio 0.6151, 95% interval 0.6043 to 0.6278, against a threshold T of 0.0549: **WON** (R3-000033). `read` and `partition_lookup` showed no regression (R3-000034, R3-000046).

A second fix also won. Holding short keys by value in the partition-index lookup map (`out-of-line-bcmp-on-short-key-map-hit`, slot 4) ran the six `partition_lookup` cases at 0.6606, interval 0.6533 to 0.6675, T 0.05: **WON** (R3-000043), with no regression in `read` or `decode` (R3-000044, R3-000045). The fix also changed how short keys are hashed, which was written down before any measurement (D3-37), so the gain cannot be put down to the key compare alone.

What a reader should hold beside these:

- **The binary that was screened for slot 1 is not the binary that was confirmed.** The screened commit (`1d5bb6174f19`, R3-000019) failed CQLite's test gate on formatting only (R3-000030). The owner allowed one formatting-only commit after that failure (D3-39); the confirmed commit is `01446a09faf1` (test gate PASS R3-000032, confirmation R3-000033). It was not screened again. This is an exception made after the failure it concerns.
- Both wins are results for benchmark entry points on small fixtures, not claims about CQLite's read speed (section 5).
- H3 (the allocator's share of `read`, a round 2 hot spot) was regrouped once, by the type being built, and closed with no rule. **H6 (a round 2 rule left inconclusive) was not re-measured and is open**: its round 2 fix does not apply to the round 3 base, and the owner has not ruled on whether the re-measurement is dropped (D3-28, D3-45).
- The measuring instrument was checked with planted changes on `decode` only (R3-000037, R3-000038). `partition_lookup`'s verdict rests on its own null (R3-000039) but on no planted-change run, and that null passed only after two noise-gate failures (R3-000021, R3-000036). arrow-rs has no null and no calibration, because no rule was attempted there.
- No public-API proposal was made or sized in this round: no decision row records one and `docs/rules/proposals/` holds only round 2's two entries.

## 2. What was tested

**Terms, once.**

- **H2, H3, H6**: round 2's labels for CQLite hot spots (`docs/results/2026-11-round-2-cqlite-hotspots.md`). H2 is the type string parsed for every decoded value, H3 the allocator's share of `read`, H6 a type-name match made per clustering value. **Regrouping** H3 means sorting its allocator samples once more, by the type being built, to see whether one type holds enough of them to carry a rule.
- **Slot**: one of at most four fix attempts, in an order fixed in advance (design section 7). An empty slot is a result and is not refilled.
- **Test gate** and **noise gate** are different things: the test gate is CQLite's own full check suite, which a fix branch must pass; the noise gate is the referee's rule that rejects sessions measured on a busy host (below).
- **Null**: a run of the base binary against a byte-identical copy of itself. Whatever ratio it shows is noise. Its **band** `b` is how far that ratio strayed from 1.
- **T**: the threshold a result must clear, `T = max(0.05, 2b)`, with `b` the larger of the band on the rule's target cases and the band on the whole workload (`round3/referee/src/verdicts.rs`, `t_of`). No claim smaller than T is made.
- **Session**: one run of the base binary and the candidate binary, each in a fresh process pinned to one core, in seeded random order.
- **Screen**: a 5-session run used to choose between attempts. It is provisional and never a result.
- **Confirm**: the one run per fix that gives the verdict; 20 sessions here (every target set had 4 or more cases, D3-4).
- **Verdict**: WON if the 95% interval's upper end is below 1 − T, LOST if its lower end is above 1 + T, TIED if the whole interval is within 1 ± T, otherwise INCONCLUSIVE.
- **Cross-check**: a 10-session run of the fix on each of the codebase's other workloads. It can flag a REGRESSION (a case whose interval lies wholly above 1 + T) and gives no verdict.
- **Target cases**: the benchmark cases a rule is judged on, chosen mechanically as those where the hot spot is at least 3% of samples in all three profiles.
- **P-share**: the gain predicted from profile share, as round 2 did: per case `1 − s·f`, with `s` the hot spot's lowest share of the case over three profiles and `f` the fraction of it the author expects the fix to remove.
- **P-probe**: the same, with `f` multiplied by `h`, the fraction of calls on which the rule's precondition holds, measured by counters on a throwaway branch before any fix code exists. A probe counts; it removes no work.
- **Held**: the confirmed point ratio is inside the predicted range. **Paid off**: the verdict is WON and no cross-check flagged a REGRESSION.

**Codebases.**

| codebase | base | workloads (cases) | records |
|---|---|---|---|
| CQLite | `d2ae6d8d8f6d`, GitHub `main` right after the round 2 hasher fix was merged as PR #4660 (D3-6, D3-28) | `read` (9), `decode` (31), `partition_lookup` (6) | `round3/results/clone.json`, `round3/codebases.json` |
| arrow-rs, `parquet` crate | `f90e0613`, tag `59.3.0`, chosen before any detector existed and before any of its source was read for hash maps (D3-1) | `arrow_reader` (47 of 299 cases), `arrow_writer` (29 of 174), `metadata` (16 of 16), under case filters the owner approved before any arrow-rs profile or scan (D3-17) | same files |

The arrow-rs filters exist because unfiltered 40-session nulls would have taken about 32 and 40 hours (D3-16). A hot default-hasher map reached only by a dropped case is invisible to this round (D3-17).

**The four slots** (design section 7):

| slot | item | outcome |
|---|---|---|
| 1 | H2, type string parsed per decoded value, CQLite `decode` | attempted: WON (R3-000033) |
| 2 | best detector finding in arrow-rs | empty: no finding shown hot (D3-35) |
| 3 | best new detector finding in CQLite | empty: no finding shown hot (D3-32) |
| 4 | next-ranked confirmed hot spot in either codebase | `__bcmp_ifunc_target` in CQLite `partition_lookup`, chosen by rank (D3-36); attempted: WON (R3-000043) |

Outside the four: H3 regrouped once (closed, section 6); H6 re-measurement (not run, open, section 6).

**Protocol.** Round 2's (`docs/specs/2026-11-12-round-2-design.md`, section 6) with the changes of the round 3 design, section 6. Each session uses `--warm-up-time 1 --measurement-time 3 --sample-size 50`; the metric is Criterion's median wall time per case; the session statistic is the geometric mean of candidate/base over the target cases; the interval is a 95% bootstrap over sessions (`criterion_args` and `sessions` in every run record, for example R3-000033).

- **Referee built once.** One binary, sha256 `d0fc0bde…2c02` (`round3/results/referee.sha256`), built before the first null and not rebuilt (D3-22). Every record names the binary that wrote it.
- **Nulls** run 40 sessions; a 20-session run takes its band from the null's first 20 valid sessions (D3-13). A completed null whose 40-session whole-workload band is above 0.05 counts as a failed try (D3-18); none was.
- **Noise gate.** A run starts only after the host's load has been under 2.0 for 10 minutes; a session is rejected when the 1-minute load passes 4.0 (`round3/referee/src/host.rs`). A fourth rejected session ends the run as `NOISE_GATE_FAILED` with no numbers. At most three noise-gate-failed tries per run.
- **Quiet window.** All measurement and profiling started inside 22:00 to 08:00 UTC, the nightly block the owner reserved (D3-2, D3-23).
- **Profiles.** Three flat profiles per workload on one core at different times (`perf record -e cycles:u`); a hot spot is a group of frames named before the second profile and confirmed when it is at least 3% in all three (D3-3). Records: CQLite R3-000009, R3-000010, R3-000011; arrow-rs R3-000022, R3-000023, R3-000024; branch-stack profiles of `read` R3-000012, R3-000013, R3-000014.
- **Rules first.** Each rule entry, its target set and P-share were committed before any usable null of its workload (slot 4's after the failed null R3-000021 and before the usable one, D3-36), and P-probe before any fix code: slot 1 at `904051f` and `2708429`, slot 4 at `4148c00` and `c3d8ac0` (`git log -- docs/rules/`). The design asked for both predictions in one commit; they were committed in two, both before fix code. The margins are short: slot 1's P-probe commit is 3 minutes before the first fix commit `8687c54d7` and slot 4's is under 3 minutes before `6cb668ba7` (commit times in `git log` here and in `work/cqlite-r3`), because each fix agent was dispatched right after the prediction was committed (22 and 17 seconds after, by the controller's session log, which is not a committed record). Git cannot show that nothing was drafted earlier; what it does show is that both P-probe ranges equal the P-share ranges committed hours before.
- **Tests.** The base suite of each codebase was run five times before any branch was tested; a branch is blocked by any failure outside the lists those runs give. Both lists are empty for both codebases (`round3/results/base-tests-cqlite.md`, `round3/results/intermittent-cqlite.md`, `round3/results/base-tests-arrow-rs.md`, `round3/results/intermittent-arrow-rs.md`). For CQLite the suite is its own full test gate, which certified in the clone (R3-000025 to R3-000029); round 2's weaker fallback was not needed.
- **Ruler check.** On `decode`, a planted slowdown came out LOST (R3-000037) and a planted no-op TIED (R3-000038); `round3/results/ruler-check.md`.

**Who wrote what.** The controller ran the referee and owns the rule entries (`docs/plans/2026-11-27-round-3/README.md`, "How it is executed"); slot 4's was drafted by a fresh agent and edited by the controller before it was committed (D3-36). Fresh agents wrote the probes, the fixes and the two planted-change branches, and another fresh agent reviewed slot 1's attempt 1 and slot 4's attempt read-only (D3-33, D3-37). Slot 1's attempt 2, the code that was confirmed, differs from attempt 1 by the map type and comments; it and the formatting-only commit, which the controller made itself (D3-39), were first read by an independent reviewer in the final review of this round, which found both clean. The detector's authors and reviewers did not open arrow-rs (D3-21).

**Machine and dates.** The shared host of rounds 1 and 2, kernel 7.0.0-43, perf 7.0.14, rustc 1.97.1 (`host` in R3-000009; `base.rev.rustc` in R3-000033). arrow-rs pins toolchain 1.96.1 and was built with 1.97.1 (D3-16). The profiles used for results were taken 1 and 2 December (D3-29 to D3-34); nulls 2 to 5 December; screens 3 and 5 December; confirmations 4 and 5 December 2026 (`at` in each record).

**Decisions that bear on the results** (all in `round3/DECISIONS.md`): the stability rule (D3-3); session counts and which band a run uses (D3-4, D3-13, D3-18); the arrow-rs case filters (D3-17); the detector's attribution rule and its freeze (D3-19, D3-20, D3-21); how hot-spot groups are named from profile A (D3-27, D3-29); arrow-rs bench binaries rebuilt with debug info so the detector could join them (D3-31); the choice rule between slot 1's two attempts, fixed before either screen (D3-33); the formatting-only commit (D3-38, D3-39); slot 4's confirmation rule, fixed before its screen (D3-40).

**Made by the controller, not put to the owner first, and listed here so they can be ruled on:**

- For both slots the probe counters were read by hand before fix code, and the 5-session probe timing run came after fix code existed (D3-33, D3-37). The P-probe ranges were committed from the by-hand readings.
- Hot-spot groups for arrow-rs and CQLite are written by a mechanical rule from profile A (D3-27, D3-29); the design left the naming to the controller.
- The arrow-rs binaries were rebuilt with debug info and re-profiled after the controller had seen the first hot-spot tables (D3-31). The measured arrow-rs code is therefore not bit-for-bit what upstream's bench profile builds.
- For slot 4 the controller changed the drafting agent's far end of P-share (0.71, from highest shares) to 0.73 (lowest shares, as the design says) before the entry was committed (D3-36).
- The five CQLite base suites ran back to back in one hour, not spread over the day as the plan asked (`round3/results/base-tests-cqlite.md`).
- The aborted null R3-000035 (killed by a signal when the controller's session ended, no session completed) was not counted toward the three-try cap on nulls (D3-41). Had it been counted, R3-000036 would have been the third try and R3-000039, which backs slot 4's screen and confirmation and slot 1's `partition_lookup` cross-check, would not have been allowed.
- PR #4660 was merged by the controller on the owner's written instruction, behind `main`, without roborev or `premerge-assert`, and with one unrelated smoke check red; the owner was told before the instruction (D3-28).

## 3. What the detector found

One detector, for `default-siphash-on-hot-map`: a static half (a `syn` parser with a resolver, no compiler, no model, no allowlist) lists every default-hasher `HashMap`/`HashSet` and every `get`, `contains_key`/`contains`, `insert` or `entry` on one; a hot half joins those sites with the three flat profiles. A finding is **shown hot** when the hashing, probe and key-compare samples attributed to its line are at least 3% of a case in all three profiles. Shares are lower bounds (`round3/detector/README.md`). Nothing filtered its output before the counts below.

**Tuned and untuned.** The detector was built and corrected against CQLite: four resolver features were added after looking at what stayed unresolved on CQLite (D3-10), and its sample-attribution rule was changed twice after seeing its effect on CQLite's known site, the second time with the owner's say (D3-19, D3-20). It was then frozen (D3-21) before it met arrow-rs. **Every CQLite number below is from the codebase the detector was tuned on. The arrow-rs numbers are the only untuned ones.**

**Recall check (tuned; round 2's base `7f9abe36` and round 2's two profiles of `partition_lookup`, used for this check only).** The detector reported `IndexData::key_lookup`'s `get` in `IndexReader::lookup_partition` as rank 1, shown hot in 6 of 6 cases. It was the only finding with any sample in that workload, so the ranking is trivial: the check shows the site is found and shown hot, not that ranking separates it from anything. The check was run three times because the attribution rule changed between runs; all three passed and all three are reported in `round3/results/detector/recall-check.md`.

**Scans of the round 3 bases** (`static.json` `counts` and `SUMMARY.md` in `round3/results/detector/cqlite-d2ae6d8d/` and `round3/results/detector/arrow-rs-f90e0613/`; each scan's output is committed as produced). Two earlier attempts left no hot finding: a CQLite scan stopped on a missing argument, and the first arrow-rs join stopped because the bench binaries had no debug info; its static half had already run and the controller had seen its counts (34 maps, 48 sites). The frozen detector was not changed; the arrow-rs binaries were rebuilt with debug info and re-profiled (D3-31).

| | CQLite `d2ae6d8d` (**tuned**) | arrow-rs `parquet` `f90e0613` (**untuned**) |
|---|---|---|
| default-hasher maps found (of which production code) | 713 (379) | 34 (22) |
| access sites on them (production) | 1241 (469) | 48 (35) |
| findings, one per `file:line` | 1228 | 48 |
| access calls matched by name only, never counted as sites (production) | 255 (30) | 1 (0) |
| access calls whose receiver type did not resolve (production) | 1685 (174) | 94 (28) |
| findings with any sample, per workload | `read` 41, `decode` 1, `partition_lookup` 0 | `arrow_reader` 0, `arrow_writer` 7, `metadata` 0 |
| **findings shown hot** | **0** | **0** |
| best lower bound of any finding | 2.1943% of a `read` case (`row_decoder/mod.rs:200`, an `entry` on `resolve_lookup`) | 0.0079% of an `arrow_writer` case (`parquet/src/file/properties.rs:327`, a `get` on `WriterProperties::column_properties`) |
| fixed / verdict | none to fix | none to fix |

**Hit rate.** On the untuned codebase: 0 hot findings from 48 sites. On the tuned codebase at the round 3 base: 0 hot findings from 1241 sites. On the tuned codebase at round 2's base: the one known site, found. No new paying site was found anywhere, so there is no verdict and no predictor record for a detector finding.

**Misses, and what the detector could not place.** The round has no independent list of hot default-hasher sites in either codebase, so false negatives cannot be counted. What can be counted is hashing the join saw and could not put on a site. The per-case figures in this paragraph were computed for this write-up from `profiles[].cases[].buckets` in the `hot-<workload>.json` files (bucket samples over the case's samples, lowest of A, B, C); the totals are in each `SUMMARY.md`.

- **arrow-rs `arrow_writer`.** Hashing-group samples are 220,764 to 222,960 per profile, 6.14 to 6.23% of the workload's samples, and at least 3% of the case in all three profiles in 12 of 29 cases (highest: 38.21% of `struct_non_null/default`). Of them the join attributed 136 to 174 to detector sites. The rest went to: lines of access calls whose receiver type the static half could not resolve (105,295 to 106,484 per profile; at least 3% in 9 cases, up to 19.76% of one), out-of-line hashing functions with no direct call site in the binary (89,466 to 90,792; at least 3% in 6 cases, up to 17.36%), callers outside the scanned tree (22,901 to 23,386; at least 3% in one case, 8.46% of `large_string_non_null/default`), and tree lines with no detector call (2,453 to 2,728) (`round3/results/detector/arrow-rs-f90e0613/hot-arrow_writer.json`). **The detector cannot say whether those maps use the default hasher.** Slot 2 is empty because no finding was shown hot, not because `arrow_writer` was shown to have no hot hash-map work. D3-35 reports these totals "not interpreted"; this write-up does not interpret them either, and nobody read the arrow-rs source to settle it.
- **arrow-rs `arrow_reader` and `metadata`.** Hashing-group samples are about 0.02% and under 0.001% of the workload's samples; there is little for any site to hold (`SUMMARY.md`).
- **CQLite `partition_lookup`.** Hashing-group samples are 40.88 to 43.50% of the workload and all but 28 to 37 per profile fall in one bucket, a tree line with no detector call: `index_reader/lazy.rs:74`. That is the private Fx-hasher map round 2's fix added (`docs/rules/out-of-line-bcmp-on-short-key-map-hit.md`, "Pattern"), which this rule does not cover; the site round 2 fixed is no longer hot under the default hasher.
- **CQLite `read`.** Hashing-group samples are 5.65 to 7.37% of the workload. One case has at least 3% in out-of-line hashing functions shared by several callers (4.32% of `scan_partition_dense_stream`) and one has at least 3% under callers outside the tree (6.81% of `full_scan`); neither amount is credited to any finding.
- **arrow-rs details.** Of the 34 maps, 32 are default-hasher by declaration and 2 by inference (`maps_by_hasher` in `static.json`). In `arrow_writer`, libc `memcmp`/`bcmp` holds 205,809 to 207,506 samples per profile, nearly as much as the hashing group, and is in no bucket (next point).
- **By construction** the static half does not see macro-generated code or maps behind generic parameters it does not model, and libc `memcmp`/`bcmp` samples are in no finding's share (D3-21; `round3/detector/README.md`, "Known blind spots" and "Limits of the hot half").

## 4. Results

### Where the time goes (confirmed groups, three profiles each)

Shares are percentages of the workload's samples in profiles A / B / C. Full tables: `round3/results/profile/cqlite/HOTSPOTS.md` (R3-000009, R3-000010, R3-000011) and `round3/results/profile/arrow-rs/HOTSPOTS.md` (R3-000022, R3-000023, R3-000024).

| group | codebase, workload | A / B / C | lowest | what happened |
|---|---|---|---|---|
| H2, type string parsed per decoded value (six physical functions) | CQLite `decode` | 66.99 / 66.28 / 69.15 | 66.28 | slot 1: WON |
| `__bcmp_ifunc_target` (libc key compare) | CQLite `partition_lookup` | 36.38 / 35.67 / 37.91 | 35.67 | slot 4: WON |
| allocator bucket (H3) | CQLite `read` | 29.95 / 31.42 / 30.27 | 29.95 | regrouped once, closed with no rule |
| `equal_same_length`, `Try::branch` on `ComparatorType` | CQLite `decode` | 20.06 / 21.08 / 23.37 and 18.59 / 18.42 / 19.26 | 20.06, 18.42 | inside slot 1's mechanism and target cases (D3-36); not separate rules |
| `memcpy` bucket | arrow-rs `arrow_reader` | 14.17 / 14.12 / 14.47 | 14.12 | largest arrow-rs group; ranked below slot 4's, so not attempted |

Slot 4 is the next-ranked confirmed group after H2 by lowest share over both codebases' tables (D3-36).

### Predictions (registered before fix code)

| rule | workload | target cases | P-share | P-probe | attempted |
|---|---|---|---|---|---|
| `type-string-parse-per-decoded-value` (slot 1, H2) | `decode` | 30 of 31 | 0.35 to 0.59 | 0.35 to 0.59 | yes |
| `out-of-line-bcmp-on-short-key-map-hit` (slot 4) | `partition_lookup` | 6 of 6 | 0.73 to 0.93 | 0.73 to 0.93 | yes |

Sources: the "P-share" and "P-probe" sections of `docs/rules/type-string-parse-per-decoded-value.md` and `docs/rules/out-of-line-bcmp-on-short-key-map-hit.md`. Neither range lay wholly above 1 − T, so neither predictor would have skipped either slot.

### Nulls that back the verdicts and cross-checks (40 sessions each)

<!-- verdict-table -->

| workload | b, whole workload, 40 sessions | b, whole workload, first 20 | sessions replaced | record |
|---|---|---|---|---|
| `decode` | 0.0128 | 0.0275 | 2 | R3-000016 |
| `read` | 0.0069 | 0.0126 | 3 | R3-000020 |
| `partition_lookup` | 0.0103 | 0.0192 | 0 | R3-000039 |

### Verdicts (confirmation runs, 20 sessions each, none rejected)

<!-- verdict-table -->

| rule | statistic | ratio | 95% interval | b | T | verdict | P-share held | P-probe held | record |
|---|---|---|---|---|---|---|---|---|---|
| `type-string-parse-per-decoded-value` | 30 targets | 0.6151 | 0.6043 to 0.6278 | 0.0273 | 0.0549 | **WON** | no: smaller gain than predicted | no: same range, same miss | R3-000033 |
| `type-string-parse-per-decoded-value` | whole `decode` workload (31 cases) | 0.6253 | 0.6148 to 0.6379 | 0.0275 | 0.0549 | WON | — | — | R3-000033 |
| `out-of-line-bcmp-on-short-key-map-hit` | 6 targets (= whole workload) | 0.6606 | 0.6533 to 0.6675 | 0.0192 | 0.05 | **WON** | no: larger gain than predicted | no: same range, same miss | R3-000043 |

For slot 1, T is twice the whole-workload band over the null's first 20 sessions (0.0275), which is the larger of the two bands; 1 − T is 0.9451 (`round3/results/attempts.md`). For slot 4, twice the band is below the floor, so T is 0.05.

Per case in slot 1's confirmation (R3-000033): the three lowest and three highest target cases, and the one case that is not a target.

<!-- verdict-table -->

| case | ratio | 95% interval | record |
|---|---|---|---|
| `decode/type_udt` | 0.3828 | 0.3714 to 0.3976 | R3-000033 |
| `decode/type_tuple` | 0.4399 | 0.4284 to 0.4541 | R3-000033 |
| `decode/wide_row_primitives` | 0.5322 | 0.5219 to 0.5430 | R3-000033 |
| `decode/type_text` | 0.7255 | 0.7067 to 0.7474 | R3-000033 |
| `decode/type_frozen` | 0.7363 | 0.7228 to 0.7516 | R3-000033 |
| `decode/type_json` | 0.7689 | 0.7437 to 0.7985 | R3-000033 |
| `decode/vint_decode` (not a target; never calls the decode entry) | 1.0273 | 1.0101 to 1.0499 | R3-000033 |

`decode/vint_decode`'s interval lies above 1 and inside T; it is not flagged as a regression, and nothing is claimed from it. The 5-session screen of the same code read 1.0011 (0.9997 to 1.0024) for that case (R3-000019). The other 24 target cases lie between 0.5616 and 0.7063 (`results` in R3-000033).

Per case in slot 4's confirmation (R3-000043):

<!-- verdict-table -->

| case | ratio | 95% interval | record |
|---|---|---|---|
| `lookup_throughput/1000_lookups` | 0.6113 | 0.6067 to 0.6166 | R3-000043 |
| `index_lookup_cold/position_0` | 0.6539 | 0.6280 to 0.6751 | R3-000043 |
| `lookup_distribution/sequential_access` | 0.6685 | 0.6617 to 0.6752 | R3-000043 |
| `cache_operations/borrow_trait_lookup` | 0.6722 | 0.6678 to 0.6759 | R3-000043 |
| `index_lookup_warm/hot_keys` | 0.6797 | 0.6719 to 0.6886 | R3-000043 |
| `lookup_distribution/random_access` | 0.6806 | 0.6611 to 0.7068 | R3-000043 |

Per-case ratios are not claims.

### Ruler check (planted changes on `decode`, 20 sessions each, whole workload)

<!-- verdict-table -->

| planted change | required | ratio | 95% interval | T | result | sessions replaced | record |
|---|---|---|---|---|---|---|---|
| slowdown (`r3/cal-slow`, `6b6780495ca6`) | LOST | 1.1677 | 1.1617 to 1.1727 | 0.0549 | LOST: passes | 2 | R3-000037 |
| no-op (`r3/cal-noop`, `9b3d6b01184f`) | TIED | 0.9993 | 0.9863 to 1.0108 | 0.0549 | TIED: passes | 3 | R3-000038 |

Slot 1's confirmation ran before either calibration and was provisional until the second passed (D3-40, D3-44). No planted change was run on `partition_lookup`, `read` or any arrow-rs workload.

### Cross-checks (10 sessions each; whole-workload ratio)

<!-- verdict-table -->

| rule | other workload | ratio | 95% interval | T | REGRESSION flags | record |
|---|---|---|---|---|---|---|
| `type-string-parse-per-decoded-value` | `read` | 0.9935 | 0.9877 to 1.0001 | 0.05 | none | R3-000034 |
| `type-string-parse-per-decoded-value` | `partition_lookup` (second try) | 1.0027 | 0.9657 to 1.0443 | 0.05 | none | R3-000046 |
| `out-of-line-bcmp-on-short-key-map-hit` | `read` | 1.0012 | 0.9932 to 1.0091 | 0.05 | none | R3-000044 |
| `out-of-line-bcmp-on-short-key-map-hit` | `decode` | 0.9776 | 0.9563 to 0.9957 | 0.0549 | none | R3-000045 |

All four are inside T and nothing is claimed from them. Two things are reported and not explained: slot 4's `decode` cross-check interval lies wholly below 1 (R3-000045) although the fix is in the index reader, and the planted no-op on the same workload and null did not show that (R3-000038); the cause is unknown. In slot 1's `partition_lookup` cross-check one case, `lookup_throughput/1000_lookups`, has an interval from 0.9616 to 1.3072 (R3-000046); its lower end is below 1 + T, so it is not flagged, and ten sessions cannot say more.

### Runs that gave no verdict

| run | outcome | record |
|---|---|---|
| `decode` null, first launch | `refused` before any session: both arms were given at one path (controller error) | R3-000015 |
| `partition_lookup` null, first try | `NOISE_GATE_FAILED` after 20 valid sessions; 4 rejected on host load | R3-000021 |
| `partition_lookup` null, relaunch | `aborted` by a signal with no session completed: the controller's session ended and took the night script with it (D3-41). Not a noise-gate failure, so the controller did not count it toward the cap of three | R3-000035 |
| `partition_lookup` null, second noise-gate-counted try | `NOISE_GATE_FAILED` after 33 valid sessions; 4 rejected on host load | R3-000036 |
| slot 1 probe timing run | kind `probe`, never a result: the probe binary was slower than the base, target ratio 1.4552 | R3-000017 |
| slot 1 screens, attempts 1 and 2 | provisional: 0.5276 (0.5147 to 0.5449) and 0.6070 (0.6054 to 0.6087) | R3-000018, R3-000019 |
| slot 1 `partition_lookup` cross-check, first try | `NOISE_GATE_FAILED` after 7 valid sessions; 4 in a row rejected on host load | R3-000040 |
| slot 4 probe timing run | kind `probe`, never a result: the probe binary was 5.5065 times slower than the base | R3-000041 |
| slot 4 screen, attempt 1 | provisional: 0.6583 (0.6506 to 0.6667) | R3-000042 |

A failed, refused or aborted run issues no ratio, band or verdict (the two failed nulls do hold per-case times for their 20 and 33 valid sessions), and the branch under test did not change between tries, so a retry could not select a result. `partition_lookup`'s usable null (R3-000039) is the third noise-gate-counted try, the last the protocol allows, and the fourth launch. Every rejection in R3-000021, R3-000036 and R3-000040 was a host-load rejection, 1-minute load 4.02 to 5.77 against the limit of 4 (`sessions[].rejection` in those records; `round3/results/attempts-null.md`).

### Tests

| what | commit | result | record |
|---|---|---|---|
| arrow-rs base, five runs | `f90e0613` | 3136 passed, 0 failed, each run | R3-000001 to R3-000005 |
| CQLite base, five full test-gate runs | `d2ae6d8d` | `RESULT: PASS`, each run | R3-000025 to R3-000029 |
| slot 1, attempt 2 as screened | `1d5bb6174f19` | **`RESULT: FAIL`: the `fmt` component only**; every test component passed | R3-000030 |
| slot 1, attempt 2 plus the formatting-only commit | `01446a09faf1` | `RESULT: PASS` | R3-000032 |
| slot 4, attempt 1 | `6cb668ba71c7` | `RESULT: PASS` | R3-000031 |

In every CQLite test-gate run the gate's own `tooling-tests` component was SKIP and it declared 14 or 15 components as census gaps (`summary` in each record). No arrow-rs branch exists, so its suite gated nothing.

## 5. What the two winners did

**Slot 1, `type-string-parse-per-decoded-value`, branch `r3/type-string-parse-per-decoded-value` at `01446a09faf1`: 0.6151, WON (R3-000033).**

CQLite's block-path value decoder, `SSTableReader::parse_value_with_schema_type`, is handed the column's CQL type as a string with every value, parses it into a type tree, converts that into a second tree, decodes, and drops both. The fix puts a small per-thread memo in front of the parse: the exact type-string bytes map to the already-resolved comparator, successful results only; it stops inserting at 256 entries (no eviction) and does not store keys longer than 256 bytes (`round3/results/attempts.md`; D3-33). The branch adds four unit tests and one integration test; the integration test returns early when its reader fixture is absent. No signature on the path changes.

- **Two attempts, one rule fixed before either screen.** Attempt 1 used a fast non-keyed hash map for the memo and screened at 0.5276 (R3-000018); attempt 2 is the same code with the standard library's default map and screened at 0.6070 (R3-000019). A reviewer found that CQLite's own policy forbids the non-keyed map on untrusted string keys. The choice rule, written before either screen, was: take attempt 2 if its screen is below 1 − T, otherwise attempt 1 with the finding reported (D3-33). Attempt 2 was taken. Screens are 5 sessions and are not results, so this round does not show how much the policy costs.
- **The fix that won keeps SipHash on the hot path**, on a memo keyed by short strings. The rule this round's detector looks for says to replace SipHash on a hot map. That tension is recorded in D3-33 and is not resolved here.
- **The screened and confirmed binaries differ** by the formatting-only commit (section 1; D3-38, D3-39): one file, a trailing comment moved to its own line. The bench binaries' sha256 values differ (`cand.rev.sha256` in R3-000019 and R3-000033).
- **What the win means.** The bench entry forwards verbatim to production code, so the per-value parse is CQLite's. But the only production caller sits on the legacy and fall-back block path, not on the path the `read` workload times, and the bench calls the entry with the same string back to back (`docs/rules/type-string-parse-per-decoded-value.md`, "What a win would and would not mean"). The claim is "the block-path value decode entry, called with a type string, got faster". The `read` cross-check stayed inside T (R3-000034).
- **Not measured:** the memo's memory, and its behaviour with more than 256 distinct type strings or across many threads.

**Slot 4, `out-of-line-bcmp-on-short-key-map-hit`, branch `r3/out-of-line-bcmp-on-short-key-map-hit` at `6cb668ba71c7`: 0.6606, WON (R3-000043).**

Each hit in the partition-index lookup map ended with a call to libc's `bcmp` on a 16-byte key. The fix splits the private map in two inside `index_reader/lazy.rs`: keys of at most 16 bytes are held by value in the table as a length and two words and compared in line; longer keys keep the old map and slice equality. No `unsafe`, no new dependency, no public type touched (`round3/results/attempts.md`; D3-37).

- **One attempt.** Its screen was wholly below 1 − T, which under the rule fixed before the screen sent it to confirmation (D3-40, R3-000042).
- **The gain is not the compare alone.** The fix also changes how short keys are hashed and removes the load of the key bytes through a pointer, and the compiler no longer inlines the lookup into one bench closure. All of that was recorded before any screen (D3-37). The confirmed ratio corresponds to removing about 96% of the compare group, which the entry had called out of reach for the compare alone, and in two cases the gain exceeds the group's highest share (`docs/rules/out-of-line-bcmp-on-short-key-map-hit.md`, "Outcome"). No run in this round separates these effects. The rule is paid for as "hold short keys inline in the table", not as "compare short keys in line".
- **What the win means.** The bench looks up 10 keys of 16 bytes, all present, in a map of 10 entries. The claim is "a hit on a short key in the index lookup map got faster". It says nothing about longer keys, misses, or maps too large for the cache, and the `read` cross-check stayed inside T (R3-000044). The absolute time at stake per lookup is a few instructions.
- This is the same lookup round 2's fix changed. The round 3 base already contains that fix (D3-28), so slot 4's ratio is against a base that has it.

## 6. Predictor scorecard, and what did not win or stayed empty

### Predictor scorecard

<!-- verdict-table -->

| rule | P-share | P-probe | probe reading `h` | confirmed ratio | P-share held | P-probe held | record |
|---|---|---|---|---|---|---|---|
| `type-string-parse-per-decoded-value` | 0.35 to 0.59 | 0.35 to 0.59 | 1.0 in all 30 target cases | 0.6151 | **no** (gain smaller than predicted) | **no** (same miss) | R3-000033 |
| `out-of-line-bcmp-on-short-key-map-hit` | 0.73 to 0.93 | 0.73 to 0.93 | 1.0 in all 6 target cases | 0.6606 | **no** (gain larger than predicted) | **no** (same miss) | R3-000043 |

- **Neither predictor held in either slot.** In both, the confirmed interval lies wholly outside the range, not only the point: slot 1's lower end (0.6043) is above 0.59 and slot 4's upper end (0.6675) is below 0.73.
- **The probe never differed from share.** In both benches the precondition holds on every call by the bench's construction, which both entries said in advance. The probe timing runs agreed with the by-hand counts: 0.99999998 of decoded values repeated a type string (R3-000017), and every lookup was a hit on a key of at most 16 bytes with exactly one compare (R3-000041). So this round has **no case in which the two predictors disagree**, and it cannot say which is better. It can say that a counting probe did not help where the uncertainty was in what the replacement costs, not in how often the pattern occurs; both entries named that limit before the fix (`docs/rules/type-string-parse-per-decoded-value.md` and `docs/rules/out-of-line-bcmp-on-short-key-map-hit.md`, "P-probe").
- **The misses went in opposite directions**, so no single correction to the method follows from two data points. For slot 1 the entry's pre-named suspect for a miss above 0.59 is the replacement lookup costing more than the 15% of the parse it was assumed to cost (or the fix serving only primitive type names); for slot 4 the pre-named suspects for a low miss were effects outside the compare group, and the fix's change to hashing was added to them before measurement (D3-37). Neither was tested. Why each prediction missed is not established.
- **As a go/no-go filter the ranges were not tested**: neither range would have skipped a fix that won, and the round has no case where a range said "skip".
- **Thin evidence.** Two rules, one codebase, one host. For context only, from round 2's own records and not combined with the above: round 2 registered one share-based prediction per rule or proposal, and one of five held (`docs/specs/2026-11-26-round-3-design.md`, section 1).

### What stayed empty

- **Slot 2 (arrow-rs): empty.** 48 sites, none shown hot; best lower bound 0.0079% of a case (D3-35; section 3). No arrow-rs rule, fix, null or calibration exists. Empty is the result: the paid rule did not find a paying site in the second codebase through this detector, with the `arrow_writer` caveat of section 3.
- **Slot 3 (CQLite, new site): empty.** 1228 findings, 41 with samples in `read`, none shown hot; best lower bound 2.1943% of a case against the 3% floor (D3-32; section 3).
- Neither slot was refilled, as the design requires.

### What was closed, skipped or left open

- **H3 (allocator in `read`): regrouped once, closed with no rule.** Grouping allocator samples by the type being built, the largest group (`Column`) holds 11.05 / 10.87 / 10.79% of the bucket against the 25% needed (R3-000012, R3-000013, R3-000014; `round3/results/profile/cqlite/H3-regroup.md`). 56.80 to 60.96% of the bucket could not be credited to any type, so the data fails to show a 25% group and cannot rule one out; that file says so itself. It also records one lead the closure leaves behind: in a single case, `get_partition_big`, `Column` holds 39.92 / 39.36 / 39.33% of the allocator samples. The criterion was fixed at workload level, so H3 stays closed.
- **H6 (`type-name-match-per-clustering-value`): not re-measured; open.** The design gave it one confirmation at the new session count. Its round 2 branch does not apply to the round 3 base: the cherry-pick conflicts in `row_framing.rs`, because CQLite #4558 rewrote the parser the fix changed. By the rule agreed at approval the branch was not adapted (D3-7 c, D3-28). Whether the re-measurement is dropped is the owner's decision and **has not been made** (D3-45). For context only: round 2 left H6 INCONCLUSIVE at 0.9110 with T 0.0881 (R2-000042 in `round2/results/ledger.jsonl`). The design's goal of "a resolved verdict for H6, or a statement that this host cannot resolve it" is not met either way.
- **The 40-session protocol for small target sets was never used.** It was added because of H6 (D3-4); both attempted rules had 6 or more target cases, so whether 40 sessions narrow a small set's band enough is still unknown.
- **Slot 1, attempt 1** (non-keyed map) was screened and not taken (above). It was never put through the test gate or confirmed.
- **Proposals: none.** Neither fix needed a public-API change, and no `r3-proposal/` sizing run is in the ledger.
- **The round 2 hasher fix** was rebased and merged into CQLite as PR #4660 before the base was taken (D3-12, D3-24, D3-28). The merged commit is not the commit round 2 measured, and round 3 did not measure it (D3-6).

## 7. Limitations

- **One shared host; a measurement window that was often not quiet.** In the first two nights the host was quiet for under two of the ten hours (D3-30). Two nulls and one cross-check failed the noise gate on host load (R3-000021, R3-000036, R3-000040), one null was lost to a session end (R3-000035), and six of the completed runs replaced sessions rejected on host load (R3-000016, R3-000019, R3-000020, R3-000037, R3-000038, R3-000045); neither confirmation did (R3-000033, R3-000043). The gate rejects busy sessions; it cannot prove the kept ones were undisturbed.
- **The ruler was checked on `decode` only.** `partition_lookup`'s WON rests on its null (R3-000039) and on no planted-change run on that workload. That null is the last allowed try after two noise-gate failures, and round 3 has only that one completed band for the workload.
- **arrow-rs has no null, no calibration and no fix**, because no rule was attempted there (D3-37). Nothing in this round says the referee works on arrow-rs benches.
- **The screened and confirmed binaries of slot 1 differ** by a formatting-only commit allowed by the owner after the test-gate failure (D3-39). The confirmed commit was not screened.
- **Slot 4's gain is confounded** with a hashing change and a change in inlining (D3-37); the rule's stated mechanism is not isolated.
- **Detector.** Tuned on CQLite; one rule; shares are lower bounds; frozen before arrow-rs, so defects found later could not be fixed (D3-21). In `arrow_writer` it left hashing worth up to 38.21% of a case unplaced (section 3). The arrow-rs case filters hide whatever only the dropped cases reach (D3-17). arrow-rs was measured with debug info in the bench profile and on a newer compiler than it pins (D3-31, D3-16).
- **The probe was uninformative by construction.** Both benches exercise the pattern on every call, so the predictor question was not really tested (section 6).
- **Two attempted rules.** Any statement about predictors or rules in general is two observations in one codebase.
- **Small, cache-resident data.** `partition_lookup` is 10 keys in a 10-entry map; `decode` decodes fixed buffers with a fixed type string. Costs can differ on large or varied data. Slot 4's benchmark is close to a microbenchmark of the fixed code.
- **Wall time is the metric**, Criterion's median on a pinned core; `perf stat` counters are recorded and not used for verdicts.
- **`bench` profile**, not CQLite's release profile; inlining can differ.
- **Correctness is tested by CQLite's test gate only.** It passed on both confirmed commits (R3-000032, R3-000031), with its own declared gaps (section 4, Tests).
- **Target sets come from the profiles that motivated the fix**, as in round 2.
- **One model, one budget**: one fix agent per slot, at most two attempts.
- **Base-suite runs were close together**: five arrow-rs runs within four minutes and five CQLite runs within an hour, so a test that fails with load or time of day would not show (D3-25, `round3/results/base-tests-cqlite.md`).
- **Controller calls and process errors** are listed in section 2 and in D3-8, D3-15 and D3-25 (a stray test-gate run before any measurement, a mixed commit, work dispatched inside the window before measurement existed). None touches a ledger record.
- **Final review.** A fresh agent on the most capable model reviewed this document, the catalogue, both entries and both fix diffs read-only on 5 December. It found no number that disagrees with its record and no must-fix item; its should-fix items and notes are applied in this text, and its two corrections to the rule entries are appended to them.

## 8. Reproducing this

```sh
cd /home/dev/projects/machsmith
. round3/env.sh                                   # always first

# build a bench binary at a revision (prints path and sha256)
round3/build.sh cqlite r3/base decode
round3/build.sh cqlite r3/type-string-parse-per-decoded-value decode

# the test gate for a branch (appends a kind "tests" record)
round3/test.sh cqlite r3/type-string-parse-per-decoded-value

# one confirmation run (takes the lock, waits for a quiet host)
round3/preflight.sh cqlite
work/target/r3-tool/debug/r3 run --kind confirm --codebase cqlite --workload decode \
  --base work/r3-bins/cqlite/d2ae6d8d8f6d/decode \
  --cand work/r3-bins/cqlite/01446a09faf1/decode \
  --targets round3/results/targets/type-string-parse-per-decoded-value.json \
  --null R3-000016 --rule type-string-parse-per-decoded-value

# the detector, both halves, for one workload (see round3/detector/README.md)
round3/detector/scan.sh <tree> parquet work/r3-bins/arrow-rs/f90e061326bd/arrow_writer \
  work/r3-profile/arrow-rs/A/arrow_writer work/r3-profile/arrow-rs/B/arrow_writer \
  work/r3-profile/arrow-rs/C/arrow_writer --out round3/results/detector/arrow-rs-f90e0613

# traceability of this document
python3 round3/check_citations.py --writeup docs/results/2026-12-round-3-rules-that-generalise.md
```

A null older than the protocol allows cannot back a new verdict, so a rerun needs its own null first. `<tree>` is the worktree the bench binary was built from; if it is another checkout, give its absolute path with `--source-prefix` (D3-32).

Where things are:

| what | where |
|---|---|
| ledger (append-only) | `round3/results/ledger.jsonl` |
| decisions (append-only) | `round3/DECISIONS.md` |
| design, plan, brief | `docs/specs/2026-11-26-round-3-design.md`, `docs/plans/2026-11-27-round-3/README.md`, `docs/prompts/2026-11-26-round-3-rules-that-generalise.md` |
| codebases, bases, filters | `round3/codebases.json`, `round3/results/clone.json` |
| profiles and hot-spot tables | `round3/results/profile/cqlite/`, `round3/results/profile/arrow-rs/`, `HOTSPOTS.md` in each |
| detector, its scans and the recall check | `round3/detector/`, `round3/results/detector/` |
| rule entries with predictions and outcomes | `docs/rules/type-string-parse-per-decoded-value.md`, `docs/rules/out-of-line-bcmp-on-short-key-map-hit.md`; index `docs/rules/README.md` |
| target case lists | `round3/results/targets/` |
| probe counter readings | `round3/results/probe/` |
| nulls, attempts and screens, ruler check | `round3/results/attempts-null.md`, `round3/results/attempts.md`, `round3/results/ruler-check.md` |
| base-suite and intermittent lists | `round3/results/base-tests-cqlite.md`, `round3/results/intermittent-cqlite.md`, `round3/results/base-tests-arrow-rs.md`, `round3/results/intermittent-arrow-rs.md` |
| H3 regrouping | `round3/results/profile/cqlite/H3-regroup.md` |
| CQLite branches | `work/cqlite-r3`: `r3/<rule-id>` (fixes), `r3-probe/<rule-id>` (probes), `r3/cal-slow`, `r3/cal-noop` (ruler) |
| referee source and pinned build | `round3/referee/`, `round3/results/referee.sha256` |
