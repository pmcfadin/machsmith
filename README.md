# machsmith

machsmith finds out whether a Rust project's code is as fast as it could be for its workload, and makes
it faster when it isn't. An AI coding agent writes the fixes; a measuring tool (the referee) decides,
against this machine's own measurement noise, whether a change really helped. The first project it works
on is [CQLite](https://github.com/pmcfadin/cqlite).

**Start with [docs/PROGRESS.md](docs/PROGRESS.md)**: where the project stands, the speed-ups it has
produced, what each round found, and what's next.

## So far

Three rounds of experiments, November to December 2026:

1. LLM-written assembly against the compiler: narrow wins that a Rust rewrite matched, on code that
   wasn't hot.
2. Source-level fixes for profiled hot spots: one of three paid off, and it was merged into CQLite.
3. Do the fixes generalise into rules a detector can find? No, but two more fixes paid off; both are
   open as CQLite PRs.

Round 4 turns the loop that worked (profile → agent fix → referee verdict) into a tool an agent runs on
request.

## Layout

- `docs/`: progress, designs (`specs/`), plans, results write-ups, rule catalogue
- `experiment/`: round 1 harness (assembly against the compiler)
- `round2/`, `round3/`: each round's tooling, measurement records (`results/ledger.jsonl`) and decision
  log (`DECISIONS.md`)
- `tools/`: profiling helpers
