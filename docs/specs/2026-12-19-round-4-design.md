# Round 4 design: a CQLite speed-up loop that an agent runs on request

Status: **owner-approved in conversation, 19 December 2026** (after a builder check; its two open questions answered by the owner as the base and rebase rules in 5.4 and 7). Every decision marked **(owner)** was put
to the owner one question at a time and answered; the direction itself is D3-47. Items marked
**(controller call)** were proposed by the controller and not objected to; section 9 lists them with
their cost if wrong. Section 10 is left to the builder.

Read with: `docs/PROGRESS.md` (where the project stands), `docs/results/2026-12-round-3-rules-that-generalise.md`
(the last round's results), `round3/README.md` and `round3/DECISIONS.md` (the tooling this round reuses
and the rulings behind it, D3-1 to D3-48).

## 1. Why

machsmith's measure of success is speed-ups merged into CQLite (owner, 18 December). Three rounds showed
which part of the project produces them:

- every win came from the same loop: take a fresh profile, pick the top hot spot, have an agent write a
  Rust source fix, and let the referee decide (R2-000031, R3-000033, R3-000043);
- the rule catalogue did not generalise: round 3's detector found no hot site in CQLite or arrow-rs;
- gain predictions held 1 time in 9 across rounds 2 and 3;
- the full research protocol cost about 10 days per round, much of it lost to the shared host's noise.

Round 4 turns the loop into a tool: a CQLite-specific skill an agent runs when asked to make CQLite
faster, built on round 3's tooling, with a cheap daytime screen and an unattended overnight confirmation.

## 2. Goals, non-goals, anti-goals

Goals:
- Land #4731 and #4732 through CQLite's full merge checklist.
- A skill that takes an agent from "make CQLite faster" to a CQLite PR ready to merge, for internal
  (non-API) fixes.
- A fast daytime screen on instruction counts, and an overnight queue that runs nulls, confirmations and
  cross-checks unattended.
- An end-to-end read workload, so every PR states whether real reads got faster.
- The first real use: a fresh profile of CQLite `main` after both PRs merge, and the loop run on its top
  hot spot.

Non-goals:
- A general CLI or support for other projects (owner: wait until a second project needs it).
- A nightly loop that picks targets and opens PRs on its own (owner: after A has a few merged wins). The
  overnight queue in section 6 is its first piece, nothing more.
- Detectors, gain predictors, rule entries written before code.
- Assembly, compiler flags, PGO (round 1).
- Changes to CQLite's public API without the owner's approval (section 7).

Anti-goals (a failure even if it "works"):
- A PR whose numbers the referee did not produce, or that hides an end-to-end slowdown or a "no
  measurable change".
- Merging without the owner (section 7), or skipping any step of CQLite's merge checklist.
- A verdict backed by a stale null (section 5.4) or by a referee build other than the pinned one.
- Measurement outside the quiet window.
- Editing round 1 to 3 artefacts (`experiment/`, `round2/`, `round3/`, their ledgers, decision logs and
  write-ups). Round 4 copies, it never edits.

## 3. Fixed constraints

- **Host:** the shared Zen 5 dev box (round 3's). `perf_event_paranoid=2`: user-space counters only
  (`instructions:u`, `cycles:u` work). perf goes through round 2's pinned shim (R26).
- **Quiet window:** measurement (nulls, confirmations, cross-checks, planted-change checks, profiles)
  starts inside 22:00 to 08:00 host time and is scheduled to end before 08:00 (D3-23). Builds, tests,
  screens and CQLite gates run outside it or alongside it, never during a measurement.
- **CQLite's rules apply to everything sent upstream:** issue → branch `issue-<N>-<slug>` from
  `origin/main` → full gate on Linux, detached (`scripts/flow/gate-detached.sh`), read the summary, never
  the log → PR → roborev via `scripts/flow/roborev-review.sh` → `scripts/flow/premerge-assert.sh` →
  `gh pr merge --auto --squash --delete-branch`. A rebase voids the gate and roborev. Read CQLite's
  `CLAUDE.md` "Delivery" and `docs/development/merge-gate.md` before the first PR.
- **Dataset root** for CQLite's gate: `work/cqlite-r3/test-data/datasets` (verified 18 December,
  D3-48), exported as `CQLITE_DATASETS_ROOT`.
- **Disk:** builds and caches on `/home/dev/.cache-dev` (check `df` first; round 3 kept a 60 GiB
  margin); the `ws0` corpus (about 2.8 GB) on the projects volume under `work/`.
- **Large reads:** CQLite's `docs/development/perf-corpus-and-containment.md` requires containment for
  large corpus runs (`test-data/scripts/perf-run-contained.sh`); an uncontained cold read once hung the
  host. Read it before the first `ws0` run.

## 4. Approaches considered

| approach | trade-off | chosen |
|---|---|---|
| **A. CQLite skill on round 3's tooling** | quickest to the next PR (days); paths and bench names stay CQLite-specific | **yes (owner)** |
| B. General `machsmith` CLI with per-project config, skill on top | cleaner and ready for other projects; one to two weeks before the next PR, with one user | no: wait for a second project |
| C. Nightly loop that runs on its own from day one | most PRs for least attention; opens PRs before anyone knows how often a passed screen wins | later, after A has a few merged wins |

## 5. The loop

### 5.1 Workloads (owner)

| workload | role | what it is |
|---|---|---|
| `read` (9 cases), `decode` (31), `partition_lookup` (6) | find, screen, confirm, cross-check | CQLite's Criterion benches in `cqlite-core`, as rounds 2 and 3 ran them |
| `ws0` | end-to-end measure | `ws0-scan-bench` (`tools/ws0-corpus-gen/src/bin/scan_bench.rs`): `Database::execute_streaming` over every row of the full-size deterministic corpus from `tools/ws0-corpus-gen` (4M rows, about 2.8 GB, uncompressed `nb`), warm passes |

`ws0` does not see LZ4 decompression or the BTI path; the BTI corpus (`gen-perf-corpus-bti.sh` +
`bti_perf_scan`) is added later if a fix targets either. CQLite records about 10% drift between sessions
for `ws0`, so it is only ever measured interleaved within a session, as the referee already does.
`export_throughput` is not used: it times no read.

### 5.2 Steps

1. **Profile.** A fresh profile of CQLite `main` on the three Criterion workloads, ranked into hot spots
   with an upper bound on what removing each would gain, using round 3's `profile.sh`,
   `profile_record.py`, `attribute.py` and `hotspots.py`. Re-profile when `main` has moved enough that
   the top hot spot may have changed, or when the last profile's top hot spot is marked tried.
2. **Pick** the top hot spot not marked tried (5.6), and the target cases where it is at least 3% of
   samples (round 3's rule).
3. **Fix.** A fresh fixing agent gets the profile, the hot spot and the rule catalogue in
   `docs/rules/` as hints, and writes an internal fix on a branch. It writes a short hypothesis (what the
   fix removes, and whether it works through instructions or memory behaviour) for the issue draft. No
   predicted ratio.
4. **Review.** A separate fresh agent reviews the diff before the screen, including against CQLite's own
   policies (round 3's reviewer caught a forbidden non-keyed hasher this way).
5. **Screen** (5.3), in the daytime.
6. **Queue** the best passing attempt for overnight confirmation (section 6).
7. **Confirm** overnight: the referee's confirmation on the target workload, cross-checks on the other
   Criterion workloads, and the `ws0` end-to-end run.
8. **Deliver** a win through CQLite's route (section 7).
9. **Record** the outcome in `docs/PROGRESS.md` and the hot spot's status (5.6).

### 5.3 Fast screen (owner)

- Count `instructions:u` on the fix's target cases, base against candidate, one run each. Instruction
  counts barely move with host load, so it runs in the daytime.
- **Pass:** instructions on the target cases fall by at least 5%.
- **Declared exception:** the fixing agent may state in the hypothesis, before the screen, that the fix
  works through memory behaviour (fewer misses, an avoided copy). Such a fix skips the instruction rule
  and goes straight to the queue. Every exception is logged with its later verdict, so the exception's
  own hit rate can be judged.
- A screen is never a result and never appears in a PR as one.

### 5.4 Rigor in day-to-day mode (owner)

Kept:
- **Confirmation:** interleaved sessions, 95% bootstrap interval, WON/TIED/LOST/INCONCLUSIVE against
  T = max(0.05, 2b), exactly as round 3's referee does: 20 sessions, or 40 when the target set has 1 to
  3 cases, with the band taken at the same session count (D3-4, D3-13) **(controller call)**.
- **Base (owner):** one fixed base per profile. The CQLite commit that was profiled is the base; every
  fix attempt on that profile branches from it and is measured against it. A new base is taken only
  when the agent re-profiles (5.2 step 1).
- **Nulls** per workload, on that base (base against a byte-identical copy). A null is good for
  **14 days**, or until the bench's own source files or fixtures, the Rust toolchain, the host kernel or
  the `ws0` corpus changes, whichever comes first, and always when the base changes (owner). Other
  CQLite commits do not make a null stale. The skill checks before queueing a confirmation and queues
  the null first when needed.
- **Benchmark data:** the referee's dataset root is checked against the base's pinned dataset with
  CQLite's `fetch-datasets.sh --verify-only`; if the pin differs, a fresh root is fetched, and that
  counts as a fixture change (nulls rerun) **(controller call)**. Round 3's referee hard-codes
  `work/cqlite-datasets-r3`; the copy in `loop/` takes the root from configuration.
- **Planted-change check** (a planted slowdown must come out LOST, a no-op TIED), once per workload,
  including `ws0`, before that workload's first verdict.
- **Ledger:** every measurement appended automatically, with the referee binary's sha256, as round 3
  does.
- **Cross-checks** on the other workloads, plus the `ws0` end-to-end run.

Dropped: rule entries and predicted ratios written before code; per-fix write-ups and citation checks
(the PR body is the write-up, `docs/PROGRESS.md` gets a row).

Narrowed: the decision log records only departures from this design and the owner's decisions.

Full mode (design, plan, pre-registration, write-up with citation checks) is used only for results that
will be published.

### 5.5 Bar for a PR (owner)

A fix becomes a PR when its confirmation is **WON on its target workload** and **no cross-check and no
`ws0` run shows a REGRESSION** (a case whose interval lies wholly above 1 + T). Every PR states the `ws0`
end-to-end result plainly, including "no measurable change".

### 5.6 Effort per hot spot (owner)

- Up to **3 screened attempts** per hot spot, each by the fixing agent, each reviewed; the best passing
  attempt is confirmed. One confirmation per hot spot.
- A hot spot whose confirmation is TIED, LOST or INCONCLUSIVE, or with no passing attempt, is marked
  **tried**, with the reason and the commit, and is not attempted again unless the code around it
  changes.

## 6. Overnight queue (owner)

- The skill appends confirmation jobs (and any null or planted-change job a confirmation needs) to a
  queue file.
- A systemd user timer starts at 22:00 and works through the queue in order: stale nulls and
  planted-change checks first, then confirmations with their cross-checks and `ws0` runs. It stops
  launching anything that cannot finish before 08:00, takes round 3's lock, and respects the noise gate
  and its retry rules.
- Results go into the ledger. Before 08:00 the run writes a short morning report: what ran, verdicts,
  failures, what is still queued.
- The timer never touches GitHub. Issues, PRs and anything else leaving the machine happen only in an
  agent session the owner can see.

## 7. Delivery and authority

- **Rebase after a win** (owner): the PR branch is the fix rebased onto current `main`. If the rebase is
  clean and nothing changed on `main` since the base touches the files the fix changes or the code its
  target benches run, the PR goes ahead without a new confirmation, and its body says the numbers were
  measured on base `X` and the fix was rebased unchanged. If the rebase conflicts or those files
  changed, the fix goes back in the queue for one more confirmation against a base that includes those
  changes before any PR.
- **Internal fixes** (owner): after a WON confirmation, the agent opens the issue (component, problem,
  change, evidence with ledger ids, costs and limits, public surface: none, acceptance criteria; as
  #4729 and #4730 do), builds the branch, runs the full gate, opens the PR, runs roborev and
  `premerge-assert`, then **stops**. The owner merges. A roborev blocker is fixed, the gate rerun, and
  the PR brought back to the owner. Revisit auto-merge after about five PRs merged without changes.
- **#4731 and #4732** (owner, earlier answer): the one exception, decided before this rule. Run the full
  checklist and **merge them**: #4731 first; then rebase #4732 onto the new `main`, rerun its full gate
  and roborev, and merge it.
- **Public-API changes** (owner): a fix that changes a public API, CLI verb or flag, binding surface or
  on-disk behaviour stops at an issue holding a proposal and a sizing measurement from a throwaway
  branch, labelled "proposal, not a fix". Nothing more is built until the owner approves; after approval
  it follows CQLite's OpenSpec route and this loop's checks.

## 8. Order of work

1. Land #4731 and #4732 (section 7). Update `docs/PROGRESS.md`.
2. Scaffold `loop/` from `round3/` and the skill; the `ws0` workload in the referee; the screen; the
   queue and timer; the morning report.
3. Build the `ws0` corpus; nulls and planted-change checks on all four workloads, in the window.
4. Fresh profile of CQLite `main` (after both merges), pick the top hot spot, run the loop to a verdict.
5. Record in `docs/PROGRESS.md`.

## 9. Controller calls (approved with the design; cost if wrong)

| call | cost if wrong |
|---|---|
| New tooling lives in `loop/`, copied from `round3/`; the skill alongside it; rounds 1 to 3 stay frozen | a later move or rename |
| New ledger and decision log in `loop/` (`L4-NNNNNN` records, `D4-n` rulings) | none beyond naming |
| `docs/rules/` is handed to the fixing agent as hints; new rules are appended there only when a fix wins | hints that mislead the agent; caught by the screen |
| The first loop run waits for both PRs to merge, so it profiles what is left | a few days' delay if the merges stall |
| Every milestone updates `docs/PROGRESS.md` (owner asked that progress be documented) | none |
| Round 3's session-count rule kept: 40 sessions for 1 to 3 target cases | longer nights for small target sets |
| Dataset root checked against the base's pin; a new pin counts as a fixture change | one extra night of nulls when CQLite bumps its datasets |

## 10. Left to the builder

- How the referee runs `ws0`: `ws0-scan-bench` prints JSON pass times, not Criterion output, so the
  referee needs a second workload kind. Passes per session (the estimate of 3 warm passes, about 25
  minutes per 20-session confirmation, is unmeasured), the warm-up rule, and the per-session statistic.
- How instruction counts are taken per Criterion case (e.g. `perf stat -e instructions:u` around a
  filtered bench run in profile mode, or round 3's probe counters), and how the 5% is computed over
  several target cases.
- Queue format, timer unit, locking, and the morning report's form and location.
- The skill's file layout and wording (it is written for agents; keep it short).
- How the hot-spot "tried" list is stored.
- Whether to re-profile before every pick or on a schedule.
