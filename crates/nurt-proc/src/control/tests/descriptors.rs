// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::control::tests::descriptors
// Responsibility:   Files given to a program as descriptors above 2, `3>file` and `3<file`.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Files given to a program as descriptors above 2, `3>file` and `3<file`.
//! The fixture reaches a descriptor through `/dev/fd`, so a descriptor that
//! the program did not inherit is seen as missing.

use super::*;
use crate::iface::{DescriptorAccess, ExtraDescriptor};

fn given(number: u32, path: PathBuf, access: DescriptorAccess) -> ExtraDescriptor {
    ExtraDescriptor {
        number,
        path,
        access,
    }
}

#[test]
fn a_file_is_written_through_a_descriptor() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.txt");
    let mut spawn = request(&["fd-write", "3", "hello"], limits());
    spawn.descriptors = vec![given(3, path.clone(), DescriptorAccess::Write)];
    let mut started = start(spawn);
    let end = finish(&mut started);
    assert_eq!(end.exit_code, Some(0));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello\n");
}

#[test]
fn a_file_is_read_through_a_descriptor() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.txt");
    std::fs::write(&path, "data\n").unwrap();
    let mut spawn = request(&["fd-read", "4"], limits());
    spawn.descriptors = vec![given(4, path, DescriptorAccess::Read)];
    let mut started = start(spawn);
    let end = finish(&mut started);
    assert_eq!(end.exit_code, Some(0));
    assert_eq!(started.sink.stdout(), "data\n");
}

#[test]
fn a_read_and_write_file_keeps_its_content_when_opened() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("both.txt");
    std::fs::write(&path, "kept\n").unwrap();
    let mut spawn = request(&["fd-read", "5"], limits());
    spawn.descriptors = vec![given(5, path, DescriptorAccess::ReadWrite)];
    let mut started = start(spawn);
    finish(&mut started);
    assert_eq!(started.sink.stdout(), "kept\n");
}

#[test]
fn a_write_descriptor_empties_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.txt");
    std::fs::write(&path, "old content\n").unwrap();
    let mut spawn = request(&["fd-open", "3"], limits());
    spawn.descriptors = vec![given(3, path.clone(), DescriptorAccess::Write)];
    let mut started = start(spawn);
    let end = finish(&mut started);
    assert_eq!(end.exit_code, Some(0));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
}

#[test]
fn a_descriptor_that_is_not_given_is_closed() {
    let mut started = start(request(&["fd-open", "6"], limits()));
    assert_eq!(finish(&mut started).exit_code, Some(3));
    let dir = tempfile::tempdir().unwrap();
    let mut spawn = request(&["fd-open", "6"], limits());
    spawn.descriptors = vec![given(
        6,
        dir.path().join("six.txt"),
        DescriptorAccess::Write,
    )];
    let mut started = start(spawn);
    assert_eq!(finish(&mut started).exit_code, Some(0));
}

#[test]
fn several_descriptors_reach_their_own_files_whatever_their_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.txt");
    let second = dir.path().join("second.txt");
    std::fs::write(&first, "one\n").unwrap();
    std::fs::write(&second, "two\n").unwrap();
    // This process holds files of its own, so that the numbers asked for are
    // not all free here.
    let held: Vec<std::fs::File> = (0..6)
        .map(|_| std::fs::File::open(&first).unwrap())
        .collect();
    let mut spawn = request(&["fd-read", "4"], limits());
    spawn.descriptors = vec![
        given(3, second.clone(), DescriptorAccess::Read),
        given(4, first.clone(), DescriptorAccess::Read),
        given(9, second, DescriptorAccess::Read),
    ];
    let mut started = start(spawn);
    finish(&mut started);
    drop(held);
    assert_eq!(started.sink.stdout(), "one\n");
    let mut other = request(&["fd-read", "3"], limits());
    other.descriptors = vec![
        given(3, first.clone(), DescriptorAccess::Read),
        given(4, first, DescriptorAccess::Read),
    ];
    let mut started = start(other);
    finish(&mut started);
    assert_eq!(started.sink.stdout(), "one\n");
}

#[test]
fn a_file_that_cannot_be_opened_is_a_spawn_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut spawn = request(&["fd-open", "3"], limits());
    spawn.descriptors = vec![given(
        3,
        dir.path().join("absent").join("file.txt"),
        DescriptorAccess::Read,
    )];
    let error = super::super::start(spawn, Arc::new(Collect::default()), CancelToken::new())
        .err()
        .map(|error| error.code());
    assert_eq!(error, Some(ErrorCode::Spawn));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
