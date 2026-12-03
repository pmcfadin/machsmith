# Hot spots of arrow-rs: group shares in profiles A, B, C

Written by `round3/hotspots.py`. Shares are percentages of the workload's samples. Confirmed: at least 3% in all three. Target cases: share at least 3% in all three. `-` is below the listing.

## arrow_reader (47 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `memcpy` | bucket | 14.17 | 14.12 | 14.47 | 14.12 | yes | 39 |
| `<parquet::encodings::decoding::DeltaBitPackDecoder<parquet::data_type::Int32Type> as parquet::encodings::decoding::Decoder<parquet::data_type::Int32Type>>::get` | function | 4.80 | 4.93 | 5.24 | 4.80 | yes | 12 |
| `<usize as core::cmp::PartialOrd>::lt` | function | 4.81 | 4.66 | 4.73 | 4.66 | yes | 11 |
| `parquet::encodings::decoding::byte_stream_split_decoder::join_streams_const::<4>` | function | 4.21 | 4.25 | 4.19 | 4.19 | yes | 3 |
| `<parquet::util::bit_util::BitReader>::get_batch::<i32>` | function | 4.04 | 3.97 | 3.67 | 3.67 | yes | 14 |
| `<usize>::unchecked_add` | function | 3.16 | 3.16 | 3.17 | 3.16 | yes | 3 |

## arrow_writer (29 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `memcpy` | bucket | 7.76 | 7.71 | 7.72 | 7.71 | yes | 17 |
| `core::hint::select_unpredictable::<usize>` | function | 6.09 | 5.98 | 6.01 | 5.98 | yes | 6 |
| `__bcmp_ifunc_target` | function | 5.78 | 5.72 | 5.77 | 5.72 | yes | 11 |
| `<parquet::encodings::rle::RleEncoder>::put` | function | 5.53 | 5.53 | 5.59 | 5.53 | yes | 13 |
| `<rand_core::block::BlockRng<rand_chacha::chacha::ChaCha12Core> as rand_core::RngCore>::next_u32` | function | 3.30 | 3.34 | 3.30 | 3.30 | yes | 27 |

## metadata (16 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `memcpy` | bucket | 14.09 | 14.34 | 14.02 | 14.02 | yes | 16 |
| `allocator` | bucket | 8.20 | 8.33 | 8.34 | 8.20 | yes | 12 |
| `<parquet::parquet_thrift::ThriftSliceInputProtocol as parquet::parquet_thrift::ThriftCompactInputProtocol>::read_byte` | function | 8.30 | 8.17 | 7.91 | 7.91 | yes | 15 |
| `<alloc::sync::Arc<parquet::schema::types::ColumnDescriptor> as core::ops::drop::Drop>::drop` | function | 6.76 | 6.58 | 6.58 | 6.58 | yes | 15 |
| `<core::result::Result<parquet::file::metadata::PageEncodingStats, parquet::errors::ParquetError> as core::ops::try_trait::Try>::branch` | function | 6.76 | 6.65 | 6.53 | 6.53 | yes | 8 |
| `parquet::file::metadata::thrift::read_column_metadata` | function | 6.33 | 6.47 | 6.25 | 6.25 | yes | 13 |
| `core::sync::atomic::atomic_add::<usize, usize>` | function | 4.02 | 4.05 | 4.43 | 4.02 | yes | 10 |
| `<parquet::parquet_thrift::ThriftSliceInputProtocol as parquet::parquet_thrift::ThriftCompactInputProtocol>::skip_till_depth` | function | 3.37 | 3.88 | 3.72 | 3.37 | yes | 6 |
| `<core::result::Result<parquet::file::page_index::offset_index::PageLocation, parquet::errors::ParquetError> as core::ops::try_trait::Try>::branch` | function | 3.48 | 3.38 | 3.22 | 3.22 | yes | 1 |
