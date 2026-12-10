// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-fs/src/linux/copy_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (copy).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};

use super::*;

/// Source of 3 MiB + 5 bytes with a hole in the middle; larger than the
/// fallback buffer so that the buffered copy loops.
fn sparse_source(dir: &Path) -> (std::path::PathBuf, Vec<u8>) {
    let path = dir.join("source");
    let mut file = File::create(&path).expect("source");
    let length = 3 * FALLBACK_BUFFER as u64 + 5;
    file.set_len(length).expect("length");
    file.write_all(b"head").expect("head");
    file.seek(SeekFrom::End(-4)).expect("seek");
    file.write_all(b"tail").expect("tail");
    drop(file);
    let content = fs::read(&path).expect("content");
    (path, content)
}

/// Covers the case: source that shrank gives a copy of its present length.
#[test]
fn source_that_shrank_gives_a_copy_of_its_present_length() {
    let dir = tempfile::tempdir().expect("directory");
    let source = dir.path().join("source");
    fs::write(&source, b"0123456789").expect("source");
    let target = dir.path().join("target");
    let pair = open_pair(&source, &target, "copy_file").expect("pair");
    for in_kernel in [true, false] {
        let mut copier = Copier {
            source: pair.source.as_fd(),
            destination: pair.destination.as_fd(),
            in_kernel,
        };
        assert_eq!(copier.copy_data(40), Ok(10));
    }
    assert_eq!(copy_file(&source, &dir.path().join("whole")), Ok(10));
}

/// Covers the case: file that reports no size is copied to its end.
#[test]
fn file_that_reports_no_size_is_copied_to_its_end() {
    let source = Path::new("/proc/self/status");
    let Ok(text) = fs::read(source) else {
        return;
    };
    assert!(!text.is_empty());
    let dir = tempfile::tempdir().expect("directory");
    let target = dir.path().join("target");
    let length = copy_file(source, &target).expect("copy");
    let copied = fs::read(&target).expect("target");
    assert_eq!(length, copied.len() as u64);
    assert!(copied.starts_with(b"Name:"));
    let empty = dir.path().join("empty");
    fs::write(&empty, b"").expect("empty");
    assert_eq!(copy_file(&empty, &dir.path().join("copy")), Ok(0));
}

/// Covers the case: buffered fallback copies every range.
#[test]
fn buffered_fallback_copies_every_range() {
    let dir = tempfile::tempdir().expect("directory");
    let (source, content) = sparse_source(dir.path());
    let target = dir.path().join("target");
    let pair = open_pair(&source, &target, "copy_file").expect("pair");
    let mut copier = Copier {
        source: pair.source.as_fd(),
        destination: pair.destination.as_fd(),
        in_kernel: false,
    };
    copier.copy_data(pair.size).expect("copy");
    rustix::fs::ftruncate(pair.destination.as_fd(), pair.size).expect("length");
    drop(pair);
    assert_eq!(fs::read(&target).expect("target"), content);
}

/// Covers the case: copy without hole detection copies whole length.
#[test]
fn copy_without_hole_detection_copies_whole_length() {
    let dir = tempfile::tempdir().expect("directory");
    let (source, content) = sparse_source(dir.path());
    let target = dir.path().join("target");
    let pair = open_pair(&source, &target, "copy_file").expect("pair");
    let mut copier = Copier {
        source: pair.source.as_fd(),
        destination: pair.destination.as_fd(),
        in_kernel: true,
    };
    assert_eq!(copier.copy_range(0, pair.size), Ok(false));
    assert_eq!(copier.copy_range(pair.size, pair.size + 10), Ok(true));
    drop(pair);
    assert_eq!(fs::read(&target).expect("target"), content);
}

/// Covers the case: copies file consisting of one hole.
#[test]
fn copies_file_consisting_of_one_hole() {
    let dir = tempfile::tempdir().expect("directory");
    let source = dir.path().join("hole");
    let length = 3 * FALLBACK_BUFFER;
    File::create(&source)
        .expect("source")
        .set_len(length as u64)
        .expect("length");
    let target = dir.path().join("target");
    let copied = copy_file(&source, &target).expect("copy");
    assert_eq!(copied, length as u64);
    assert_eq!(fs::read(&target).expect("target"), vec![0; length]);
}

/// Covers the case: failed copy reports missing source and leaves no destination.
#[test]
fn failed_copy_reports_missing_source_and_leaves_no_destination() {
    let dir = tempfile::tempdir().expect("directory");
    let target = dir.path().join("target");
    let error = copy_file(&dir.path().join("missing"), &target).expect_err("missing source");
    assert_eq!(error.kind, FsErrorKind::NotFound);
    assert!(!target.exists());
    let source = dir.path().join("source");
    fs::write(&source, b"x").expect("source");
    let error = copy_file(&source, &dir.path().join("missing").join("target"))
        .expect_err("missing directory");
    assert_eq!(error.kind, FsErrorKind::NotFound);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
