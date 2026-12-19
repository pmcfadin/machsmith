# machsmith progress

A living summary. Each round's full write-up is the evidence; this page is the short version. Update the
status and the log whenever something lands. Last updated 19 December 2026.

## What machsmith is for

To find out whether the code in a Rust project is as fast as it could be for its workload, and to make
it faster when it isn't, with an AI coding agent doing the fixing and a measuring tool (the referee)
deciding whether a change really helped. The first project it works on is CQLite. Success is measured
in speed-ups merged into CQLite.

## Where we are

- **Speed-ups produced:** three, all in CQLite. One merged, two awaiting review (table below).
- **Direction (decided 18 December, D3-47):** machsmith becomes a tool an agent runs on request:
  profile → fix → referee verdict. Rules become hints for the agent rather than a detector. A fast mode
  for daily use; the full research protocol only for results we'd publish.
- **Round 4 is designed** ([design](specs/2026-12-19-round-4-design.md),
  [agent prompt](prompts/2026-12-19-round-4-cqlite-speedup-loop.md)): a CQLite skill built on round 3's
  tooling, a fast instruction-count screen by day, confirmations queued overnight, PRs prepared to the
  point of merge. A fresh agent starts it by landing #4731 and #4732.

## Speed-ups

Ratios are new time / old time on CQLite's own benchmark (below 1 is faster), from each round's
confirmation run. Each is a result for that benchmark, not a claim about CQLite's overall read speed.

| change | benchmark | ratio | found in | upstream |
|---|---|---|---|---|
| Faster hash for the partition-index lookup map | `partition_lookup` | 0.4419 (R2-000031) | round 2 | [#4660](https://github.com/pmcfadin/cqlite/pull/4660), merged 30 November |
| Remember the parsed column type instead of re-parsing it for every value | `decode` (30 of 31 cases) | 0.6151 (R3-000033) | round 3 | [#4731](https://github.com/pmcfadin/cqlite/pull/4731), open |
| Hold short partition keys inline in that lookup map | `partition_lookup` | 0.6606 (R3-000043) | round 3 | [#4732](https://github.com/pmcfadin/cqlite/pull/4732), open |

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
- **The shared host's noise is the main cost.** Measurements only run in a 22:00 to 08:00 window, and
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

## Where things are

| what | where |
|---|---|
| designs, plans, prompts | `docs/specs/`, `docs/plans/`, `docs/prompts/` |
| results write-ups | `docs/results/` |
| rule catalogue | `docs/rules/README.md` |
| round 1 harness | `experiment/` |
| round 2 and 3 tooling, records and decision logs | `round2/`, `round3/` (`results/ledger.jsonl`, `DECISIONS.md`) |
