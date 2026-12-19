# Round 4 agent prompt: a CQLite speed-up loop that an agent runs on request

Paste everything below the line into a fresh agent session started in `/home/dev/projects/machsmith`.

---

You are starting round 4 of machsmith. Its measure of success is speed-ups merged into CQLite. Three
rounds showed that wins come from one loop: profile CQLite, pick the top hot spot, have an agent write a
Rust source fix, and let the referee decide. Round 4 turns that loop into a CQLite-specific skill with a
cheap daytime screen and an unattended overnight confirmation. The design is approved; your job is to
plan it and build it, then use it once for real.

## Read first, in this order

1. `docs/PROGRESS.md`: where the project stands.
2. `docs/specs/2026-12-19-round-4-design.md`: **the approved design. It is the contract.** Section 7
   (authority) and the anti-goals in section 2 are hard limits.
3. `docs/results/2026-12-round-3-rules-that-generalise.md`, sections 1, 2 and 5.
4. `round3/README.md`, then `round3/DECISIONS.md` rows D3-23 (quiet window), D3-28, D3-33, D3-47 and
   D3-48.
5. CQLite's `CLAUDE.md` (in `work/cqlite-r3`, read `origin/main`'s copy), its "Delivery" and "The agent
   gate" sections, and `docs/development/merge-gate.md`, `docs/development/roborev-contract.md` and
   `docs/development/perf-corpus-and-containment.md` there.
6. `/usr/local/share/wintermute/development-environment.md`: the shared host's rules.

## Already decided (do not reopen)

Everything marked "(owner)" in the design. In short: the CQLite skill on round 3's tooling; workloads
`read`, `decode` and `partition_lookup`, plus the full-size warm `ws0-scan-bench` scan end to end; a PR
needs a win on its target workload and no REGRESSION in cross-checks or `ws0`; screen on
`instructions:u` at 5%, with a declared memory-behaviour exception; nulls good for 14 days or until a
listed change; a 22:00 queue timer that never touches GitHub; the agent stops at a merge-ready PR; API
changes stop at a sized proposal; 3 screened attempts per hot spot, then mark it tried.

## Your work, in order

1. **Land #4731 and #4732** (design section 7). This is the one place you merge. Run CQLite's full
   checklist on #4731 (roborev via `scripts/flow/roborev-review.sh`, `premerge-assert`, then
   `gh pr merge --auto --squash --delete-branch`). Then rebase #4732 onto the new `main`, rerun its full
   gate (detached, `CQLITE_DATASETS_ROOT` as in the design), roborev and `premerge-assert`, and arm its
   merge. The branches are in `work/cqlite-r3-wt/issue-4729` and `work/cqlite-r3-wt/issue-4730`. If
   roborev raises a blocker, fix it, rerun the gate and **stop and tell the owner** before merging that
   PR. Record each step in `round3/DECISIONS.md` (append a row, as D3-48 does) and update
   `docs/PROGRESS.md`.
2. **Plan.** Use the `superpowers:writing-plans` skill to write the implementation plan in
   `docs/plans/2026-12-19-round-4/README.md`, covering design section 8 steps 2 to 5 and settling
   section 10's builder items. Commit it before building.
3. **Build** per the plan, test-first where there is logic (the referee's `ws0` workload kind, the
   screen's arithmetic, the queue). Commit after each meaningful unit.
4. **Measure** in the quiet window only: the `ws0` corpus, then nulls and planted-change checks on all
   four workloads, via the queue and timer you built.
5. **Run the loop once for real**, after both PRs have merged: fresh profile of CQLite `main`, top hot
   spot, up to 3 screened attempts, confirmation overnight, and, if it wins, deliver it to a merge-ready
   PR and stop.
6. **Record** every milestone in `docs/PROGRESS.md` in the same commit.

## Stop and ask the owner (one question at a time; the owner prefers that)

- anything the design does not cover that would change what gets built or measured;
- any departure from the design, before you make it (record the answer as a `D4-n` row);
- a roborev blocker on any PR, and every merge outside #4731 and #4732;
- a fix that needs a public-API change (it stops at a sized proposal);
- disk on `/home/dev/.cache-dev` under a 60 GiB margin, or anything that would touch other projects'
  files;
- a noise gate that fails three tries on the same run.

## Working rules

- Rounds 1 to 3 are frozen: copy from `round3/`, never edit it (appending rows to
  `round3/DECISIONS.md` for the two PRs is the one exception, since they are round 3's).
- Measurement only between 22:00 and 08:00 host time; builds, tests, screens and gates never during a
  measurement. Use the lock.
- Never build into the shared cargo target dir; follow `round3/env.sh` and `msx_cargo`.
- Every number you report names the ledger record that holds it. A screen is never a result.
- Fresh subagents for each fix and for each review, with an explicit model.
- Commit and push machsmith `main` as you go; the repo is public, so never commit secrets or private
  data. Nothing reaches CQLite's GitHub except through the route in design section 7.
- When you finish a step, tell the owner in a few plain sentences what happened and what's next.
