// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sandbox/src/tests/store.rs
// Responsibility:   Tests of the store of the layers: numbering, records, locks, removal and retention.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::path::PathBuf;
use std::time::Duration;

use nurt_contracts::error::ErrorCode;

use super::retention::{Retention, prune};
use super::*;

/// One second in nanoseconds.
const SECOND: i64 = 1_000_000_000;

/// A new empty state directory of one test.
fn state(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nurt-sandbox-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The record of a pending layer `id` created at `created_ns`.
fn manifest(id: &str, state: LayerState, created_ns: i64) -> LayerManifest {
    LayerManifest {
        format: FORMAT.to_owned(),
        id: id.to_owned(),
        state,
        session: Some("s1".to_owned()),
        created_ns,
        finished_ns: Some(created_ns + SECOND),
        mode: "rootless".to_owned(),
        identity: "user".to_owned(),
        net: "block".to_owned(),
        store: "memory".to_owned(),
        elevated: false,
        backend: None,
        uid: Some(1000),
        gid: Some(1000),
        command: vec!["make".to_owned(), "install".to_owned()],
        cwd: "/home/user/app".to_owned(),
        limit: 2 << 30,
        used: 0,
        mounts_overlaid: 3,
        mounts_readonly: 0,
        mounts_hidden: 2,
        runs: Vec::new(),
        counts: LayerCounts::default(),
        committed_op: None,
        notes: Vec::new(),
    }
}

/// Covers the case: identifiers are numbered without reuse, also after a removal.
#[test]
fn identifiers_are_never_given_twice() {
    let dir = state("ids");
    let store = Store::new(&dir);
    assert_eq!(store.next_id().unwrap(), "sb1");
    store.create(&manifest("sb1", LayerState::Pending, 0)).unwrap();
    assert_eq!(store.next_id().unwrap(), "sb2");
    store.remove("sb1").unwrap();
    assert_eq!(store.next_id().unwrap(), "sb3");
    std::fs::remove_file(store.root().join("sequence")).unwrap();
    store.create(&manifest("sb7", LayerState::Pending, 0)).unwrap();
    assert_eq!(store.next_id().unwrap(), "sb8", "the layers in the store count too");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: a record is written privately, read back and listed in the order of numbers.
#[test]
fn a_record_is_written_read_and_listed() {
    let dir = state("records");
    let store = Store::new(&dir);
    for id in ["sb10", "sb2", "sb1"] {
        store.create(&manifest(id, LayerState::Pending, 0)).unwrap();
    }
    std::fs::create_dir_all(store.root().join("sb11.partial")).unwrap();
    std::fs::create_dir_all(store.root().join("other")).unwrap();
    assert_eq!(store.ids().unwrap(), ["sb1", "sb2", "sb10"]);
    let mut record = store.read("sb2").unwrap();
    assert_eq!(record.command, ["make", "install"]);
    record.state = LayerState::Discarded;
    store.write(&record).unwrap();
    assert_eq!(store.read("sb2").unwrap().state, LayerState::Discarded);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: PathBuf| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(store.root().to_path_buf()), 0o700);
        assert_eq!(mode(store.layer_dir("sb2").join("layer.json")), 0o600);
    }
    assert_eq!(
        store.create(&manifest("sb2", LayerState::Pending, 0)).unwrap_err().code(),
        ErrorCode::Exists
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: a missing layer, a wrong identifier and a damaged record have their errors.
#[test]
fn missing_and_damaged_layers_have_their_errors() {
    let dir = state("errors");
    let store = Store::new(&dir);
    let missing = store.read("sb4").unwrap_err();
    assert_eq!(missing.code(), ErrorCode::NotFound);
    assert_eq!(missing.problem.as_deref(), Some("sandbox"));
    assert_eq!(store.read("sb04").unwrap_err().code(), ErrorCode::InvalidValue);
    store.create(&manifest("sb1", LayerState::Pending, 0)).unwrap();
    let path = store.layer_dir("sb1").join("layer.json");
    std::fs::write(&path, "{\"format\":\"nurt-sandbox/9\"}").unwrap();
    let error = store.read("sb1").unwrap_err();
    assert_eq!(error.code(), ErrorCode::SandboxCorrupt);
    assert!(error.message.contains("nurt-sandbox/9"), "{}", error.message);
    let other = manifest("sb2", LayerState::Pending, 0).to_bytes().unwrap();
    std::fs::write(&path, other).unwrap();
    assert_eq!(store.read("sb1").unwrap_err().code(), ErrorCode::SandboxCorrupt);
    std::fs::write(&path, "not json").unwrap();
    assert_eq!(store.read("sb1").unwrap_err().code(), ErrorCode::SandboxCorrupt);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: a held layer cannot be held twice, and an active layer without a holder is lost.
#[test]
fn an_active_layer_without_a_holder_is_lost() {
    let dir = state("locks");
    let store = Store::new(&dir);
    store.create(&manifest("sb1", LayerState::Running, 0)).unwrap();
    let record = store.read("sb1").unwrap();
    assert_eq!(store.effective_state(&record), LayerState::Lost);
    let held = store.hold("sb1").unwrap();
    assert!(store.is_held("sb1"));
    assert_eq!(store.effective_state(&record), LayerState::Running);
    assert_eq!(store.hold("sb1").unwrap_err().code(), ErrorCode::InUse);
    drop(held);
    assert!(!store.is_held("sb1"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: a layer with a directory of mode 0000 is removed and its bytes are counted.
#[test]
fn a_layer_with_a_closed_directory_is_removed() {
    let dir = state("remove");
    let store = Store::new(&dir);
    store.create(&manifest("sb1", LayerState::Pending, 0)).unwrap();
    let work = store.layer_dir("sb1").join("rt").join("work");
    std::fs::create_dir_all(work.join("inner")).unwrap();
    std::fs::write(work.join("inner").join("data"), [0_u8; 100]).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&work, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    let size = store.size("sb1");
    let freed = store.remove("sb1").unwrap();
    assert!(freed >= 100 || size == 0, "{freed}");
    assert!(!store.layer_dir("sb1").exists());
    assert_eq!(store.remove("sb1").unwrap_err().code(), ErrorCode::NotFound);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: the retention removes ended and old pending layers and keeps the rest.
#[test]
fn the_retention_removes_ended_and_old_pending_layers() {
    let dir = state("retention");
    let store = Store::new(&dir);
    let now = 100_000 * SECOND;
    let hour = 3600 * SECOND;
    store.create(&manifest("sb1", LayerState::Committed, now - 2 * hour)).unwrap();
    store.create(&manifest("sb2", LayerState::Discarded, now - 10 * SECOND)).unwrap();
    store.create(&manifest("sb3", LayerState::Pending, now - 3 * hour)).unwrap();
    store.create(&manifest("sb4", LayerState::Pending, now - 10 * SECOND)).unwrap();
    store.create(&manifest("sb5", LayerState::Running, now - 3 * hour)).unwrap();
    let held = store.hold("sb5").unwrap();
    let limits = Retention {
        retention: Duration::from_secs(3600),
        pending_max_age: Duration::from_secs(2 * 3600),
        max_layers: 64,
        store_max_size: u64::MAX,
    };
    let removed = prune(&store, &limits, now).unwrap();
    assert_eq!(removed, ["sb3", "sb1"]);
    assert_eq!(store.ids().unwrap(), ["sb2", "sb4", "sb5"]);
    drop(held);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: above the number of layers the oldest ended layers go first and pending ones stay.
#[test]
fn above_the_number_of_layers_the_oldest_ended_go() {
    let dir = state("count");
    let store = Store::new(&dir);
    let now = 100_000 * SECOND;
    store.create(&manifest("sb1", LayerState::Pending, now - 50 * SECOND)).unwrap();
    store.create(&manifest("sb2", LayerState::Discarded, now - 40 * SECOND)).unwrap();
    store.create(&manifest("sb3", LayerState::Failed, now - 30 * SECOND)).unwrap();
    store.create(&manifest("sb4", LayerState::Committed, now - 20 * SECOND)).unwrap();
    let limits = Retention {
        retention: Duration::from_secs(3600),
        pending_max_age: Duration::from_secs(3600),
        max_layers: 2,
        store_max_size: u64::MAX,
    };
    assert_eq!(prune(&store, &limits, now).unwrap(), ["sb2", "sb3"]);
    assert_eq!(store.ids().unwrap(), ["sb1", "sb4"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: every state has a name and the transitions follow the life of a layer.
#[test]
fn states_have_names_and_transitions() {
    for state in LayerState::ALL {
        assert_eq!(LayerState::parse(state.as_str()), Some(state));
    }
    assert_eq!(LayerState::parse("gone"), None);
    assert!(LayerState::Creating.may_become(LayerState::Running));
    assert!(LayerState::Pending.may_become(LayerState::Running), "another run in the same layer");
    assert!(LayerState::Lost.may_become(LayerState::Discarded));
    assert!(!LayerState::Discarded.may_become(LayerState::Pending));
    assert!(!LayerState::Running.may_become(LayerState::Committed));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
