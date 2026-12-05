# Ruler calibration (Task 14)

One codebase carries rules in round 3 (CQLite), so the calibration is on its busiest workload,
`decode`, against the null R3-000016 (T 0.0549). arrow-rs has no rule and gets no calibration (D3-37).

| planted change | branch | required | run | result |
|---|---|---|---|---|
| slowdown (a 76-iteration `black_box` spin in `parse_value_with_schema_type`, about 20% by hand) | `r3/cal-slow` `6b6780495ca6` | LOST | R3-000037, 20 sessions, 2 replaced on host load | **LOST**, workload ratio 1.1677 (1.1617 to 1.1727); per case 0.9996 to 1.3082. Passes. |
| no-op (rename `parse_list_value` to `decode_list_value`) | `r3/cal-noop` `9b3d6b01184f` | TIED | not yet run | - |

Verdicts on `decode` stay provisional until the no-op run has also passed.

Appended 2026-12-05:

| planted change | branch | required | run | result |
|---|---|---|---|---|
| no-op (rename `parse_list_value` to `decode_list_value`) | `r3/cal-noop` `9b3d6b01184f` | TIED | R3-000038, 20 sessions, 3 replaced on host load | **TIED**, workload ratio 0.9993 (0.9863 to 1.0108); per case 0.9785 to 1.0217. Passes. |

**The ruler passes on `decode`**: the planted slowdown is LOST (R3-000037) and the planted no-op is
TIED (R3-000038). Verdicts on `decode` against R3-000016 are no longer provisional.
