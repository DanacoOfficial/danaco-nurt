// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syslog/src/journald/object_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (object_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use std::io::Write;

const TEXT: &[u8] = b"MESSAGE=the quick brown fox jumps over the lazy dog, again and again";

#[test]
fn plain_payload_is_cut_at_limit() {
    let payload = decompress(0, TEXT.to_vec(), 7).unwrap();
    assert_eq!(payload.bytes, b"MESSAGE");
    assert!(payload.truncated);
    assert!(!decompress(0, TEXT.to_vec(), 1000).unwrap().truncated);
}

#[test]
fn decompresses_zstd_frame() {
    let stored = zstd::encode_all(TEXT, 3).unwrap();
    assert_eq!(
        decompress(FLAG_COMPRESSED_ZSTD, stored.clone(), 1000)
            .unwrap()
            .bytes,
        TEXT
    );
    let cut = decompress(FLAG_COMPRESSED_ZSTD, stored, 10).unwrap();
    assert_eq!(cut.bytes.len(), 10);
    assert!(cut.truncated);
}

#[test]
fn decompresses_xz_stream() {
    let options = lzma_rust2::XzOptions::with_preset(6);
    let mut encoder = lzma_rust2::XzWriter::new(Vec::new(), options).unwrap();
    encoder.write_all(TEXT).unwrap();
    let stored = encoder.finish().unwrap();
    assert_eq!(
        decompress(FLAG_COMPRESSED_XZ, stored, 1000).unwrap().bytes,
        TEXT
    );
}

#[test]
fn decompresses_lz4_block_with_size_prefix() {
    let mut stored = (TEXT.len() as u64).to_le_bytes().to_vec();
    stored.extend(lz4_flex::block::compress(TEXT));
    assert_eq!(
        decompress(FLAG_COMPRESSED_LZ4, stored.clone(), 1000)
            .unwrap()
            .bytes,
        TEXT
    );
    let over = decompress(FLAG_COMPRESSED_LZ4, stored.clone(), 5).unwrap();
    assert!(over.truncated && over.bytes.is_empty());
    let mut wrong = stored;
    wrong[0] = wrong[0].wrapping_add(1);
    assert!(matches!(
        decompress(FLAG_COMPRESSED_LZ4, wrong, 1000),
        Err(Fault::Corrupt)
    ));
}

#[test]
fn rejects_damaged_or_ambiguous_payloads() {
    assert!(decompress(FLAG_COMPRESSED_ZSTD, b"not zstd".to_vec(), 100).is_err());
    assert!(decompress(FLAG_COMPRESSED_XZ, b"not xz".to_vec(), 100).is_err());
    assert!(decompress(FLAG_COMPRESSED_LZ4, b"short".to_vec(), 100).is_err());
    assert!(decompress(FLAG_COMPRESSED_XZ | FLAG_COMPRESSED_LZ4, TEXT.to_vec(), 100).is_err());
}

#[test]
fn parses_entry_items_in_both_modes() {
    let mut regular = vec![0_u8; 64 + 32];
    regular[0] = KIND_ENTRY;
    regular[8..16].copy_from_slice(&96_u64.to_le_bytes());
    regular[16..24].copy_from_slice(&5_u64.to_le_bytes());
    regular[64..72].copy_from_slice(&800_u64.to_le_bytes());
    regular[80..88].copy_from_slice(&808_u64.to_le_bytes());
    let entry = EntryObject::parse(400, &regular, false).unwrap();
    assert_eq!(entry.items, [800, 808]);
    assert_eq!(entry.seqnum, 5);

    let mut compact = vec![0_u8; 64 + 8];
    compact[0] = KIND_ENTRY;
    compact[8..16].copy_from_slice(&72_u64.to_le_bytes());
    compact[64..68].copy_from_slice(&800_u32.to_le_bytes());
    compact[68..72].copy_from_slice(&808_u32.to_le_bytes());
    assert_eq!(
        EntryObject::parse(400, &compact, true).unwrap().items,
        [800, 808]
    );
    assert_eq!(EntryObject::max_size(true), 64 + 4 * 65_536);
}

#[test]
fn rejects_objects_of_wrong_type_or_size() {
    let mut bytes = vec![0_u8; 72];
    bytes[0] = KIND_FIELD;
    bytes[8..16].copy_from_slice(&72_u64.to_le_bytes());
    let header = ObjectHeader::parse(&bytes).unwrap();
    assert!(DataObject::parse(0, header, &bytes, false).is_err());
    assert!(EntryObject::parse(0, &bytes, false).is_err());
    bytes[8..16].copy_from_slice(&8_u64.to_le_bytes());
    assert!(FieldObject::parse(&bytes).is_err());
    assert!(ObjectHeader::parse(&bytes[..4]).is_err());
}

#[test]
fn parses_field_name() {
    let mut bytes = vec![0_u8; 47];
    bytes[0] = KIND_FIELD;
    bytes[8..16].copy_from_slice(&47_u64.to_le_bytes());
    bytes[32..40].copy_from_slice(&1000_u64.to_le_bytes());
    bytes[40..].copy_from_slice(b"MESSAGE");
    let field = FieldObject::parse(&bytes).unwrap();
    assert_eq!(field.name, b"MESSAGE");
    assert_eq!(field.head_data, 1000);
}

#[test]
fn data_object_reports_compression() {
    let mut bytes = vec![0_u8; 72];
    bytes[0] = KIND_DATA;
    bytes[1] = FLAG_COMPRESSED_ZSTD;
    bytes[8..16].copy_from_slice(&80_u64.to_le_bytes());
    let header = ObjectHeader::parse(&bytes).unwrap();
    let data = DataObject::parse(8, header, &bytes, true).unwrap();
    assert!(data.compressed());
    assert_eq!(data.payload_offset, 80);
    assert_eq!(data.payload_len, 8);
}

fn object(kind: u8, size: u64, len: usize) -> Vec<u8> {
    let mut bytes = vec![0_u8; len];
    bytes[0] = kind;
    bytes[8..16].copy_from_slice(&size.to_le_bytes());
    bytes
}

#[test]
fn entry_declaring_more_items_than_it_holds_is_truncated() {
    let bytes = object(KIND_ENTRY, 64 + 32, 64 + 16);
    assert!(matches!(
        EntryObject::parse(0, &bytes, false),
        Err(Fault::Truncated)
    ));
    let bytes = object(KIND_ENTRY, u64::MAX, 64);
    assert!(EntryObject::parse(0, &bytes, true).is_err());
}

#[test]
fn entry_smaller_than_its_fixed_part_is_corrupt() {
    let bytes = object(KIND_ENTRY, 63, 64);
    assert!(matches!(
        EntryObject::parse(0, &bytes, false),
        Err(Fault::Corrupt)
    ));
}

#[test]
fn partial_trailing_item_of_an_entry_is_ignored() {
    let mut bytes = object(KIND_ENTRY, 64 + 20, 64 + 20);
    bytes[64..72].copy_from_slice(&900_u64.to_le_bytes());
    assert_eq!(EntryObject::parse(0, &bytes, false).unwrap().items, [900]);
    let compact = object(KIND_ENTRY, 64 + 6, 64 + 6);
    assert_eq!(
        EntryObject::parse(0, &compact, true).unwrap().items.len(),
        1
    );
}

#[test]
fn entry_without_items_has_none() {
    let bytes = object(KIND_ENTRY, 64, 64);
    assert!(
        EntryObject::parse(8, &bytes, false)
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(EntryObject::MIN_SIZE, 64);
    assert_eq!(EntryObject::max_size(false), 64 + 16 * 65_536);
}

#[test]
fn field_name_longer_than_the_limit_is_corrupt() {
    let too_long = object(KIND_FIELD, FIELD_PAYLOAD + MAX_FIELD_NAME + 1, 16);
    assert!(matches!(FieldObject::parse(&too_long), Err(Fault::Corrupt)));
    let longest = object(
        KIND_FIELD,
        FIELD_PAYLOAD + MAX_FIELD_NAME,
        usize::try_from(FIELD_PAYLOAD + MAX_FIELD_NAME).unwrap(),
    );
    assert_eq!(
        FieldObject::parse(&longest).unwrap().name.len() as u64,
        MAX_FIELD_NAME
    );
    assert_eq!(FieldObject::MAX_SIZE, FIELD_PAYLOAD + MAX_FIELD_NAME);
}

#[test]
fn field_object_cut_short_is_truncated() {
    let bytes = object(KIND_FIELD, 60, 44);
    assert!(FieldObject::parse(&bytes).unwrap().name.len() == 4);
    let short = object(KIND_FIELD, 60, 16);
    assert!(matches!(FieldObject::parse(&short), Err(Fault::Truncated)));
}

#[test]
fn data_object_of_a_compact_file_needs_the_longer_fixed_part() {
    let bytes = object(KIND_DATA, 64, 72);
    let header = ObjectHeader::parse(&bytes).unwrap();
    assert!(matches!(
        DataObject::parse(0, header, &bytes, true),
        Err(Fault::Corrupt)
    ));
    let data = DataObject::parse(0, header, &bytes, false).unwrap();
    assert_eq!((data.payload_offset, data.payload_len), (64, 0));
    assert!(!data.compressed());
}

#[test]
fn data_object_at_the_end_of_the_address_space_is_corrupt() {
    let bytes = object(KIND_DATA, 80, 72);
    let header = ObjectHeader::parse(&bytes).unwrap();
    assert!(matches!(
        DataObject::parse(u64::MAX - 8, header, &bytes, false),
        Err(Fault::Corrupt)
    ));
}

#[test]
fn unknown_compression_bits_are_read_as_stored() {
    let mut bytes = object(KIND_DATA, 70, 72);
    bytes[1] = 0x80;
    let header = ObjectHeader::parse(&bytes).unwrap();
    let data = DataObject::parse(0, header, &bytes, false).unwrap();
    assert!(!data.compressed());
    assert_eq!(decompress(0x80, TEXT.to_vec(), 1000).unwrap().bytes, TEXT);
}

#[test]
fn corrupt_compressed_streams_fail_without_output() {
    let mut prefix = (u64::MAX).to_le_bytes().to_vec();
    prefix.extend_from_slice(&[0xf0, 1, 2]);
    let huge = decompress(FLAG_COMPRESSED_LZ4, prefix, 1000).unwrap();
    assert!(huge.truncated && huge.bytes.is_empty());
    assert!(decompress(FLAG_COMPRESSED_LZ4, Vec::new(), 1000).is_err());
}

#[test]
fn zero_limit_cuts_every_payload_to_nothing() {
    let plain = decompress(0, TEXT.to_vec(), 0).unwrap();
    assert!(plain.bytes.is_empty() && plain.truncated);
    let stored = zstd::encode_all(TEXT, 3).unwrap();
    let zstd = decompress(FLAG_COMPRESSED_ZSTD, stored, 0).unwrap();
    assert!(zstd.bytes.is_empty() && zstd.truncated);
    let empty = decompress(0, Vec::new(), 0).unwrap();
    assert!(!empty.truncated);
}

#[test]
fn array_items_are_four_bytes_in_compact_files() {
    assert_eq!(array_item_size(false), 8);
    assert_eq!(array_item_size(true), 4);
    assert_eq!(entry_item_size(false), 16);
    assert_eq!(entry_item_size(true), 4);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
