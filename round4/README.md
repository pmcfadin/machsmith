# Round 4: three experiments before more tooling

The round 4 design (`docs/specs/2026-12-19-round-4-design.md`) is on hold behind three experiments
the owner asked for first (D4-1). Each answers a make-or-break question cheaply:

| test | question | status |
|---|---|---|
| 1 | Does an allocator swap (mimalloc, jemalloc) or a bump-allocator counterfactual move `read` and the `ws0` end-to-end scan under CQLite's shipped profile (fat LTO, codegen-units 1)? | **done**: mimalloc WON on both (`ws0` 0.848, `read` 0.841); jemalloc WON on `read` only (D4-12) |
| 2A | Would an anytime-valid sequential stopping rule have shortened rounds 2 and 3 without changing a verdict? | **done**: 59% of sessions saved, 0 of 37 verdicts changed ([write-up](results/test2a-sequential-stopping.md)) |
| 2B | How large is code-layout noise (`-Wl,--shuffle-sections=<seed>`) next to the byte-identical null band? | **done**: under 1% on `decode`, TIED for seeds 3 and 4; seed 2 not measured (D4-12, D4-16) |
| 3A | Does an allocation-lifetime tracer (heapscope) turn the untyped allocator share into one scoped refactor? | **part A done**: per-value `to_lowercase()` temporaries are 32% of `ws0` allocations, 18% of `read` ([write-up](results/test3a-heapscope.md)) |
| 3B | Does the profile → fix → review → referee loop win on a second Rust repo (arrow-rs) with little configuration? | **done**: the loop ran end to end, verdict INCONCLUSIVE (D4-15) |

Decisions: `DECISIONS.md` (D4-n). Ledger: `results/ledger.jsonl` (L4- ids).

## Files

- `env.sh`: round 3's environment plus round 4's referee, ledger and codebases file.
- `referee/`: a copy of round 3's referee as `r4` (its own ledger; round 3's lock).
- `build.sh`: round 3's build script, writing to `work/r4-bins`; also builds `ws0-scan-bench`.
- `make-variants.sh`: the allocator experiment branches on `r4/base` in the CQLite clone.
- `alloc/r4_bump.rs`, `alloc/r4_heapscope.rs`: the bump counterfactual and the tracer, with a
  self-test crate in `alloc/selftest` (both must give the system allocator's checksum).
- `heapscope.py`: symbolizes a heapscope dump and reports sites, bytes and lifetime LCA frames.
- `ws0ab.py`: interleaved `ws0` sessions with the referee's noise gate, nulls and verdicts.
- `contained.sh`: the memory cap for `ws0` runs (D4-3).
- `test2a_msprt_replay.py`: Test 2A.
