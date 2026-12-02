# Round 3 fix attempts

| rule id | attempt | branch sha | binary sha256 | description |
|---|---|---|---|---|
| type-string-parse-per-decoded-value | 1 | 8687c54d7df3493956e0cb94529cc7968ecb544f | dc764b6273f60eb092908b01773e7daab14e06ff3f0b6d414b3f4f8542965030 | per-thread bounded memo (FxHashMap, exact type-string bytes -> Rc<ComparatorType>, Ok results only) in front of `ComparatorType::from_data_type` in `parse_value_with_schema_type`; built 2026-12-02, not screened, new tests not run |
| type-string-parse-per-decoded-value | 2 | 1d5bb6174f19dd22eab5d0815562a848744a8517 | a1ac572014d94aab2f51bf3ca5ae75ff22b619a306c757795429700ca5824c7c | attempt 1 with the memo's FxHashMap replaced by std HashMap (default keyed hasher; crate rule #1590 E8), plus two comment updates; built 2026-12-02, not screened, new tests not run |
