// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-fs/src/windows/meta_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (meta_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn converts_filetime_at_epoch_boundaries() {
    assert_eq!(filetime_to_unix_ns(UNIX_EPOCH_TICKS), 0);
    assert_eq!(filetime_to_unix_ns(UNIX_EPOCH_TICKS - 1), -100);
    assert_eq!(filetime_to_unix_ns(0), i64::MIN);
    assert_eq!(filetime_to_unix_ns(i64::MAX), i64::MAX);
    assert_eq!(filetime_to_unix_ns(i64::MIN), i64::MIN);
}

#[test]
fn converts_unix_time_to_filetime_rounding_down() {
    assert_eq!(unix_ns_to_filetime(0), UNIX_EPOCH_TICKS);
    assert_eq!(unix_ns_to_filetime(199), UNIX_EPOCH_TICKS + 1);
    assert_eq!(unix_ns_to_filetime(-1), UNIX_EPOCH_TICKS - 1);
    assert_eq!(unix_ns_to_filetime(-150), UNIX_EPOCH_TICKS - 2);
}

#[test]
fn maps_every_unix_time_to_a_positive_filetime() {
    assert!(unix_ns_to_filetime(i64::MIN) > 0);
    assert!(unix_ns_to_filetime(i64::MAX) > 0);
}

#[test]
fn round_trips_times_at_tick_resolution() {
    for nanos in [
        0,
        1_700_000_000_000_000_000,
        -1_000_000_000_000_000_000,
        100,
    ] {
        assert_eq!(filetime_to_unix_ns(unix_ns_to_filetime(nanos)), nanos);
    }
}

#[test]
fn treats_zero_filetime_as_unrecorded() {
    assert_eq!(optional_filetime(0), None);
    assert_eq!(optional_filetime(UNIX_EPOCH_TICKS), Some(0));
}

#[test]
fn synthesises_mode_from_read_only_attribute() {
    assert_eq!(synthesize_mode(0), 0o666);
    assert_eq!(synthesize_mode(ARCHIVE), 0o666);
    assert_eq!(synthesize_mode(READONLY), 0o444);
    assert_eq!(synthesize_mode(DIRECTORY), 0o777);
    assert_eq!(synthesize_mode(DIRECTORY | READONLY), 0o555);
}

#[test]
fn maps_mode_back_to_read_only_attribute() {
    assert_eq!(attributes_for_mode(ARCHIVE, 0o444), ARCHIVE | READONLY);
    assert_eq!(attributes_for_mode(ARCHIVE | READONLY, 0o644), ARCHIVE);
    assert_eq!(attributes_for_mode(READONLY, 0o200), 0);
    for attributes in [0, READONLY, DIRECTORY, DIRECTORY | READONLY] {
        let mode = synthesize_mode(attributes);
        assert_eq!(attributes_for_mode(attributes, mode), attributes);
    }
}

#[test]
fn expresses_empty_attribute_set_as_normal() {
    assert_eq!(basic_info_attributes(0), NORMAL);
    assert_eq!(basic_info_attributes(DIRECTORY | COMPRESSED), NORMAL);
    assert_eq!(basic_info_attributes(DIRECTORY | HIDDEN), HIDDEN);
    assert_eq!(
        basic_info_attributes(JOURNAL_DIRECTORY_ATTRIBUTES | ARCHIVE),
        HIDDEN | SYSTEM | NOT_CONTENT_INDEXED | ARCHIVE
    );
}

#[test]
fn reports_unsettable_attribute_bits() {
    assert_eq!(unsettable_attributes(HIDDEN | READONLY), 0);
    assert_eq!(unsettable_attributes(HIDDEN | COMPRESSED), COMPRESSED);
    assert_eq!(
        unsettable_attributes(ENCRYPTED | DIRECTORY),
        ENCRYPTED | DIRECTORY
    );
}

#[test]
fn reports_compression_and_encryption_differences() {
    assert!(untransferable_attributes(ARCHIVE, 0).is_empty());
    assert_eq!(
        untransferable_attributes(ENCRYPTED | COMPRESSED, 0),
        ["attribute:compressed", "attribute:encrypted"]
    );
    assert_eq!(
        untransferable_attributes(0, COMPRESSED),
        ["attribute:compressed"]
    );
}

#[test]
fn classifies_entry_kinds() {
    assert_eq!(classify_kind(0, 0), FileKind::File);
    assert_eq!(classify_kind(DIRECTORY, 0), FileKind::Directory);
    assert_eq!(
        classify_kind(REPARSE_POINT, reparse_tags::SYMLINK),
        FileKind::Symlink
    );
    assert_eq!(
        classify_kind(REPARSE_POINT | DIRECTORY, reparse_tags::SYMLINK),
        FileKind::Symlink
    );
    assert_eq!(
        classify_kind(REPARSE_POINT | DIRECTORY, reparse_tags::MOUNT_POINT),
        FileKind::Junction
    );
    assert_eq!(
        classify_kind(REPARSE_POINT, reparse_tags::AF_UNIX),
        FileKind::Special
    );
    assert_eq!(
        classify_kind(REPARSE_POINT, reparse_tags::LX_FIFO),
        FileKind::Special
    );
    assert_eq!(
        classify_kind(REPARSE_POINT, reparse_tags::LX_CHR),
        FileKind::Special
    );
    assert_eq!(
        classify_kind(REPARSE_POINT, reparse_tags::LX_BLK),
        FileKind::Special
    );
    assert_eq!(classify_kind(REPARSE_POINT, 0x9000_001A), FileKind::File);
    assert_eq!(
        classify_kind(REPARSE_POINT | DIRECTORY, 0x9000_001A),
        FileKind::Directory
    );
    assert_eq!(classify_kind(DEVICE, 0), FileKind::Special);
    assert_eq!(
        classify_kind(DIRECTORY, reparse_tags::SYMLINK),
        FileKind::Directory
    );
}

#[test]
fn never_enters_reparse_points() {
    assert!(!is_leaf_for_recursion(DIRECTORY, 0));
    assert!(is_leaf_for_recursion(DIRECTORY | REPARSE_POINT, 0));
    assert!(is_leaf_for_recursion(
        DIRECTORY | REPARSE_POINT,
        reparse_tags::SYMLINK
    ));
    assert!(is_leaf_for_recursion(
        DIRECTORY | REPARSE_POINT,
        reparse_tags::MOUNT_POINT
    ));
    assert!(is_leaf_for_recursion(0, 0));
    assert!(is_leaf_for_recursion(REPARSE_POINT, 0));
}

#[test]
fn enters_the_directory_placeholders_of_cloud_providers() {
    for tag in [0x9000_001A, 0x9000_101A, 0x9000_F01A] {
        assert!(is_cloud_placeholder_tag(tag), "{tag:#x}");
        assert!(!is_leaf_for_recursion(DIRECTORY | REPARSE_POINT, tag));
        assert!(is_leaf_for_recursion(REPARSE_POINT, tag));
    }
    for tag in [
        0,
        reparse_tags::SYMLINK,
        reparse_tags::MOUNT_POINT,
        0x8000_000A,
    ] {
        assert!(!is_cloud_placeholder_tag(tag), "{tag:#x}");
    }
}

#[test]
fn splits_128_bit_file_id_into_halves() {
    let mut identifier = [0_u8; 16];
    identifier[0] = 0x01;
    identifier[7] = 0x02;
    identifier[8] = 0x03;
    identifier[15] = 0x04;
    let id = file_id(7, identifier);
    assert_eq!(id.volume, 7);
    assert_eq!(id.low, 0x0200_0000_0000_0001);
    assert_eq!(id.high, 0x0400_0000_0000_0003);
}

#[test]
fn builds_portable_metadata_from_raw_information() {
    let raw = RawFileInfo {
        attributes: READONLY | ARCHIVE,
        reparse_tag: 0,
        size: 42,
        links: 2,
        created: UNIX_EPOCH_TICKS + 10,
        accessed: 0,
        modified: UNIX_EPOCH_TICKS + 20,
        changed: UNIX_EPOCH_TICKS + 30,
        volume_serial: 9,
        file_id: [1; 16],
    };
    let meta = raw.to_meta();
    assert_eq!(meta.kind, FileKind::File);
    assert_eq!(meta.size, 42);
    assert_eq!(meta.mode, 0o444);
    assert_eq!((meta.uid, meta.gid), (None, None));
    assert_eq!(meta.links, 2);
    assert_eq!(meta.created_ns, Some(1_000));
    assert_eq!(meta.accessed_ns, None);
    assert_eq!(meta.modified_ns, 2_000);
    assert_eq!(meta.changed_ns, Some(3_000));
    assert_eq!(meta.file_id.volume, 9);
    assert_eq!(meta.windows_attributes, READONLY | ARCHIVE);
}

#[test]
fn reports_zero_size_for_directories() {
    let raw = RawFileInfo {
        attributes: DIRECTORY,
        reparse_tag: 0,
        size: 4096,
        links: 1,
        created: 0,
        accessed: 0,
        modified: 0,
        changed: 0,
        volume_serial: 0,
        file_id: [0; 16],
    };
    let meta = raw.to_meta();
    assert_eq!(meta.kind, FileKind::Directory);
    assert_eq!(meta.size, 0);
    assert_eq!(meta.mode, 0o777);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
