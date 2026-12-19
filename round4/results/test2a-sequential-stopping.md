# Test 2A: would sequential stopping have shortened rounds 2 and 3 without changing a verdict?

Date: 19 December 2026. Offline: no hardware, no new measurement. Script:
`round4/test2a_msprt_replay.py` (replay) and `--simulate` (false-call check). Raw outputs:
`test2a-replay.txt`, `test2a-simulation.txt`.

## Answer

Yes, by a lot, and no verdict changed.

- **37 referee records** from the frozen ledgers (`round2/results/ledger.jsonl`,
  `round3/results/ledger.jsonl`): every `OK` record with per-session data and a threshold T (nulls,
  screens, calibrations, confirmations, cross-checks, proposals).
- **565 sessions were run; the sequential rule would have stopped after 231 (59% saved).**
- **0 of 37 verdicts differ** from the fixed-N bootstrap verdict recomputed on the same sessions.
- The three confirmations behind the merged and open CQLite PRs stop at the 5-session burn-in:
  R2-000031 (0.4419, WON), R3-000033 (0.6151, WON), R3-000043 (0.6606, WON), against 20 sessions each.
- TIED records stop at a mean of 5.7 sessions (of 16.3); the two INCONCLUSIVE records (R2-000018, a
  null whose point is 0.9638, and R2-000042, 0.9110 with T = 0.0881) run to N and keep their verdict.
- R3-000045, the `decode` cross-check whose point 0.9776 drew attention as a possible phantom shift,
  runs to its 10 sessions and stays TIED: the rule does not cut short the case that most needed
  sessions.

| fixed-N verdict | records | mean stop | mean N |
|---|---|---|---|
| WON | 7 | 5.0 | 13.6 |
| LOST | 5 | 5.0 | 11.0 |
| TIED | 23 | 5.7 | 16.3 |
| INCONCLUSIVE | 2 | 20.0 | 20.0 |

## The rule

Per session, the statistic the referee already uses: the geometric mean of cand/base ratios over
the target cases (all cases when there are none), on the log scale. After each session from the
5th, a two-sided normal-mixture confidence sequence (Robbins; Howard et al., 2021), alpha 0.05,
mixture tuned to be tightest at 8 sessions, with a running plug-in standard deviation (floor 0.002).
Stop as soon as the sequence lies wholly inside one of the referee's own regions: below 1 − T (WON),
above 1 + T (LOST), or inside [1 − T, 1 + T] (TIED). Otherwise run to the record's own N and take the
fixed-N verdict. T is the record's own, so nulls and thresholds are unchanged.

## How safe is it

Exact anytime validity needs a known variance; the plug-in estimate from 5 sessions is the weak
point, so the rule was also run on synthetic runs resampled from the seven OK nulls' real sessions
(each centred on its own mean, then shifted to a known true ratio), 4000 runs per row, T = 0.05:

| true ratio | wrong calls | mean stop |
|---|---|---|
| 1.000 (a null) | 2 WON (0.05%) | 8.2 |
| 0.975 (inside TIED) | 4 WON (0.10%) | 9.4 |
| 1.025 (inside TIED) | 17 LOST (0.42%) | 10.4 |
| 0.900 (a real win) | 0 | 7.4 |
| 0.700 | 0 | 5.0 |

All well under the 5% the interval is built for.

## Limits

- Resampling treats sessions as independent. Real nights drift (host load, thermal state), and a
  drift that moves the first five sessions together is what would fool an early stop. The burn-in
  of 5 and the interleaving within a session are the guards; Test 2B (layout-randomized nulls)
  measures a different noise source.
- The bootstrap here is a Python port (same method, same seed constant, a different random
  generator from the referee's ChaCha20), so interval ends differ from the ledger's in the fourth
  decimal. No fixed-N verdict recomputed here disagrees with the recorded one.
- A stop at 5 sessions gives a wider interval than 20 sessions would. For a PR that is fine (the
  verdict is what gates it); a published effect size should still come from the full N.

## What it means for round 4

The overnight queue can stop each confirmation at its verdict instead of a fixed 20 or 40
sessions: on the round 2 and 3 records that is about 2.4 times as many confirmations per night,
with no verdict changed. Keep fixed N for results that will be published (full mode).
