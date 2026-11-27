# Round 3 design: do the rules generalise, and can their gain be predicted?

Status: **owner-approved, 27 November 2026 (D3-7)**, with the owner's answers to O1 to O6 (section
11; D3-1 to D3-6 in `round3/DECISIONS.md`) and three additions agreed at approval (sections 9 and
13). Text marked **(owner-agreed, D3-n)** was decided item by item; the calls in section 12 were
approved with the design as a whole. Written on
26 November 2026 by the round 2 controller. The owner agreed the direction on 25 November 2026 (grow
the rule sample, fix the gain estimate, run one detector for real, add a second codebase, get lower
noise). Everything still marked **(controller call)** is listed in section 12 with its cost if wrong;
those calls were the round 2 controller's and are now approved.

Read with: `docs/results/2026-11-round-2-cqlite-hotspots.md` (round 2's write-up, sections 7 and 8),
`docs/specs/2026-11-12-round-2-design.md` (the protocol this round inherits) and
`round2/DECISIONS.md` (rulings R1 to R33).

## 1. Why

Machsmith's long-term goal is a PMD-style tool that a coding agent runs, acts on and reruns to make
Rust faster. That tool has three parts: a rule set with gain estimates, a detector, and a referee.
After round 2:

- the referee works (it refused two plausible fixes and a 71-file proposal);
- one rule of four paid off (`default-siphash-on-hot-map`, R2-000031);
- one prediction of five held, so gain estimates are not usable for ranking;
- no detector exists: each rule has a written detection recipe that has never been run as a tool, and
  every rule was found and tested in the same codebase.

Round 3 asks three things:

1. **Does a rule generalise?** Run the one paid rule's detector mechanically over CQLite and a second
   codebase. Does it find the known site, and does it find new sites that pay?
2. **Can the gain be predicted?** For each rule, register two predictions before the fix: one from
   profile share (round 2's method) and one from a probe that counts how much of the hot spot the fix
   can reach. Which one holds?
3. **Does the largest hot spot pay?** H2 (type string parsed per decoded value, 61 to 70% of decode)
   was skipped in round 2 on a stability rule, not on evidence.

## 2. Goals, non-goals, anti-goals

Goals:
- One detector, run as a tool, with its findings, hit rate and misses reported for two codebases.
- At most 4 refereed fixes (section 7), each with a rule entry and two pre-registered predictions.
- A resolved verdict for H6, or a statement that this host cannot resolve it.
- A write-up in `docs/results/` and an updated `docs/rules/` catalogue with a per-rule record of
  which predictor held.

Non-goals:
- The full tool. Round 3 builds one detector and no agent loop.
- New detectors for rules that have not paid (H5's and H6's rules stay as written entries).
- Compiler levers, assembly, PGO (round 1).
- Large or cold-cache data. The benches stay as their projects ship them; the limit is restated.

Anti-goals (a result is a failure even if it "works"):
- Everything in round 2's list (spec section 2), unchanged.
- A detector whose output a person or an LLM filtered before it was counted.
- A second codebase chosen after looking at where the detector hits.
- A probe that is the fix under another name, reported as a prediction.
- A rule, target set, test-gate exception or sizing rule first written down after the run it governs
  (round 2's R30, R31 and R32).

## 3. Fixed constraints

Inherited from round 2 unless stated:

- CQLite and the second codebase are read only at their home paths. Work in fresh clones
  `work/cqlite-r3` and `work/<name>-r3`; one branch per rule, `r3/<rule-id>`, cut from the recorded
  base commit. Probe branches are `r3-probe/<rule-id>`, proposal branches `r3-proposal/<rule-id>`.
- **CQLite base (owner-agreed, D3-6):** CQLite's GitHub `main` immediately after the H1 fix's PR is
  merged, recorded once in `round3/DECISIONS.md` and not moved. The controller rebases
  `r2/default-siphash-on-hot-map` onto current `main` in a fresh clone, runs CQLite's gate and opens
  the PR; the owner merges. Round 2's `7f9abe36` is not reused: its profiles and nulls are more than
  7 days old and `main` has moved 50 commits since. The owner's local checkout (still at `7f9abe36`)
  is not the source of the base. Until the merge, only work that needs no round 3 base goes ahead:
  the plan, the detector and its recall check (section 9).
- Builds via the env script and `msx_cargo`, into `work/target/`; test builds on the cache volume
  (R12). Toolchain as pinned; perf pinned through the shim (R26).
- Rounds 1 and 2 are frozen: `experiment/`, `round2/`, `work/cqlite`, `work/cqlite-r2`,
  `work/target/r2-tool`, `work/r2-bins`, both earlier write-ups and `docs/rules/` entries as they
  stand (round 3 appends, never edits). Round 3 code lives in `round3/`, copied from `round2/`.
- New ledger `round3/results/ledger.jsonl`, ids `R3-NNNNNN`, append-only. New decision ledger
  `round3/DECISIONS.md`, rulings numbered `D3-n` so they cannot be confused with ledger ids.
- The referee is built once into `work/target/r3-tool`, before round 3's first null, and not rebuilt
  until the round ends. Any referee change the plan needs lands before that build.
- No public-API change. Proposals only, as round 2's section 8.
- No pushes, merges or PRs without the owner's say. Machsmith commits go to local `main`.
- No own builds or tests during own measurement windows (the lock rule).

## 4. Codebases and workloads

**CQLite:** the same three workloads (`read`, `decode`, `partition_lookup`), all cases.

**Second codebase (owner-agreed, D3-1):** `apache/arrow-rs`, the `parquet` crate, at tag `59.3.0`
(commit `f90e061326bd821a7af09281d9e92de6f3b603d9`, the version CQLite's `Cargo.lock` pins), cloned
to `work/arrow-rs-r3`. Workloads: the bench targets `arrow_reader`, `arrow_writer` and `metadata`.
It was chosen from three candidates before any detector existed and without reading any candidate's
source for hash maps. Still to verify, before anything else is done with it: that the crate and the
three benches build and run offline on the pinned toolchain, and that its tests can gate a branch. A
bench target that cannot be built or run is dropped, not replaced, unless the owner says otherwise.

The requirements it was chosen against:
- be Rust, build on the pinned toolchain, and be something the owner cares about being faster;
- ship its own Criterion benches for user-visible operations, runnable offline;
- have a test suite that can gate a branch;
- be chosen, with its workloads (at most 3 bench targets), **before** the detector is run on it.

The choice, the commit and the workloads were recorded in `round3/DECISIONS.md` (D3-1) before any
scan.

## 5. Profiling and hot-spot stability

Round 2's method (spec section 5 and R17, R23, R26, R27), with two changes fixed now:

- **Three profiles per workload, same core, at different times**, instead of two.
- **Stability is judged on a group, on its lowest share (owner-agreed, D3-3).** A hot spot is a named
  group of frames, written down before profile B is taken. It is confirmed when its share is at least
  3% in all three profiles. The share used for prediction is the **range** from lowest to highest of
  the three; a prediction made from it must use the lowest for the gain and may not assume the
  highest. Round 2's "within 2 points" rule is dropped.

Why: the 2-point rule exists to reject hot spots that are not there. H2 read 64.31, 61.12 and 69.63
(R2-000014); it is plainly there, and the rule threw it out for moving by 3 points at 60. A floor on
the lowest share rejects phantoms; a range carries the instability into the prediction, where it
belongs. Cost: a spot that swings between 3% and 30% is confirmed, with a wide and honest range.

This is a change to a measurement rule between rounds, made before any round 3 profile exists. The
owner approved it as drafted on 27 November 2026 (D3-3).

## 6. The referee

Round 2's sections 6.1 to 6.7 as amended (R15, R18, R20, R21), with these changes, all fixed before
the first null:

- **Session counts by target-set size (owner-agreed, D3-4).** 20 valid sessions when the rule has 4 or
  more target cases; **40** when it has 1 to 3, for both the null statistic and the confirmation.
  The null for a workload therefore runs 40 sessions, and a 20-session band is computed from its
  first 20. Reason: with two target cases round 2's band was 0.0441 (T 0.0881), three times the
  whole-workload band, and H6 could not be called. Doubling sessions should narrow the band by about
  a third; whether that is enough is a result, not an assumption.
- **Target cases are chosen by one mechanical rule:** the cases where the group's flat-profile share
  is at least 3% in all three profiles. A branch-stack profile may narrow the set to the cases a
  specific call site reaches only when the rule entry is for that call site, the narrowing uses the
  same 3% floor, and the entry is committed before the workload's null is run. After the null, target
  sets do not change. (This is R30's situation, decided in advance.)
- **Intermittent tests are found before any branch.** The base suite is run 5 times; a test that
  fails in some runs but not all is listed as intermittent, one that fails in all as pre-existing. A
  branch is blocked by any failure outside both lists. No test joins a list after a branch has been
  tested. (R31's situation, decided in advance.)
- **Proposal sizing rules are part of this spec (owner-agreed, D3-5):** round 2's R32 as written,
  including the three-try cap.
- **Probe screens** (section 8) are 5-session screening runs, kind `probe`, never a verdict.
- **Second codebase:** its own null, its own ruler calibration (planted slowdown must be LOST,
  planted no-op must be TIED), its own base-suite runs. Nothing is carried over from CQLite.
- **Quiet windows (owner-agreed, D3-2).** The owner reserves windows when no other agent builds;
  every null, calibration, confirmation, cross-check and sizing run is scheduled inside one. The gate
  and its thresholds are unchanged. The hours are not yet named; the controller asks for them before
  the first null. On 27 November the host's load average was about 10 from outside the dev
  container, so without a window no run can start.

T, the verdict table, the noise gate, the three-try cap, cross-checks and the record format are
unchanged. The citation checker (`round2/check_citations.py`) is copied and pointed at both ledgers.

## 7. What is attempted

At most **4 fixes**, in this order, each with at most 2 screened attempts and one confirmation:

| # | item | codebase | condition |
|---|---|---|---|
| 1 | H2, type string parsed per decoded value | CQLite decode | confirmed under section 5 |
| 2 | best new detector finding | second codebase | section 9's ranking; predicted range not entirely above 1 − T |
| 3 | best new detector finding | CQLite | as above; not the site round 2 fixed |
| 4 | next-ranked confirmed hot spot in either codebase | either | as round 2's 7.1 |

Outside the 4:

- **H6 re-measurement.** The round 2 branch `r2/type-name-match-per-clustering-value`, rebased onto
  the round 3 base with no other change, gets one confirmation at the new session count against a
  round 3 null. Both results are reported side by side. It is a second look at an INCONCLUSIVE result
  under a rule fixed before the look; it is not a new fix and the prediction (0.891 to 0.937) is not
  rewritten.
- **H3 (allocator in read), one grouping attempt.** Group allocator samples by the type being built
  instead of by call site. If one group holds 25% of the bucket in all three branch-stack profiles,
  it becomes a candidate for slot 4. If not, H3 is closed as "no rule" with the table.
- Proposals, sized last, as round 2.

An empty slot is a result: "the detector found no hot site in X" is reported as such, and the slot is
not refilled from outside the order above.

## 8. Rule entries and the two predictions

A rule entry is `docs/rules/<rule-id>.md`, committed before the branch's first code commit, with
round 2's fields and two predictions instead of one:

- **P-share:** round 2's method. An Amdahl bound from the group's lowest share (section 5) and the
  fraction the author expects the fix to remove, with the reasoning.
- **P-probe:** the same bound, but with the removable fraction **measured**. The probe is
  instrumentation on a throwaway branch `r3-probe/<rule-id>`: counters on the profiled path that say
  how often the rule's precondition holds (for example, how often one chunk covers the window; how
  many parses hit the same type string). It runs under the bench in a 5-session screen. The entry
  states the counter, its reading and the range derived from it.

Rules for the probe:
- It counts; it does not remove work. A branch that makes the bench faster is a fix attempt, not a
  probe, and counts toward the two attempts.
- Its branch is never tested, never measured for a verdict and never reported as a result.
- Both predictions are committed in the same commit, before any fix code exists.

"Held" is unchanged: the confirmation point estimate is inside the range. The catalogue gains a
column per predictor. With at most 4 fixes this is thin evidence about predictors, and the write-up
says so; round 2's H5 probe (made after the fact by the fix agent) is cited as context, not counted.

## 9. The detector

One detector, for `default-siphash-on-hot-map`: a `HashMap`/`HashSet` with the default hasher whose
`get`, `contains_key`, `insert` or `entry` is reached on a hot path.

- **Static half:** a deterministic program (a script over `syn`, a Clippy or dylint lint, or a
  rustc-driver pass: the builder chooses, section 13) that lists every default-hasher map and its
  access sites as `file:line`, with the key type. No LLM and no hand filtering between its output and
  the counts. Same input, same output.
- **Hot half:** join the access sites with the profile. A finding is **hot** when the group "hashing
  plus probe plus key compare attributed to that site" is at least 3% of a case in all three
  profiles. Ranking is by lowest share.
- **Reported, per codebase:** maps found, access sites found, hot findings, and for each hot finding
  whether it was fixed, its verdict and whether the predictions held. Also: findings the profile
  could not attribute (inlining), counted, not dropped.
- **Recall check:** on CQLite at round 2's base `7f9abe36` the detector must report
  `IndexData::key_lookup` and rank it first for `partition_lookup`. If it does not, the detector is
  not ready and no scan of the second codebase is counted. This check uses round 2's profiles and
  needs no new measurement. Round 2 has two flat profiles of `partition_lookup` (A, R2-000011; B,
  R2-000012), not three, so for the recall check only, "hot" means at least 3% in both
  (owner-agreed, D3-7).
- **Honest scope:** the detector is tuned on the one site it is checked against. Its hit rate on the
  second codebase is the only untuned number, and the write-up says which is which.

## 10. Deliverables

1. `round3/`: referee copy, profile scripts, detector, probe helpers, ledger, results.
2. `docs/rules/`: new entries; appended outcomes; `README.md` extended with round 3 rows and the
   per-predictor columns. Round 2 rows are not edited.
3. `docs/results/<date>-round-3-<slug>.md` in the earlier style: every number cites a ledger id;
   detector counts per codebase; predictor scorecard; what did not win and why; limitations.
4. `round3/DECISIONS.md`, kept current.
5. A short owner message: what got faster with ledger ids, what the detector found, which predictor
   held, what is left.

## 11. Decisions only the owner can make

All six were answered on 26 and 27 November 2026, one question at a time, and recorded in
`round3/DECISIONS.md` before any measurement.

| # | decision | owner's answer | ruling |
|---|---|---|---|
| O1 | Which second codebase, at which commit, with which bench targets | `apache/arrow-rs` `parquet` at tag `59.3.0` (`f90e0613`); `arrow_reader`, `arrow_writer`, `metadata` | D3-1 |
| O2 | Whether quiet windows can be reserved | yes; the owner names the hours before the first null | D3-2 |
| O3 | Section 5's stability rule (lowest share ≥ 3% over three profiles, replacing "within 2 points") | approved as drafted | D3-3 |
| O4 | 40 sessions for target sets of 1 to 3 cases | approved as drafted | D3-4 |
| O5 | Rulings on round 2's R30, R31, R32 (recorded as R33) | all three upheld, process errors noted; R32 adopted for round 3. H5's row in the round 2 write-up and catalogue is unchanged and no correction is appended | D3-5 |
| O6 | Whether the H1 fix lands in CQLite before round 3's base is taken | yes, the internal route: the controller prepares the PR, the owner merges, and the base is `main` right after the merge | D3-6 |

## 12. Controller calls

| # | decision | why | cost if wrong |
|---|---|---|---|
| C1 | New CQLite base, fresh clone (now owner-agreed, D3-6: GitHub `main` after the H1 merge) | old profiles and nulls are stale; base should include the landed fix | round 2's numbers are not comparable with round 3's; they are never mixed in one table row |
| C2 | Three profiles, group share, lowest-share floor (now owner-agreed, D3-3) | H2 was lost to a rule aimed at phantoms | a wildly unstable spot is confirmed; its range shows it |
| C3 | 40 sessions for small target sets (now owner-agreed, D3-4) | round 2 could not call H6 | twice the quiet time; may still not be enough |
| C4 | Two predictions per rule, probe counts only | share alone held 1 of 5 | probes cost an agent task and a screen each; 4 data points settle little |
| C5 | One detector, for the one paid rule | a detector for an unpaid rule finds things not worth fixing | the paid rule may be the least general of the four |
| C6 | Second codebase chosen before any scan (done, D3-1) | hit rate must be untuned | the chosen codebase may have no hot map at all; that is reported as the result |
| C7 | At most 4 fixes, fixed order, empty slots stay empty | bounded effort; no refilling after seeing results | fewer data points than round 2 |
| C8 | H6 re-measured once, outside the 4 | the result is open and the branch exists | a second look can be read as fishing; both results are shown |
| C9 | H3 gets one regrouping attempt, then closes | stable 31% share with no rule is worth one more look | an agent task spent for a likely "no rule" |
| C10 | Intermittent list from 5 base runs before any branch | R31 was decided after the failure | five full suite runs per codebase |
| C11 | Round 3 code copied into `round3/`, referee rebuilt once | round 2 stays reproducible | duplication |

## 13. Stop-and-ask points

Round 2's section 10, plus:

- any target set, test list, session count, stability rule or sizing rule to be set or changed after
  the null it would affect has run. There are no controller rulings on these in round 3: stop;
- the recall check (section 9) failing after two detector attempts;
- the second codebase's ruler failing calibration, or its base suite failing in a way that blocks
  every branch;
- the round 3 CQLite base failing round 2's ruler check;
- three completed nulls with b above 5% on any workload (ruler broken), or R21's soft cap reached;
- an arrow-rs bench target with too many cases for a 40-session run to fit inside a quiet window:
  the controller reports the case count and the time per session and proposes a case filter; the
  owner approves the filter before any profile of that target is taken (D3-7);
- the H6 branch failing to rebase cleanly onto the round 3 base: it is not adapted (D3-7).

At a stop: report and wait, change nothing.

## 14. Left to the builder

The detector's implementation route; the layout of `round3/`; how probe counters are read out of a
bench run; whether the referee needs code for the 40-session protocol or only its protocol constant;
how the allocator samples are grouped by type for H3; report formatting.
