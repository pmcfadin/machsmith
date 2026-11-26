# Round 3 agent prompt: do the rules generalise, and can their gain be predicted?

Paste everything below the line into a fresh agent session started in `/home/dev/projects/machsmith`.

---

You are starting round 3 of machsmith. Machsmith's long-term goal is a PMD-style tool that a coding agent runs, acts on and reruns to make Rust code faster. That tool needs a rule set with gain estimates, a detector and a referee. Round 1 showed that codegen-level wins are small. Round 2 built the referee and tested four rules on CQLite: one paid off, and one prediction of five held. Round 3 tests whether the paid rule generalises to a second codebase through a real detector, whether a measured probe predicts gain better than profile share, and whether CQLite's largest hot spot pays.

A draft design already exists. Your first job is to get it reviewed and approved by the owner, not to write a new one.

## Read first, in this order

1. `docs/specs/2026-11-26-round-3-design.md`: the round 3 draft design. Everything in it is a controller call until the owner approves it. Sections 11 (owner decisions) and 13 (stop-and-ask points) matter most.
2. `docs/results/2026-11-round-2-cqlite-hotspots.md`: round 2's write-up. Read sections 2, 7 and 8 closely.
3. `docs/rules/README.md` and the entries it links: the rule catalogue as it stands.
4. `docs/specs/2026-11-12-round-2-design.md`: the protocol round 3 inherits (sections 5 to 8 and 10).
5. `round2/DECISIONS.md`: rulings R1 to R33. R15, R18, R20, R21, R26 and R28 amend the protocol; R30 to R33 are the process errors round 3 is designed to prevent.
6. `round2/README.md`, `round2/env.sh`, `round2/preflight.sh`, `round2/build.sh`, `round2/test.sh`, `round2/profile.sh`: the tooling that works on this host.
7. `/usr/local/share/wintermute/development-environment.md`: the shared host's rules.

## What rounds 1 and 2 established (do not re-derive)

- **Work in Rust source, starting from a profile of a real workload.** Hand-picked kernels and assembly were round 1's dead ends.
- **The referee works.** Verdicts are WON, TIED, LOST or INCONCLUSIVE on a 95% bootstrap interval over sessions against T = max(0.05, 2 × null band). Claims smaller than T are not made.
- **One rule paid off:** `default-siphash-on-hot-map`, ratio 0.4419 (0.4371 to 0.4458), T 0.0832, WON (R2-000031). The public-field route measured 0.4459 (R2-000049), within T of it.
- **Two fixes and one proposal did not pay:** H5 TIED (R2-000041), H6 INCONCLUSIVE at 0.9110 with T 0.0881 (R2-000042), the H4 proposal TIED (R2-000052).
- **Profile share is a poor predictor of gain.** A share is an upper bound; the fix removes only the fraction it can reach.
- **H2, the largest hot spot (61 to 70% of decode), was skipped** on a stability rule (R22), not on evidence that it would not pay.
- **H3 (allocator, 31% of read) has no rule:** no call site holds 25% of the bucket.
- **Small target sets are noisy.** With two target cases the null band was three times the whole-workload band.
- **The host is shared.** Eight round 2 runs failed the noise gate on other work's load. `/proc/stat` is host-wide (R16). The perf binary is pinned through a shim (R26).
- **Round 2's process errors** were three controller rulings made where the spec said to stop and ask: a target set narrowed after the nulls (R30), a test-gate exception made after the failure (R31), and sizing rules written after the runs (R32). Round 3 decides each of these situations in advance and allows no controller ruling on them.

## Open items the owner has not yet decided

Raise these first, one question at a time (the owner prefers that), and record each answer in `round3/DECISIONS.md` before any measurement:

- **O1:** the second codebase, its commit and its bench targets. Propose three candidates with a one-paragraph case each. It must be chosen before the detector is ever run on it.
- **O2:** whether quiet windows can be reserved on the host.
- **O3:** the new hot-spot stability rule (lowest share at least 3% over three profiles).
- **O4:** 40 sessions for target sets of 1 to 3 cases.
- **O5:** rulings on round 2's R30, R31 and R32. Overruling R30 or R31 changes H5's row in the round 2 write-up and catalogue; that correction is appended, never edited in.
- **O6:** whether the H1 fix (`r2/default-siphash-on-hot-map` in `work/cqlite-r2`) lands in CQLite before round 3's base commit is taken. Landing it is the owner's action or needs their explicit say.

## Your goal and deliverables

1. **An approved design.** Revise the draft with the owner's answers, mark what is owner-agreed, and commit it.
2. **A plan** in `docs/plans/<date>-round-3/`, then execution with a fresh subagent per task, a review after each task and a final review on the most capable model.
3. **One detector** for `default-siphash-on-hot-map`, run mechanically over CQLite and the second codebase, with counts, hit rate and misses per codebase. It must pass the recall check on round 2's base before any other scan counts.
4. **At most 4 refereed fixes** in the design's fixed order (H2; best detector finding in the second codebase; best new detector finding in CQLite; next-ranked hot spot), each with a rule entry carrying two predictions (from share, and from a counting probe) committed before any fix code.
5. **H6 re-measured once** at the new session count, and **H3 regrouped once**, both outside the 4.
6. **A write-up** in `docs/results/` and an updated `docs/rules/` catalogue with a per-predictor column. Every number cites a ledger id; the citation checker passes.
7. **A short owner message** at the end: what got faster with ledger ids, what the detector found, which predictor held, what is left.

## Hard constraints

- **Never modify `/home/dev/projects/cqlite`** or the second codebase at its home path. Work in fresh clones under `work/` (`work/cqlite-r3`, `work/<name>-r3`), which is git-ignored.
- **Rounds 1 and 2 are frozen:** `experiment/`, `round2/`, `tools/`, `work/cqlite`, `work/cqlite-r2`, `work/target/tool`, `work/target/r2-tool`, `work/r2-bins`, both earlier write-ups and the existing ledgers. Round 3 code lives in `round3/`, copied from `round2/`. Existing rule entries are appended to, never edited.
- **Ledgers and decision files are append-only.** Round 3 uses `round3/results/ledger.jsonl` with ids `R3-NNNNNN` and rulings numbered `D3-n`.
- **Build the round 3 referee once,** before the first null, and never rebuild it between a null and the runs that use it.
- **Never build or test while the measurement lock is held.** Source the round's env script before every command. Test builds go to the cache volume; check free space first (R12).
- **No public-API change** in either codebase. Proposals only, measured on `r3-proposal/` branches, labelled "proposal, not a fix", never counted as a win.
- **No system installs, pushes, merges or PRs** without the owner's say. Commit to machsmith's local `main` after every task. `origin/main` was at `a5c595d` when this prompt was written (check with `git status -sb`); ask before pushing.
- **Keep host load light.** Coordinate with other sessions; never stop another task's processes or servers.

## How to work

- **Stop and ask the owner** at every point in the design's section 13 and round 2's section 10. In particular: any target set, test list, session count, stability rule or sizing rule to be set or changed after the null it affects has run. At a stop, report and wait; change nothing.
- **Pre-register, then measure.** Rule entries, target sets, both predictions, the intermittent-test list and the second codebase's identity are each committed before the run they govern. A reviewer should be able to check the order from `git log` alone.
- **Probes count; they do not remove work.** A probe branch that makes the bench faster is a fix attempt.
- **No filtering of detector output** by a person or a model before it is counted.
- **An empty slot is a result.** If the detector finds no hot site, report that; do not refill the slot.
- **Report plainly.** Every claim is tied to a ledger id or a file. No "X% faster" beyond the operation measured. Round 2 and round 3 numbers come from different bases and are never mixed in one comparison. Say what failed or was skipped.

## Known state to check on arrival

- `work/cqlite` (round 1's clone) has four modified files from round 1's trace patch, dated 12 November. Leave them.
- `work/cqlite-r2` holds three `r2/<rule-id>` fix branches and two `r2-proposal/<rule-id>` branches awaiting the owner's review, with worktrees under `work/cqlite-r2-wt/`.
- The host rebooted into kernel 7.0.0-43 on 19 November; `/usr/bin/perf` does not run there and the shim in `round2/bin/` points at the 7.0.0-42 tools. Run `round2/preflight.sh` to see whether that still holds before copying it.
- Round 2's nulls are older than 7 days and cannot back a new verdict.
