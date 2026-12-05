# Round 3 null runs

Every row is one `r3 run --kind null` attempt, in order. Bands are the referee's (`r3 nullband`).

| ledger id | codebase | workload | started (UTC) | status | valid / replaced sessions | b workload (40) | b workload (first 20) | note |
|---|---|---|---|---|---|---|---|---|
| R3-000015 | cqlite | decode | 2026-12-02 22:01 | refused | 0 / 0 | - | - | controller error: both arms given at one path; the referee refuses that. No session ran. Not a null try under R20 or R21. |
| R3-000016 | cqlite | decode | 2026-12-02 22:54 | OK | 40 / 2 | 0.0128 | 0.0275 | second arm is `decode.copy`, a byte-identical copy (same sha256), as round 2 did |
| R3-000020 | cqlite | read | 2026-12-03 04:37 | OK | 40 / 3 | 0.0069 | 0.0126 | second arm `read.copy` |
| R3-000021 | cqlite | partition_lookup | 2026-12-03 06:33 | NOISE_GATE_FAILED | 20 / 4 | - | - | first gate-failed null of this workload (cap 3, at least 2 h apart, R21); backs nothing |

Target-set bands from R3-000016:

| target set | cases | sessions a confirmation uses | b targets | T |
|---|---|---|---|---|
| `targets/type-string-parse-per-decoded-value.json` | 30 | 20 | 0.0273 | 0.0549 |

Appended 2026-12-04:

| id | codebase | workload | started (UTC) | status | valid / replaced | b | first-20 b | note |
|---|---|---|---|---|---|---|---|---|
| R3-000035 | cqlite | partition_lookup | 2026-12-04 00:52 | aborted (signal) | 0 / 0 | - | - | the controller's session ended and took the night script with it; no session completed. Not a noise-gate failure, so it does not count toward the cap of 3 (R21). Relaunched detached at 01:28. |
| R3-000036 | cqlite | partition_lookup | 2026-12-04 03:56 (launched 01:28; the quiet wait took 2 h 28 min) | NOISE_GATE_FAILED | 33 / 4 | - | - | second gate-failed null of this workload (cap 3, R21); backs nothing. One try is left. |

Why the two `partition_lookup` nulls failed (from the session records, no measurement read):
all 8 rejected attempts in R3-000021 and R3-000036 were rejected on host load (1-minute load 4.02
to 5.77 against the limit of 4), none on the benchmark's own spread. A `partition_lookup` session
lasts about one minute, so one load burst of a few minutes on the shared host rejects three or
four attempts in a row (attempts 20 to 23 in R3-000021; 16 to 18 in R3-000036) and uses up the 3
replacements. The `decode` and `read` nulls met the same bursts (2 and 3 rejections) but their
sessions are longer, so a burst cost them fewer attempts.
| R3-000039 | cqlite | partition_lookup | 2026-12-05 00:01 | OK | 40 / 0 | 0.0103 | 0.0192 | third try; second arm `partition_lookup.copy` |

| target set | cases | sessions a confirmation uses | b targets | T |
|---|---|---|---|---|
| `targets/out-of-line-bcmp-on-short-key-map-hit.json` (from R3-000039) | 6 | 20 | 0.0192 | 0.05 |
