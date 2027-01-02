# machsmith progress

A living summary. Each round's full write-up is the evidence; this page is the short version. Update the
status and the log whenever something lands. Last updated 2 January 2027.

## What machsmith is for

To find out whether the code in a Rust project is as fast as it could be for its workload, and to make
it faster when it isn't, with an AI coding agent doing the fixing and a measuring tool (the referee)
deciding whether a change really helped. The first project it works on is CQLite. Success is measured
in speed-ups merged into CQLite.

## Where we are

- **Speed-ups produced:** three, all merged into CQLite (table below).
- **Direction (decided 18 December, D3-47):** machsmith becomes a tool an agent runs on request:
  profile → fix → referee verdict. Rules become hints for the agent rather than a detector. A fast mode
  for daily use; the full research protocol only for results we'd publish.
- **Round 4 is designed** ([design](specs/2026-12-19-round-4-design.md),
  [agent prompt](prompts/2026-12-19-round-4-cqlite-speedup-loop.md)): a CQLite skill built on round 3's
  tooling, a fast instruction-count screen by day, confirmations queued overnight, PRs prepared to the
  point of merge.
- **Round 4 now starts with three cheap experiments** (owner, 19 December, D4-1;
  [round4/README.md](../round4/README.md)) before the skill and queue are built: an allocator
  counterfactual on `read` and the `ws0` end-to-end scan; sequential stopping and code-layout noise for
  the referee; an allocation-lifetime tracer, and the loop on a second Rust repo.
  - **Test 2A done:** replaying rounds 2 and 3 through an anytime-valid sequential stopping rule saves
    59% of sessions (565 → 231) and changes none of 37 verdicts
    ([write-up](../round4/results/test2a-sequential-stopping.md)).
  - **Test 3A done (part A):** an allocation tracer names the allocator wall's sites. A third of the
    `ws0` scan's allocations (18% of `read`'s) are throwaway lowercase copies of type strings made per
    value, a small internal fix; whether removing them saves time is tonight's Test 1 question
    ([write-up](../round4/results/test3a-heapscope.md)).
- **#4731 and #4732 merged (19 December).** First a break on CQLite `main` had to be fixed: a fuzz
  target that no longer compiled (#4724) failed every PR's smoke check. The owner approved the fix
  (#4733, merged). Each PR was then rebased, re-gated and re-reviewed before merging. Round 4's
  benchmark base matches the new `main` in the code under test.
- **Test 1 done: mimalloc clears the 5–15% bar on both workloads.** Ratios against glibc (null bands
  about ±0.01; lower is faster):

  | Workload | mimalloc | jemalloc | slab (upper bound) |
  |---|---|---|---|
  | `ws0` | 0.848 WON | 0.987 TIED | 0.832 WON |
  | `read` | 0.841 WON | 0.836 WON | 0.781 WON |

  mimalloc reaches nearly all of the `ws0` headroom and about three quarters of `read`'s. One `read` case,
  `clustering_point_bti`, is slower under mimalloc. Adopting it in CQLite is the owner's call (D4-12).
- **Test 2B done: code layout moves `decode` by under 1%.** Relinking the same code with shuffled sections
  (seeds 3 and 4 against seed 1) gives 1.002 and 1.004, both TIED inside a ±0.009 band. Seed 2 failed the
  noise gate three times and was dropped (D4-16). Layout noise is smaller than the 5% threshold by a wide margin.
- **Test 3B done: INCONCLUSIVE.** The Fixer's change to arrow-rs (32-bit dictionary keys) makes the
  target `struct_non_null/default` 0.943 (0.935 to 0.954), short of the 0.059 threshold. Cases the change
  never runs moved as much: boolean `ree` 5% slower, `bool_non_null` 11% faster. So the gain can't be told
  apart from code-layout effects, and the change is not going upstream (D4-15). Builds and tests ran on a
  freeside cluster (D4-10).

## Speed-ups

Ratios are new time / old time on CQLite's own benchmark (below 1 is faster), from each round's
confirmation run. Each is a result for that benchmark, not a claim about CQLite's overall read speed.

| change | benchmark | ratio | found in | upstream |
|---|---|---|---|---|
| Faster hash for the partition-index lookup map | `partition_lookup` | 0.4419 (R2-000031) | round 2 | [#4660](https://github.com/pmcfadin/cqlite/pull/4660), merged 30 November |
| Remember the parsed column type instead of re-parsing it for every value | `decode` (30 of 31 cases) | 0.6151 (R3-000033) | round 3 | [#4731](https://github.com/pmcfadin/cqlite/pull/4731), merged 19 December |
| Hold short partition keys inline in that lookup map | `partition_lookup` | 0.6606 (R3-000043) | round 3 | [#4732](https://github.com/pmcfadin/cqlite/pull/4732), merged 19 December |

## What each round asked and found

**Round 1 (12 November): can LLM-written assembly beat the compiler?** Only narrowly, and it didn't
matter. On the varint decoder, assembly beat the compiler's best build (ratio 0.867), but a Rust
rewrite got almost the same (0.890), and the compiler's own inlined version was faster than either. The
kernels tested were under 0.1% of CQLite's time. Lesson: the time goes to allocation, hashing and
repeated parsing, not to code the compiler handles badly.
[Write-up](results/2026-11-llm-asm-experiment.md).

**Round 2 (23 November): do source-level fixes for profiled hot spots pay off?** One of three did: the
hash-map change above. Avoiding a copy did nothing measurable; a type-name fix was inconclusive. One
prediction of five held. [Write-up](results/2026-11-round-2-cqlite-hotspots.md).

**Round 3 (5 December): do the rules carry over to other code, and can the gain be predicted?** No and
no. A detector for the rule that paid found no hot site in CQLite or in a second codebase (arrow-rs).
Neither prediction method held for either fix attempted. But both fixes won: the two round 3 rows in
the table above. [Write-up](results/2026-12-round-3-rules-that-generalise.md).

## What we've learned

- **The loop that works is profile → agent fix → referee.** All three wins came from looking at the top
  hot spot in a fresh profile, not from a rule catalogue or a detector.
- **The referee is the most valuable piece.** It rejected plausible fixes, confirmed the real ones, and
  none of its wins has failed CQLite's checks since.
- **Gain predictions aren't usable yet:** 1 of 9 held across rounds 2 and 3, and the misses went
  both ways.
- **The shared host's noise is the main cost.** Measurements only run in a 22:00 to 08:00 Pacific window, and
  whole nights were lost to noise checks. Round 4's fast mode screens on instruction counts, which barely
  change with host load, and keeps wall-clock confirmation for the final verdict. Instruction counts can
  miss fixes whose gain is in memory behaviour, so they screen but don't decide.
- **The easy CQLite hot spots are now taken.** What's left in the round 3 profile is harder: the
  allocator (about 31% of `read`, no single call site) and per-cell `Arc<str>` clones (about 11%, where
  the only fix that measured needs a public-API change).

## Log

| date | what happened | record |
|---|---|---|
| 12 Nov | Round 1 results | `docs/results/2026-11-llm-asm-experiment.md` |
| 23 Nov | Round 2 results | `docs/results/2026-11-round-2-cqlite-hotspots.md` |
| 30 Nov | Round 2's hash-map fix merged into CQLite as #4660 | D3-28 |
| 5 Dec | Round 3 results | `docs/results/2026-12-round-3-rules-that-generalise.md` |
| 18 Dec | Direction set for round 4; H6 (round 2's inconclusive type-name fix) dropped | D3-47 |
| 18 Dec | Round 3's two wins opened as CQLite PRs #4731 and #4732; full gate passed on both | D3-48 |
| 19 Dec | This progress page and a new README | `267fac1` |
| 19 Dec | Round 4 design approved and agent prompt written | `docs/specs/2026-12-19-round-4-design.md` |
| 19 Dec | Round 4 reordered: three experiments first (D4-1); Test 2A done, 59% of sessions saved, no verdict changed | `round4/results/test2a-sequential-stopping.md` |
| 19 Dec | Test 3A: heapscope traces `ws0` and `read`; per-value `to_lowercase()` is 32% of `ws0` allocations | `round4/results/test3a-heapscope.md` |
| 19 Dec | #4731 roborev PASS, `premerge-assert` OK, merge armed; CQLite `main`'s #4724 break being fixed (D4-2) | `round4/DECISIONS.md` |
| 19 Dec | #4733 (#4724 fix), #4731 and #4732 merged into CQLite; `main` at `4a77fee71` | D3-49 |
| 19 Dec | Test 1 rebuilt around a slab allocator (D4-7); Test 2B's four layout builds and night script ready | `round4/nights/` |
| 20 Dec | Test 1 `ws0`: mimalloc 0.848 WON, jemalloc 0.987 TIED, slab bound 0.832 WON; `read` rerunning | `round4/results/ledger.jsonl` L4-000001 to L4-000004 |
| 20 Dec | Builds move to freeside cluster `claude-r4-build`; Test 3B begins on arrow-rs | D4-10 |
| 20 Dec | Test 3B: Fixer's change (32-bit dictionary keys, about 5% on freeside) approved by the Reviewer; referee on 21 Dec | `r4/t3b-fix` `5804619d4` |
| 21 Dec | Night 2 lost (launcher died with the session); `read` proposals failed the morning noise gate; nights re-sequenced as systemd units | D4-11 |
| 22 Dec | Test 1 `read`: mimalloc 0.841, jemalloc 0.836, slab 0.781, all WON; Test 3B's arrow-rs builds failed (no toolchain on the unit's PATH) | L4-000009 to L4-000011, D4-12 |
| 23 Dec | Test 2B: layout seeds 3 and 4 TIED at 1.002 and 1.004; seed 2 failed the noise gate | L4-000012 to L4-000015 |
| 27 Dec | Night 4: Test 3B arrow-rs null and seed-2 retry both refused by the host-load rule; the refused sessions measured normally; retry tonight | L4-000016, L4-000017, D4-13 |
| 27 Dec | Owner raises the session load limit from 4.0 to 8.0 for the rest of round 4 | D4-14 |
| 28 Dec | Test 3B INCONCLUSIVE: target 0.943 but below T 0.059; untouched boolean and string cases moved ±5–11%, so the gain is not separable from codegen effects. Seed 2 failed a third time (another process compiling) | L4-000018 to L4-000020, D4-15 |
| 28 Dec | Seed 2 dropped by the owner; Test 2B closed on seeds 3 and 4; the three experiments are complete | D4-16 |
| 29 Dec | Owner starts the loop on the per-value `to_lowercase()` copies; Test 1's allocator numbers posted on CQLite #3997 | D4-17 |
| 29 Dec | Loop run 1: lowercase fix reviewed and approved; screen shows 10.6% fewer instructions on `ws0`; timed run started | D4-18 |
| 29 Dec | Quiet window corrected to 22:00 to 08:00 Pacific (it had been read as UTC); `ws0` load limit raised to 8.0 | D4-19, D4-21 |
| 29 Dec | Night 6: the lowercase fix is WON on the end-to-end `ws0` scan, 0.915; `partition_lookup` inconclusive with no regression; `read` and `decode` still to run | L4-000021 to L4-000025, D4-22 |
| 29 Dec | `read` null refused on host load just after 07:00 Pacific; night 8 set for 22:00 Pacific: planted-change check on `ws0`, `decode`, `read` null and `read` | L4-000026, D4-23 |
| 30 Dec | Night 8: the `ws0` planted-change check passes, so the lowercase fix's 0.915 stands; `decode` TIED, `read` INCONCLUSIVE at 0.947, no regressions | L4-000027 to L4-000031, D4-24 |
| 2 Jan | CQLite issue [#4795](https://github.com/pmcfadin/cqlite/issues/4795) opened for the lowercase fix; full gate started on current `main` | D4-24 |

## Where things are

| what | where |
|---|---|
| designs, plans, prompts | `docs/specs/`, `docs/plans/`, `docs/prompts/` |
| results write-ups | `docs/results/` |
| rule catalogue | `docs/rules/README.md` |
| round 1 harness | `experiment/` |
| round 2 and 3 tooling, records and decision logs | `round2/`, `round3/` (`results/ledger.jsonl`, `DECISIONS.md`) |
