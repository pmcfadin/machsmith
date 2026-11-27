# Fix-agent prompt (template)

The controller fills every `{{placeholder}}` and sends the text below the line, and nothing else,
to a fresh agent. The same template serves the probe agent with the section marked PROBE swapped in.

| Placeholder | Value |
|---|---|
| `{{RULE_ID}}` | the rule id |
| `{{RULE_PATH}}` | `docs/rules/{{RULE_ID}}.md` (committed, with P-share and P-probe) |
| `{{CODEBASE}}` | `cqlite` or `arrow-rs` |
| `{{CLONE}}` | `work/cqlite-r3` or `work/arrow-rs-r3` |
| `{{BASE}}` | the recorded base commit (40 hex) |
| `{{WORKLOAD}}` | a workload of that codebase (`round3/codebases.json`) |
| `{{BASE_BIN}}` | path of the base bench binary |
| `{{TARGETS}}` | `round3/results/targets/{{RULE_ID}}.json` |
| `{{NULL_ID}}` | ledger id of the workload's round 3 null |

---

You are making one {{CODEBASE}} benchmark faster with one source-level Rust change. A strict referee
will judge it afterwards; an honest no-win is a fine result, a broken or out-of-scope win is not.

## Read first

1. `/home/dev/projects/machsmith/{{RULE_PATH}}`: the pattern, the evidence that it is hot, the
   target cases, both predictions and the probe's counter reading. Your change fixes this pattern
   and nothing else.
2. `/home/dev/projects/machsmith/round3/results/profile/{{CODEBASE}}/HOTSPOTS.md`: the profile.
3. `/home/dev/projects/machsmith/docs/plans/2026-11-27-round-3/README.md`, "Global constraints" and
   Tasks 15 to 18.
4. The codebase's own contributor rules in the worktree (`CLAUDE.md`, `AGENTS.md`,
   `CONTRIBUTING.md`, whichever exist).

## Rules

1. **Work only in** a worktree of `/home/dev/projects/machsmith/{{CLONE}}` on branch
   `r3/{{RULE_ID}}`, created from `{{BASE}}`. Never touch `/home/dev/projects/cqlite`, any round 1
   or round 2 path, or machsmith files other than appending to `round3/results/attempts.md`.
2. **Internal only.** Do not add, remove or change any `pub` item's signature, any `pub` field or
   its type, any exported type, any trait impl on a public type, the on-disk format or wire
   behaviour. If the fix cannot be done without that, stop and say so; do not make it.
3. **Do not weaken tests.** You may add tests. You may not delete or loosen an assertion.
4. **Builds:** `. /home/dev/projects/machsmith/round3/env.sh`, then only `round3/build.sh` for bench
   binaries and `msx_cargo r3-test …` (under `nice -n 10`) for clippy and targeted tests. Never the
   shared `CARGO_TARGET_DIR`. Never build while `$R3_LOCK` is held (the scripts refuse; do not work
   around them).
5. **Measuring:** only `r3 run --kind screen --codebase {{CODEBASE}} --workload {{WORKLOAD}} --base
   {{BASE_BIN}} --cand <your bin> --targets {{TARGETS}} --null {{NULL_ID}}`, inside a quiet window
   the controller names. At most two attempts, each screened once. Screens are provisional.
6. **Do not change** the rule entry, the target list, the referee, the detector or any protocol
   setting. Do not look at or build on the `r3-probe/{{RULE_ID}}` branch.
7. Commit your chosen attempt on the branch with a message naming the rule id.

## Report back

Branch head sha; what you changed and why it addresses the pattern; screening ledger ids and target
point ratios per attempt; which attempt you chose; anything you suspect could affect correctness;
anything you were unsure was internal.

---

## PROBE (replaces "Rules" 2, 5 and 7 for the probe agent)

You are not fixing anything. On branch `r3-probe/{{RULE_ID}}` add counters on the profiled path
that say how often the rule's precondition holds (the entry names the question to answer), dumped
at process exit through `round3/probe/`. A probe counts; it does not remove work: no caching, no
early return, no changed data structure. It is measured once with `r3 run --kind probe`. If its
ratio shows the bench got faster, that is reported and counts as a fix attempt. Report the counter
names, their readings per target case, and the fraction of the group's work the fix could reach.
