# Hot spots of cqlite: group shares in profiles A, B, C

Written by `round3/hotspots.py`. Shares are percentages of the workload's samples. Confirmed: at least 3% in all three. Target cases: share at least 3% in all three. `-` is below the listing.

## decode (31 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `H2` | physical-functions | 66.99 | 66.28 | 69.15 | 66.28 | yes | 30 |
| `<u8 as core::slice::cmp::SlicePartialEq<u8>>::equal_same_length` | function | 20.06 | 21.08 | 23.37 | 20.06 | yes | 27 |
| `<core::result::Result<cqlite_core::types::comparator::ComparatorType, cqlite_core::error::Error> as core::ops::try_trait::Try>::branch` | function | 18.59 | 18.42 | 19.26 | 18.42 | yes | 30 |
| `<cqlite_core::schema::CqlType>::parse_with_depth` | function | 11.28 | 9.35 | 12.64 | 9.35 | yes | 15 |
| `core::ptr::read_volatile::<cqlite_core::types::Value>` | function | 7.62 | 7.31 | 7.00 | 7.00 | yes | 23 |
| `cqlite_core::storage::sstable::reader::parsing::comparator_value_parsing::parse_value_with_comparator_at_depth` | function | 4.69 | 4.89 | 4.88 | 4.69 | yes | 9 |
| `allocator` | bucket | 5.40 | 6.14 | 4.07 | 4.07 | yes | 22 |
| `<core::result::Result<cqlite_core::schema::CqlType, cqlite_core::error::Error> as core::ops::try_trait::Try>::branch` | function | 4.18 | 3.61 | 4.12 | 3.61 | yes | 13 |
| `<core::result::Result<cqlite_core::types::Value, cqlite_core::error::Error>>::expect` | function | 3.02 | 3.58 | 3.58 | 3.02 | yes | 13 |
| `<core::result::Result<cqlite_core::types::Value, cqlite_core::error::Error> as core::ops::try_trait::Try>::branch` | function | 3.03 | 2.69 | 2.79 | 2.69 | no | 5 |

## partition_lookup (6 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `__bcmp_ifunc_target` | function | 36.38 | 35.67 | 37.91 | 35.67 | yes | 6 |
| `<rustc_hash::FxHasher as core::hash::Hasher>::write` | function | 7.61 | 7.68 | 7.55 | 7.55 | yes | 4 |
| `<[u8] as core::cmp::PartialEq>::eq` | function | 6.15 | 6.24 | 5.64 | 5.64 | yes | 4 |
| `<hashbrown::raw::RawTableInner>::probe_seq` | function | 5.22 | 5.44 | 4.97 | 4.97 | yes | 4 |
| `<hashbrown::raw::RawTableInner>::find_inner` | function | 4.58 | 4.89 | 5.33 | 4.58 | yes | 4 |
| `<cqlite_core::storage::sstable::index_reader::IndexReader>::lookup_partition` | function | 3.53 | 3.48 | 3.58 | 3.48 | yes | 4 |
| `<hashbrown::control::bitmask::BitMask>::lowest_set_bit` | function | 3.30 | 3.64 | 3.29 | 3.29 | yes | 3 |
| `<usize as core::slice::index::SliceIndex<[cqlite_core::storage::sstable::index_reader::PartitionIndexEntry]>>::get` | function | 3.12 | 2.95 | 3.28 | 2.95 | no | 4 |

## read (9 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `allocator` | bucket | 29.95 | 31.42 | 30.27 | 29.95 | yes | 9 |
| `<alloc::sync::Arc<str> as core::clone::Clone>::clone` | function | 6.23 | 5.29 | 6.36 | 5.29 | yes | 4 |
| `memcpy` | bucket | 4.64 | 5.26 | 4.65 | 4.64 | yes | 5 |
| `<alloc::sync::Arc<str> as core::ops::drop::Drop>::drop` | function | 3.25 | 3.03 | 3.28 | 3.03 | yes | 3 |
| `<core::result::Result<cqlite_core::types::Value, cqlite_core::error::Error> as core::ops::try_trait::Try>::branch` | function | 3.46 | 2.75 | 3.51 | 2.75 | no | 4 |
| `<u8 as core::slice::cmp::SlicePartialEq<u8>>::equal_same_length` | function | 3.59 | 2.08 | 3.59 | 2.08 | no | 2 |
