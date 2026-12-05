# Round 3 fix attempts

| rule id | attempt | branch sha | binary sha256 | description |
|---|---|---|---|---|
| type-string-parse-per-decoded-value | 1 | 8687c54d7df3493956e0cb94529cc7968ecb544f | dc764b6273f60eb092908b01773e7daab14e06ff3f0b6d414b3f4f8542965030 | per-thread bounded memo (FxHashMap, exact type-string bytes -> Rc<ComparatorType>, Ok results only) in front of `ComparatorType::from_data_type` in `parse_value_with_schema_type`; built 2026-12-02, not screened, new tests not run |
| type-string-parse-per-decoded-value | 2 | 1d5bb6174f19dd22eab5d0815562a848744a8517 | a1ac572014d94aab2f51bf3ca5ae75ff22b619a306c757795429700ca5824c7c | attempt 1 with the memo's FxHashMap replaced by std HashMap (default keyed hasher; crate rule #1590 E8), plus two comment updates; built 2026-12-02, not screened, new tests not run |

## Screens (2026-12-03, in the window; null R3-000016, T 0.0549 on the 30 target cases)

| rule id | attempt | ledger id | target-set ratio (95% interval) | per-case point range (30 targets) | screen |
|---|---|---|---|---|---|
| type-string-parse-per-decoded-value | 1 | R3-000018 | 0.5276 (0.5147 to 0.5449) | 0.3604 to 0.7105 | below 1 − T |
| type-string-parse-per-decoded-value | 2 | R3-000019 | 0.6070 (0.6054 to 0.6087) | 0.3673 to 0.7405 | below 1 − T |

- Screens are 5 sessions each and are not verdicts for the rule; the confirmation decides.
- Choice by the rule fixed in D3-33 before either screen: attempt 2's screen is below 1 − T
  (0.9451), so **attempt 2 (`1d5bb6174f19`, std `HashMap`) is the branch that goes to the test gate
  and the confirmation.** Attempt 1 screened lower (0.5276 against 0.6070, R3-000018 against
  R3-000019); it is not taken because it uses the non-keyed map on string keys, which the crate's
  own rule forbids (review finding, D3-33).
- R3-000019 replaced 2 sessions on the noise gate; R3-000018 replaced none.
- The new tests in both attempts have still not been compiled or run.

## Slot 4 attempts

| rule id | attempt | branch sha | binary sha256 | description |
|---|---|---|---|---|
| out-of-line-bcmp-on-short-key-map-hit | 1 | 6cb668ba71c7c592510467673daaca5446d249e0 | 8539d4680f4a601f6614f3dba76f8c2ccf438be0f03830ae44b188d77c14f809 | private `fast_lookup` split in two (`index_reader/lazy.rs` only): keys of at most 16 bytes held by value in the table as `(len, first word, last word)` (lossless; derived equality, three integer compares in line), longer keys keep `FxHashMap<Arc<[u8]>, usize>` and slice equality; no `unsafe`, no new dependency; built 2026-12-03, not screened, new tests not run; `objdump`: no `bcmp` on the path for keys of at most 16 bytes in `lookup_partition`, and `lookup_throughput`'s closure now calls `lookup_partition` instead of holding an inlined copy |

## Slot 1 confirmation (appended 2026-12-04)

- R3-000033, `confirm`, 20 sessions, `01446a09faf1` against the base: targets WON 0.6151 (0.6043 to 0.6278); workload WON 0.6253 (0.6148 to 0.6379).
- R3-000034, `crosscheck` on `read`, 10 sessions: 0.9935 (0.9877 to 1.0001), no REGRESSION flag.

## Slot 4 runs (appended 2026-12-05)

- R3-000041, `probe`, 5 sessions: probe binary 5.51 times slower than the base; counters as predicted.
- R3-000042, `screen` of attempt 1, 5 sessions: 0.6583 (0.6506 to 0.6667). Only one attempt was made.
- R3-000043, `confirm`, 20 sessions: targets and workload WON 0.6606 (0.6533 to 0.6675).
- R3-000044, `crosscheck` on `read`, 10 sessions: 1.0012 (0.9932 to 1.0091), no REGRESSION flag.
- R3-000045, `crosscheck` of slot 4 on `decode`, 10 sessions: 0.9776 (0.9563 to 0.9957), no REGRESSION flag.
- R3-000040, `crosscheck` of slot 1 on `partition_lookup`: NOISE_GATE_FAILED (host load). R3-000046, second try, 10 sessions: 1.0027 (0.9657 to 1.0443), no REGRESSION flag.
