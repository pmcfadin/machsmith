# Round 3: do the rules generalise, and can their gain be predicted? Implementation plan

**Spec:** `docs/specs/2026-11-26-round-3-design.md` (owner-approved 27 November 2026, D3-7). Read it
first; this plan argues from it and does not repeat its reasoning. Brief:
`docs/prompts/2026-11-26-round-3-rules-that-generalise.md`. Decisions: `round3/DECISIONS.md`.

**Goal:** one detector for `default-siphash-on-hot-map` run mechanically over CQLite and arrow-rs
`parquet`; at most 4 refereed fixes in the spec's fixed order, each with two predictions registered
before any fix code; H6 re-measured once; H3 regrouped once; a write-up and catalogue in which every
number cites a ledger id.

**How it is executed:** one fresh subagent per task, a review by a second fresh agent after each
task, a commit to machsmith's local `main` after each task, and a final review on the most capable
model (Task 21). The controller runs the referee and writes rule entries; fix agents write fixes.

## Global constraints

- **Never modify `/home/dev/projects/cqlite`.** arrow-rs has no home path on this host; its clone is
  `work/arrow-rs-r3`.
- **Frozen:** `experiment/`, `round2/`, `tools/`, `work/cqlite`, `work/cqlite-r2`,
  `work/cqlite-r2-wt`, `work/target/tool`, `work/target/r2-tool`, `work/r2-bins`, both earlier
  write-ups, both earlier ledgers. Existing `docs/rules/` entries are appended to, never edited.
- **Append-only:** `round3/results/ledger.jsonl` (ids `R3-NNNNNN`) and `round3/DECISIONS.md`
  (`D3-n`).
- **Env first:** `. round3/env.sh` before every command. Builds only through `msx_cargo <name>` into
  `work/target/<name>`; test builds on the cache volume (`/home/dev/.cache-dev/targets/machsmith-r3/`),
  after checking free space (60 GiB cache, 10 GiB projects, as R12).
- **Lock:** never build or test while `work/r3.lock` is held; every build and test script calls
  `r3_require_unlocked`.
- **Referee built once** into `work/target/r3-tool` (Task 9), before the first null. Development and
  its tests use `work/target/r3-dev`. After Task 9 no file under `round3/referee/` changes.
- **Measurements only inside the owner's quiet windows** (D3-2). The hours are asked for before
  Task 12 and recorded.
- **No public-API change** in either codebase; proposals on `r3-proposal/<rule-id>` only.
- **No installs, pushes, merges or PRs** without the owner's say. The one exception already granted
  is the H1 PR (D3-6).
- **Pre-register, then measure.** Each of these is committed before the run it governs, so the order
  can be read from `git log`: the second codebase (done, D3-1), hot-spot groups (before profile B),
  intermittent-test lists (before any branch is tested), target sets and both predictions (before
  any fix code; call-site-narrowed target sets before the workload's null).
- **Stop-and-ask:** spec section 13 and round 2's section 10. At a stop: report, wait, change
  nothing. There is no controller ruling on a target set, test list, session count, stability rule
  or sizing rule after the null it affects.
- **Reporting:** every claim cites a ledger id or a file. Round 2 and round 3 numbers are never put
  in one comparison. Screens and probes are never results.

## State on 27 November 2026

| fact | evidence |
|---|---|
| `round2/preflight.sh` passes: perf 7.0.14 through the shim, kernel 7.0.0-43 | run 26 November |
| Host load average was about 10 from outside the dev container on 26 and 27 November, about 2 at 18:40 on the 27th | `uptime`, `/proc/loadavg` |
| Cache volume 134 GiB free, projects volume 185 GiB free | `df` |
| CQLite GitHub `main` at `cac6e7d29`; the owner's checkout still at `7f9abe36` | `git fetch` in `work/cqlite-r3` |
| H1 fix rebased onto `main` with no conflict as `issue-4651-index-lookup-fx-map` (`1c1462d3a`) in `work/cqlite-r3`; issue pmcfadin/cqlite#4651 open; full gate launched detached | `work/cqlite-r3`, `/home/dev/.cache-dev/gate/h1-pr/` |
| The full gate runs in a clone whose origin is GitHub (round 2's fallback, R10, was caused by a local-path origin) | gate launched without refusal; whether it certifies is not yet known |
| The round 2 referee hard-codes: workloads (`r2.rs:19`), `R2-` ids (`ledger.rs`), `cqlite_commit` in build manifests (`run.rs:172`), the CQLite datasets root, session counts (`run.rs:22-25`) | `grep` |
| arrow-rs `parquet` 59.3.0 has Criterion benches `arrow_reader`, `arrow_writer`, `metadata`; not yet built here | GitHub listing only |

## File map

```
round3/
  env.sh                 # sources experiment/env.sh; R3_* vars; perf shim; r3_require_unlocked
  bin/perf               # shim (copy of round2/bin/perf)
  DECISIONS.md           # D3-n, append-only
  STATUS.md              # one line per task, updated in each task's commit
  codebases.json         # per codebase: clone, base commit, package, features, workloads, env
  referee/               # copy of round2/referee, generalised (Task 2)
  build.sh test.sh profile.sh preflight.sh   # take a codebase argument
  attribute.py callers.py profile_record.py check_citations.py   # copies, with tests
  detector/              # static half (Task 3) and hot join (Task 4)
  probe/                 # helper to read probe counters out of a bench run (Task 5)
  results/
    ledger.jsonl
    clone.json  base-tests-<codebase>.md  intermittent-<codebase>.md
    profile/<codebase>/{A,B,C,A-br,B-br,C-br}/  HOTSPOTS.md  groups.json
    detector/<codebase>/{maps.json,sites.json,hot.json,SUMMARY.md}  recall-check.md
    targets/<rule-id>.json  attempts.md  attempts-null.md  ruler-check.md  windows.md
docs/rules/<rule-id>.md               # new entries; outcomes appended
docs/results/2026-12-round-3-<slug>.md
```

## Protocol constants (spec section 6; fixed before Task 9)

| constant | value | source |
|---|---|---|
| sessions, confirmation, 4 or more target cases | 20 | D3-4 |
| sessions, confirmation, 1 to 3 target cases | 40 | D3-4 |
| sessions, null | 40; the 20-session band uses the first 20 valid sessions | D3-4 |
| sessions, screen and probe / cross-check / proposal | 5 / 10 / 20 | spec 6, R32 |
| T | max(0.05, 2b), b on the verdict's own statistic and session count | round 2 spec 6.3 |
| quiet precondition / per-session load / sibling / foreign CPU | 2.0 for 10 min / 4.0 / 20% / 2% | R15, R18 |
| session replacements per run / tries per branch / sizing tries | 3 / 3 / 3 | round 2 spec 6.4, R32 |
| null tries with b above 0.05 / gate-failed nulls per workload | 3 / 3, at least 2 h apart | R20, R21 |
| hot floor, stability | 3% in all three profiles; prediction uses the lowest | D3-3 |
| H3 group floor | 25% of the allocator bucket in all three branch-stack profiles | spec 7 |

## Task index

Phase A needs no round 3 base and starts now. Phase B starts when the H1 PR is merged.

### Phase A: tools (no base needed)

**Task 0. H1 PR (controller; in progress).** Read the gate summary
(`/home/dev/.cache-dev/gate/h1-pr/gate-summary.txt`): own `run-id`, `tree-integrity: PASS`,
`dirty: no`, then component lines. On PASS: push `issue-4651-index-lookup-fx-map`, open the PR with
CQLite's template (`Closes #4651`, gate summary block, wiring evidence with the three callers of
`lookup_partition`, the statement that the ratio was measured at `7f9abe36` and not on `main`).
Roborev, `premerge-assert` and the merge are the owner's. On FAIL: report the failing component;
fix only what the branch caused. If `main` moves, the gate must be rerun after a rebase.

**Task 1. Scaffold `round3/`.** Copy `round2/` tooling (not `results/`, not `__pycache__`, not
`STATUS.md`). `env.sh` with `R3_ROOT`, `R3_LOCK=work/r3.lock`, `R3_LEDGER`, `R3_BINS=work/r3-bins`,
`R3_PERF`; perf shim. Rename ids to `R3-`, the test-mode ledger guard to the round 3 path. All
copied tests pass under `msx_cargo r3-dev test` and `python3 -m unittest`. Done when:
`git diff --stat` shows nothing outside `round3/` and the copied tests are green.

**Task 2. Generalise the referee.** Test-first, in `round3/referee/`:
- `codebases.json` drives workloads, package, features and environment; `--codebase` on every
  command; build manifests carry `codebase` and `commit` (40 hex); the CQLite datasets-root check
  applies to CQLite only.
- Session counts by target-set size as the table above; a run records `target_cases`,
  `sessions_protocol` and which band it used. `nullband` computes b for a target set at 20 (first
  20 valid sessions) or 40 sessions, chosen by the target-set size, never by a flag.
- New kind `probe`: 5 sessions, record carries no verdict, no b, no T.
- `check_citations.py` reads both ledgers and rejects a verdict-table row that cites ids from both.
Done when: tests cover each bullet, including that a 3-case target set cannot be run at 20
sessions without `protocol_deviation: true`.

**Task 3. Detector, static half.** A deterministic program in `round3/detector/` (route is the
builder's: `syn` script, lint or rustc pass) that lists every `HashMap`/`HashSet` using the default
hasher and every `get`, `contains_key`, `insert`, `entry` site on it as `file:line` with the key
type. Output is sorted JSON; two runs on the same tree are byte-identical. Tests use small fixture
crates (aliased imports, `HashMap::new()` with inferred types, struct fields, a map with an explicit
non-default hasher that must not be reported). It is developed against the fixtures and CQLite at
`7f9abe36` only. **It is not run on arrow-rs in this task.** Unresolvable receivers are counted in
an `unattributed` list, never dropped.

**Task 4. Detector, hot half, and the recall check.** Join sites with a flat profile's inlined
frames (reuse `attribute.py`'s symbolisation): the group for a site is hashing plus probe plus key
compare attributed to it. Then the recall check on `7f9abe36` with round 2's profiles A and B
(R2-000011, R2-000012), "hot" meaning at least 3% in both (D3-7): the output must contain
`IndexData::key_lookup`'s access in `lookup_partition`, ranked first for `partition_lookup`. Write
`results/detector/recall-check.md`. **Stop** if it fails after two detector attempts. After a pass,
the detector's code is frozen for the round; its commit is recorded in `DECISIONS.md`.

**Task 5. arrow-rs feasibility, and probe plumbing.** Clone `apache/arrow-rs` at `f90e0613` into
`work/arrow-rs-r3`. Without reading its source for hash maps and without running the detector:
build the three benches offline on 1.97.1 through `round3/build.sh`; list their Criterion cases;
time one unmeasured pass per target on a pinned core; find the test command that can gate a branch
and run it once. **Stop** (D3-7 b) if a 40-session run of any target would not fit a window: report
case counts and minutes per session and propose a filter by Criterion group name. A target that
cannot be built or run is dropped, not replaced. Also in this task: `round3/probe/`, a way for a
bench process to dump named counters at exit (an env-var-named file) and for `r3 run --kind probe`
to collect them, with a test.

### Phase B: baseline (after the H1 merge)

**Task 6. Bases.** Record the CQLite base (GitHub `main` right after the merge) and the arrow-rs
base in `DECISIONS.md` and `results/clone.json`; create `r3/base` in each clone. Rebase
`r2/type-name-match-per-clustering-value` onto the CQLite base as `r3/type-name-match-per-clustering-value`
with no other change. **Stop** (D3-7 c) if it does not apply cleanly.

**Task 7. Base suites, five runs each.** CQLite: the full gate if it certified in Task 0, else
round 2's fallback (R11), recorded as a deviation. arrow-rs: the command from Task 5. Lists
`intermittent-<codebase>.md` (fails in some of five) and `base-tests-<codebase>.md` (fails in all
five), committed before any branch is tested. Runs are spread out and `nice`d; none overlaps a
window. **Stop** if a base suite fails in a way that blocks every branch.

**Task 8. Pinned bench binaries.** Build the base bench binaries for all six workloads; build each
twice and compare sha256 as round 2's reproducibility check; write `binaries.json`.

**Task 9. Build the referee once (done before Task 7: `test.sh` appends its records with the pinned `r3` and never builds it).** `msx_cargo r3-tool build -p r3_referee`; record its sha256 and
the machsmith commit in `DECISIONS.md`. `preflight.sh` checks that sha from here on.

**Task 10. Profiles.** Ask the owner for the window hours first if not yet recorded (`windows.md`).
Per workload: profile A; write `groups.json` (named groups of frames; H2's group is R22's function
list, mapped to the base's symbols) and commit it; then B and C on A's core at different times.
For `read`: three branch-stack profiles (`-j any_call,u`). Ledger records of kind `profile`.
`HOTSPOTS.md`: per group, three shares, lowest, confirmed or not (3% in all three).

**Task 11. Detector scans.** Run the frozen detector on both bases, join with A, B, C. Commit
`maps.json`, `sites.json`, `hot.json` and `SUMMARY.md` per codebase exactly as produced: maps found,
access sites found, hot findings ranked by lowest share, unattributed count. This is the first time
the detector touches arrow-rs.

**Task 12. H3 regroup.** Group allocator samples in the three branch-stack profiles by the type
being built. One group at 25% of the bucket in all three makes H3 a slot 4 candidate; otherwise H3
closes as "no rule" with the table.

**Task 13. Rule entries, target sets, P-share.** For slot 1 (H2 if confirmed), slot 2 (best hot
finding in arrow-rs), slot 3 (best hot finding in CQLite that is not `key_lookup`'s fixed path) and
slot 4 (next-ranked confirmed hot spot in either codebase): the target set by the mechanical rule
(group share at least 3% in all three profiles; call-site narrowing only as spec section 6 allows),
`results/targets/<rule-id>.json`, and a draft entry with P-share. An empty slot is recorded as
empty. These commits precede the nulls.

**Task 14. Nulls and ruler calibration.** In windows: one 40-session null per workload that has a
rule or is a cross-check workload; `attempts-null.md`. Calibration per codebase on its busiest
workload: planted slowdown must be LOST, planted no-op TIED (`ruler-check.md`). **Stop** on a ruler
failure, on three completed nulls with b above 0.05, or at R21's cap.

### Phase C: fixes (one slot at a time, in order)

**Tasks 15 to 18. Slots 1 to 4.** For each non-empty slot:
1. Probe: a fresh agent writes counters on `r3-probe/<rule-id>` that say how often the rule's
   precondition holds on the profiled path; `r3 run --kind probe`. If the probe branch's screen
   ratio is below 1 − T it removed work: it counts as a fix attempt and the probe is redone.
2. The entry gains P-probe; both predictions are committed together, before any fix code. If both
   ranges lie entirely above 1 − T the slot is "not attempted" (if only one does, it is attempted
   and the write-up says which predictor would have skipped it).
3. A fresh fix agent (prompt: `fix-agent-prompt.md`) works on `r3/<rule-id>` from the entry and the
   profile only; at most 2 attempts, each screened (5 sessions).
4. A second fresh agent reviews the diff: internal only, no weakened test, does what the entry says.
5. `round3/test.sh`: blocked by any failure outside the two lists from Task 7.
6. One confirmation in a window at the session count the target-set size gives; up to 3 tries on
   `NOISE_GATE_FAILED`; then 10-session cross-checks on the codebase's other workloads.
7. Outcome appended to the entry: verdict, P-share held or not, P-probe held or not, paid off.

**Task 19. H6 re-measurement.** One confirmation of `r3/type-name-match-per-clustering-value`
against the round 3 read null at the session count its target-set size gives. The prediction
(0.891 to 0.937) is not rewritten. Reported beside R2-000042, never combined with it.

**Task 20. Proposals.** Any slot whose best fix needs a public-API change: proposal entry, sizing
run last, under R32 (D3-5).

### Phase D: write-up

**Task 21. Write-up, catalogue, final review, owner message.**
`docs/results/2026-12-round-3-<slug>.md` in the earlier style (answer; what was tested; detector
counts per codebase, tuned and untuned labelled; verdict tables; predictor scorecard; what did not
win; limitations; reproduction). `docs/rules/README.md` gains a round 3 section with a column per
predictor; round 2 rows untouched. `python3 round3/check_citations.py` passes. A final review by a
fresh agent on the most capable model, its findings fixed or listed. Then the owner message: what
got faster with ledger ids, what the detector found, which predictor held, what is left.

## What can leave a slot or the round short

- H2 not confirmed under D3-3, or its fix needing a public-API change (round 2's notes say to check
  `decode_value_for_bench` and the comparator signatures).
- No hot default-hasher map in arrow-rs, or none in CQLite beyond the fixed site: slots 2 and 3
  stay empty and that is the detector's result.
- Windows too short for 40-session runs of large workloads.
- CQLite's gate not certifying on this host, leaving the weaker fallback.
