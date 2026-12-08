// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/tests/fs_journal_unavailable.rs
// Responsibility:   Test of invariant C1: a journal that is requested but missing never refuses an operation.
// Dependencies:     nurt_node_bindings, tempfile
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The journal is requested (`NURT_NODE_UNDO=on`) but the host installed no
//! store. This test binary never installs one, so the state is
//! `Unavailable`, and a change still happens, without an entry.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

use nurt_node_bindings::bindings::fs::codec::Encoding;
use nurt_node_bindings::bindings::fs::constants;
use nurt_node_bindings::bindings::fs::ops::{self, Reply};
use nurt_node_bindings::bindings::fs::plan::{self, JournalState};

struct JournalRequested;

impl JournalRequested {
    fn start() -> JournalRequested {
        plan::override_journal_request(Some(true));
        JournalRequested
    }
}

impl Drop for JournalRequested {
    fn drop(&mut self) {
        plan::override_journal_request(None);
    }
}

fn flag(name: &str) -> i32 {
    constants::entries()
        .into_iter()
        .find(|(entry, _)| *entry == name)
        .map(|(_, value)| num_traits::AsPrimitive::<i32>::as_(value))
        .unwrap_or_else(|| panic!("constant {name} is missing"))
}

#[test]
fn a_missing_journal_does_not_refuse_the_operation() {
    let directory = tempfile::Builder::new()
        .prefix("nurt-fs-unavailable-")
        .tempdir()
        .expect("temporary directory");
    let _requested = JournalRequested::start();
    assert_eq!(plan::log_state(), JournalState::Unavailable);
    let created = directory.path().join("made");
    ops::mkdir_one(&created, 0o777).expect("mkdir without a journal");
    assert!(created.is_dir());
    let file = directory.path().join("file.txt");
    let flags = flag("O_WRONLY") | flag("O_CREAT") | flag("O_TRUNC");
    ops::write_path(&file, b"kept".to_vec(), flags, 0o644).expect("write without a journal");
    assert_eq!(std::fs::read(&file).expect("read"), b"kept");
    let Reply::Names { names, .. } =
        ops::read_dir(directory.path(), Encoding::Utf8, false).expect("readdir")
    else {
        panic!("names expected");
    };
    assert_eq!(names.len(), 2);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
