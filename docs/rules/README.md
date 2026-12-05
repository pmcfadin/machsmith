# Rule catalogue (round 2)

One row per rule and per proposal. A rule entry is written and committed before any code: pattern,
detection, evidence, target cases, predicted ratio range. The outcome is appended after the
confirmation run. Ratios are candidate / base on the rule's target cases (below 1 is faster);
ledger ids refer to `round2/results/ledger.jsonl`. Write-up:
`docs/results/2026-11-round-2-cqlite-hotspots.md`.

- **Prediction held:** the confirmed point ratio is inside the predicted range.
- **Paid off:** the verdict is WON and no cross-check flagged a REGRESSION.

## Rules

| id | hot spot | workload | predicted ratio | outcome | prediction held | paid off | entry |
|---|---|---|---|---|---|---|---|
| `default-siphash-on-hot-map` | H1 | partition_lookup | 0.46 to 0.72 | WON, 0.4419 (0.4371 to 0.4458), T 0.0832 (R2-000031) | no (better than predicted) | yes | [entry](default-siphash-on-hot-map.md) |
| `per-cell-arc-str-clone` | H4 | read | 0.971 to 0.985 (internal route) | not attempted: predicted range above 1 − T (0.95) | — | — | [entry](per-cell-arc-str-clone.md) |
| `copy-cached-chunk-into-window` | H5 | read | 0.893 to 0.934 | TIED, 1.0132 (0.9922 to 1.0364), T 0.0881 (R2-000041) | no | no | [entry](copy-cached-chunk-into-window.md) |
| `type-name-match-per-clustering-value` | H6 | read | 0.891 to 0.937 | INCONCLUSIVE, 0.9110 (0.8909 to 0.9313), T 0.0881 (R2-000042) | yes | no | [entry](type-name-match-per-clustering-value.md) |

## Proposals (public-API changes; not made in round 2)

A proposal's measurement is a sizing run on an `r2-proposal/<rule-id>` branch, labelled "proposal,
not a fix". It is never a round 2 win, and making the change needs the owner's approval.

| id | hot spot | workload | predicted ratio | sizing result (proposal, not a fix) | prediction held | entry |
|---|---|---|---|---|---|---|
| `default-siphash-on-hot-map` | H1 | partition_lookup | 0.46 to 0.72 | 0.4459 (0.4428 to 0.4493), T 0.0832 (R2-000049); within T of the internal route (R2-000031) | no (better than predicted) | [proposal](proposals/default-siphash-on-hot-map.md) |
| `per-cell-arc-str-clone` | H4 | read | 0.87 to 0.90 | TIED, 0.9826 (0.9750 to 0.9907), T 0.05 (R2-000052) | no | [proposal](proposals/per-cell-arc-str-clone.md) |

"Paid off" does not apply to a proposal. Sizing runs that failed the noise gate: R2-000048,
R2-000050, R2-000051.

# Rule catalogue (round 3)

Appended 5 December 2026; nothing above this heading was changed. One row per rule attempted in
round 3 and one per slot or item that produced no rule. Ledger ids in this section refer to
`round3/results/ledger.jsonl`, rulings `D3-n` to `round3/DECISIONS.md`. Round 3 used another CQLite
base (`d2ae6d8d`) and its own nulls, so its ratios are never compared with the round 2 rows above.
Write-up: `docs/results/2026-12-round-3-rules-that-generalise.md`.

Each round 3 rule carries two predictions, both registered before any fix code:

- **P-share:** the range predicted from the hot spot's lowest profile share and the fraction of it
  the fix was expected to remove (round 2's method).
- **P-probe:** the same range with that fraction scaled by `h`, the share of calls on which the
  rule's precondition held, counted by a probe branch that removes no work.
- **Held** is judged for each predictor separately, by the definition above; **paid off** is as
  defined above.

## Rules attempted in round 3

| id | slot, hot spot | workload | target cases | P-share: range, held | P-probe: range, held | outcome | paid off | entry |
|---|---|---|---|---|---|---|---|---|
| `type-string-parse-per-decoded-value` | slot 1, H2 | decode | 30 of 31 | 0.35 to 0.59; **not held** (gain smaller than predicted) | 0.35 to 0.59 (`h` = 1.0); **not held** (same range, same miss) | WON, 0.6151 (0.6043 to 0.6278), T 0.0549 (R3-000033) | yes | [entry](type-string-parse-per-decoded-value.md) |
| `out-of-line-bcmp-on-short-key-map-hit` | slot 4, next-ranked hot spot | partition_lookup | 6 of 6 | 0.73 to 0.93; **not held** (gain larger than predicted) | 0.73 to 0.93 (`h` = 1.0); **not held** (same range, same miss) | WON, 0.6606 (0.6533 to 0.6675), T 0.05 (R3-000043) | yes | [entry](out-of-line-bcmp-on-short-key-map-hit.md) |

Notes on these two rows:

- In both rules the probe read `h` = 1.0, so P-probe equals P-share and the round has no case in
  which the two predictors disagree. Neither held for either rule.
- `type-string-parse-per-decoded-value`: nulls R3-000016 (decode), R3-000020 (read), R3-000039
  (partition_lookup); cross-checks R3-000034 (read) and R3-000046 (partition_lookup), no REGRESSION
  flag; the first partition_lookup cross-check failed the noise gate (R3-000040). The screened
  commit `1d5bb6174f19` (R3-000019) failed the gate on formatting only (R3-000030); the confirmed
  commit `01446a09faf1` adds one formatting-only commit the owner allowed after that failure
  (D3-39; gate PASS R3-000032) and was not screened again. Ruler check on decode: R3-000037 (LOST),
  R3-000038 (TIED).
- `out-of-line-bcmp-on-short-key-map-hit`: null R3-000039, the third gate-counted try after
  R3-000021 and R3-000036 failed the noise gate (R3-000035 was aborted); gate PASS R3-000031;
  cross-checks R3-000044 (read) and R3-000045 (decode), no REGRESSION flag. The fix also changed
  how short keys are hashed, recorded before any measurement (D3-37), so the gain is not put down
  to the compare alone; the entry's outcome pays the rule as "hold short keys inline in the table".
  No planted-change run was made on partition_lookup.

## Slots and items with no rule in round 3

| item | codebase | result | where |
|---|---|---|---|
| slot 2: best finding of the `default-siphash-on-hot-map` detector | arrow-rs `parquet` `f90e0613` (untuned) | empty: 48 access sites, none shown hot; not refilled | D3-35; `round3/results/detector/arrow-rs-f90e0613/SUMMARY.md` |
| slot 3: best new finding of the same detector | CQLite `d2ae6d8d` (the detector is tuned on CQLite) | empty: 1241 access sites, none shown hot; not refilled | D3-32; `round3/results/detector/cqlite-d2ae6d8d/SUMMARY.md` |
| H3, allocator in read, regrouped by type built | CQLite | closed, no rule: no group reaches 25% of the bucket (R3-000012, R3-000013, R3-000014) | `round3/results/profile/cqlite/H3-regroup.md` |
| H6, `type-name-match-per-clustering-value`, re-measurement | CQLite | **open, not re-measured**: the round 2 fix does not apply to the round 3 base, and the owner has not ruled on dropping the re-measurement. Its round 2 row above is unchanged | D3-28, D3-45 |

`default-siphash-on-hot-map` itself was not re-measured in round 3. Its detector passed the recall
check on round 2's base (`round3/results/detector/recall-check.md`) and showed no second hot site
in either codebase, so the rule has no round 3 outcome and no predictor record. No proposal was
made or sized in round 3.
