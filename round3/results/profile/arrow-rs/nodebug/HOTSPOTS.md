# Hot spots of arrow-rs: group shares in profiles A, B, C

Written by `round3/hotspots.py`. Shares are percentages of the workload's samples. Confirmed: at least 3% in all three. Target cases: share at least 3% in all three. `-` is below the listing.

## arrow_reader (47 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `memcpy` | bucket | 15.11 | 15.00 | 14.68 | 14.68 | yes | 41 |
| `<alloc::vec::Vec<i32> as parquet::arrow::record_reader::buffer::ValuesBuffer>::pad_nulls` | function | 8.31 | 8.21 | 8.30 | 8.21 | yes | 7 |
| `<parquet::encodings::decoding::DeltaBitPackDecoder<parquet::data_type::Int32Type> as parquet::encodings::decoding::Decoder<parquet::data_type::Int32Type>>::get` | function | 8.03 | 8.37 | 8.11 | 8.03 | yes | 13 |
| `<parquet::util::bit_util::BitReader>::get_batch::<i32>` | function | 5.41 | 5.16 | 5.24 | 5.16 | yes | 17 |
| `<arrow_buffer::buffer::boolean::BooleanBuffer as core::convert::From<&[bool]>>::from` | function | 4.90 | 4.97 | 4.88 | 4.88 | yes | 3 |
| `<parquet::encodings::decoding::byte_stream_split_decoder::ByteStreamSplitDecoder<parquet::data_type::Int32Type> as parquet::encodings::decoding::Decoder<parquet::data_type::Int32Type>>::get` | function | 4.35 | 4.35 | 4.34 | 4.34 | yes | 3 |
| `<parquet::arrow::array_reader::fixed_len_byte_array::ValueDecoder as parquet::column::reader::decoder::ColumnValueDecoder>::read` | function | 4.22 | 4.18 | 4.15 | 4.15 | yes | 3 |
| `<parquet::arrow::array_reader::fixed_len_byte_array::FixedLenByteArrayBuffer as parquet::arrow::record_reader::buffer::ValuesBuffer>::pad_nulls` | function | 3.17 | 3.08 | 3.14 | 3.08 | yes | 2 |

## arrow_writer (29 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `<core::iter::adapters::map::Map<core::iter::adapters::map::Map<core::ops::range::Range<usize>, parquet::arrow::arrow_writer::levels::expand_typed_ree<arrow_array::types::Int32Type>::{closure#0}>, <arrow_array::array::primitive_array::PrimitiveArray<arrow_array::types::Int32Type> as core::iter::traits::collect::FromIterator<i32>>::from_iter<core::iter::adapters::map::Map<core::ops::range::Range<usize>, parquet::arrow::arrow_writer::levels::expand_typed_ree<arrow_array::types::Int32Type>::{closure#0}>>::{closure#0}> as core::iter::traits::iterator::Iterator>::fold::<(), core::iter::traits::iterator::Iterator::for_each::call<i32, <alloc::vec::Vec<i32>>::extend_trusted<core::iter::adapters::map::Map<core::iter::adapters::map::Map<core::ops::range::Range<usize>, parquet::arrow::arrow_writer::levels::expand_typed_ree<arrow_array::types::Int32Type>::{closure#0}>, <arrow_array::array::primitive_array::PrimitiveArray<arrow_array::types::Int32Type> as core::iter::traits::collect::FromIterator<i32>>::from_iter<core::iter::adapters::map::Map<core::ops::range::Range<usize>, parquet::arrow::arrow_writer::levels::expand_typed_ree<arrow_array::types::Int32Type>::{closure#0}>>::{closure#0}>>::{closure#0}>::{closure#0}>` | function | 10.40 | 10.50 | 10.03 | 10.03 | yes | 6 |
| `rand_chacha::guts::refill_wide::impl_avx2` | function | 8.99 | 9.08 | 9.07 | 8.99 | yes | 29 |
| `memcpy` | bucket | 8.20 | 7.91 | 8.10 | 7.91 | yes | 18 |
| `<alloc::vec::Vec<u8> as alloc::vec::spec_from_iter_nested::SpecFromIterNested<u8, core::iter::adapters::take::Take<rand::distr::distribution::Iter<&rand::distr::other::Alphanumeric, &mut rand::rngs::std::StdRng, u8>>>>::from_iter` | function | 7.76 | 7.88 | 7.88 | 7.76 | yes | 29 |
| `__bcmp_ifunc_target` | function | 6.23 | 6.42 | 6.38 | 6.23 | yes | 11 |
| `<parquet::column::writer::GenericColumnWriter<parquet::column::writer::encoder::ColumnValueEncoderImpl<parquet::data_type::Int32Type>>>::write_mini_batch` | function | 3.36 | 3.34 | 3.35 | 3.34 | yes | 8 |
| `<parquet::arrow::arrow_writer::byte_array::ByteArrayEncoder as parquet::column::writer::encoder::ColumnValueEncoder>::write_gather` | function | 3.11 | 3.00 | 3.12 | 3.00 | no | 7 |

## metadata (16 cases)

| group | kind | A | B | C | lowest | confirmed | target cases |
|---|---|---|---|---|---|---|---|
| `parquet::file::metadata::thrift::read_row_group` | function | 26.93 | 26.66 | 26.16 | 26.16 | yes | 15 |
| `memcpy` | bucket | 14.53 | 14.40 | 12.71 | 12.71 | yes | 16 |
| `allocator` | bucket | 8.21 | 8.45 | 8.34 | 8.21 | yes | 12 |
| `parquet::parquet_thrift::read_thrift_vec::<parquet::file::metadata::PageEncodingStats, parquet::parquet_thrift::ThriftSliceInputProtocol>` | function | 7.16 | 7.01 | 7.03 | 7.01 | yes | 8 |
| `core::ptr::drop_glue::<parquet::file::metadata::ColumnChunkMetaData>` | function | 5.79 | 5.77 | 7.34 | 5.77 | yes | 10 |
| `<parquet::parquet_thrift::ThriftSliceInputProtocol as parquet::parquet_thrift::ThriftCompactInputProtocol>::skip_till_depth` | function | 5.72 | 5.75 | 5.03 | 5.03 | yes | 7 |
| `parquet::file::page_index::index_reader::decode_offset_index` | function | 3.54 | 3.39 | 3.63 | 3.39 | yes | 1 |
