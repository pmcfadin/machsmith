# H3 regroup: method, fixed before any group share is computed

Round 3 task 12. Spec: `docs/specs/2026-11-26-round-3-design.md` section 7, "H3 (allocator in read),
one grouping attempt". Written 2026-12-02, before step 2 (mapping) and step 3 (shares). After this
point the file is only appended to.

## What had been seen when this was written

- The docstring of `round3/callers.py` and the key structure of `A-br/read.json`.
- The 25 allocator site names of profile A (names and locations).
- Unavoidably, while printing the structure of A: the scalar fields of A (`samples` 182740,
  allocator `bucket_samples` 55588, `no_caller_pct` 4.52, `inconsistent_pct` 33.29, `other_sites_pct`
  13.61) and the share of the first listed site (7.43% of the bucket).
- Not seen: any other site share in A, anything in B-br or C-br, any per-case data, any CQLite source
  line. No group share had been computed.

## Inputs

`round3/results/profile/cqlite/{A-br,B-br,C-br}/read.json` (ledger R3-000012, R3-000013, R3-000014),
bucket `allocator`. Source: `work/cqlite-r3-wt/d2ae6d8d8f6d/` (commit d2ae6d8d8f6d), read-only. Rust
standard library lines are read from the installed toolchain source if present; if not, the symbol
name alone is used and the mapping entry says so.

What the JSON gives, and what follows from it:

- Only the top 25 sites per profile are listed, and the top 10 per case. Credited samples outside the
  top 25 are a single number (`other_sites_pct`) with no site names. They cannot be mapped.
- `share_of_bucket` is over the bucket's samples that carry branch records. Site sample counts are
  recovered as `round(share_of_workload * samples / 100)`.

## Denominator

For the workload table: **all allocator-bucket samples of the profile** (`bucket_samples.allocator`),
including samples with no caller, inconsistent stacks, and no branch records. Every row of the table
is a share of this number, and the rows sum to 100.

For the per-case tables the case's total allocator sample count is not in the JSON, so the denominator
is the case's allocator samples that carry branch records (the `share_of_bucket` the JSON already
gives). The per-case tables are context only; the criterion is not applied to them.

## Which sites are mapped

A site is mapped individually if it is listed in the top 25 of at least one of the three profiles and
holds at least 0.5% of the allocator bucket (denominator above) in at least one of them. Listed sites
below 0.5% in every profile go to the row **small sites** (total reported, not mapped).

A site listed in one profile and missing from another profile's top 25 counts as 0 in the profile
where it is missing (its samples there are inside that profile's "outside top 25" row). Each such
case is flagged in the table notes. This makes group shares lower bounds in that profile.

For the per-case tables, every site in a case's top 10 is mapped with the same rule (sites not mapped
at workload level are mapped then, same rule, recorded in the JSON).

## The rule: site -> the type being built

One group per site. Frees count with allocations: a site that drops or shrinks a value belongs to the
group of that value's type (the allocator bucket is malloc + free + realloc, and a value built per row
is also freed per row).

1. **Sites in CQLite source (`cqlite-core/...:line`).** Read the source line at the site (and the
   enclosing statement if it spans lines). Identify the value whose heap buffer that line allocates,
   grows, clones or drops.
   - 1a. If that value is, or is a field/element being filled inside, a value of a **type defined in
     CQLite** (struct or enum: e.g. a struct literal, a `#[derive(Clone)]` field clone, the body of
     `T::new`, an enum variant constructor such as `Value::Text(..)`) the group is that CQLite type,
     the innermost one that encloses the allocation at that line. Generic parameters are dropped.
   - 1b. Otherwise the group is the standard-library type that owns the buffer, written with its
     element type: `String`, `Vec<u8>`, `Vec<T>`, `HashMap<K, V>`, `Box<T>`, `Arc<T>`, ...
     A `Vec<T>`, `Box<T>`, `Arc<T>`, `Option<T>` or `[T]` whose `T` is a CQLite type groups with `T`
     (the container exists to hold that type).
   - The function name in the site string is not used to choose the group when the function is a
     process (a parser, an executor, a closure); the line is. For a derived or hand-written
     `Clone`/`new`/`Drop` of a CQLite data type the function name and the line agree by construction.
2. **Sites in library code (no CQLite frame: `library/...`, `/rust/deps/...`).** Use the monomorphised
   type in the symbol:
   - `drop_glue::<T>` / `drop_in_place::<T>`: group of `T` by rule 1a/1b.
   - `<T as ConvertVec>::to_vec`: a `Vec<T>` clone, so group of `T` if `T` is a CQLite type.
   - A function whose return type is fixed by the standard library (`convert_while_ascii` is the body
     of `str::to_ascii_lowercase`/`to_ascii_uppercase`/`to_lowercase`/`to_uppercase`, which return
     `String`): that type.
   - `Vec<u8>` methods: `Vec<u8>`.
   - A symbol that only says "bytes" (`<u8 as ConvertVec>::to_vec`, `copy_nonoverlapping::<u8>`), where
     the owner may be a `String`, `Vec<u8>`, `Box<[u8]>` or a field of a larger value: group
     **bytes, owner unknown**. It is kept apart from `String` and from `Vec<u8>`.
   - hashbrown table allocation/free with no key/value type in the symbol: group **hash table, types
     unknown**.
   - Tuples and other unnamed std compositions keep their literal name, e.g. `(String, String)`.
3. **Unmapped.** A site whose line cannot be read, whose line performs no visible allocation, drop or
   growth, or whose line builds values of two different groups with no enclosing CQLite type, goes to
   the group **unmapped**. Unmapped sites are counted, never dropped.

The two "unknown" groups (bytes, hash table) and **unmapped** are not types. They cannot be the
candidate.

## Rows of the table

Type groups (rule 1 and 2), then:

- bytes, owner unknown
- hash table, types unknown
- unmapped
- small sites (listed, below 0.5% everywhere)
- outside top 25 (`other_sites_pct`, no site names available)
- inconsistent stacks (`inconsistent_pct`)
- no caller (`no_caller_pct`)
- no branch records (bucket samples minus samples with records)

Columns: A, B, C, lowest (minimum of the three).

## Criterion

A type group is a **candidate for slot 4** if its share of the allocator bucket is at least 25.00% in
each of A-br, B-br and C-br (so its "lowest" is at least 25.00). If several qualify, all are named and
the one with the highest lowest share is listed first. If none qualifies: **H3 closed: no rule**.

The verdict uses the measured shares as defined above and nothing else. No regrouping, merging of
groups, change of threshold, change of denominator or change of the site cut-off after the shares are
seen.

## Reported next to the verdict, not part of it

Fixed now so they are not chosen after the fact:

- Bound 1: the largest type group's lowest share plus, per profile, everything listed or credited that
  was not given a type (bytes unknown + hash table unknown + unmapped + small sites + outside top 25).
  This is the most the group could hold if every credited-but-untyped sample belonged to it.
- Bound 2: bound 1 plus inconsistent, no caller and no branch records. The absolute ceiling.
- The same table with the denominator restricted to samples that were given a type group, as a
  description of the typed part only.
- A second view by the **standard-library type that directly owns the buffer** (rule 1b applied without
  the lift to a CQLite type in 1a; e.g. the `String` inside a cloned `Column` counts as `String`).
  This view is descriptive. The criterion is not applied to it and it cannot produce a candidate. If
  its largest group would have reached 25% in all three, that is stated as a fact about the view.
- Per-case tables (top 10 sites per case).
