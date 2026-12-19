// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sandbox/src/tests/layers.rs
// Responsibility:   Tests of the commands of the layers on a store in a temporary directory.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::path::PathBuf;

use nurt_contracts::error::ErrorCode;

use super::*;
use crate::store::{FORMAT, LayerCounts, LayerRun};

/// One second in nanoseconds.
const SECOND: i64 = 1_000_000_000;

/// A new empty state directory of one test.
fn state(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nurt-sandbox-layers-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The record of the layer `id` of the session `session`, created at `created_ns`.
fn manifest(id: &str, state: LayerState, session: &str, created_ns: i64) -> LayerManifest {
    LayerManifest {
        format: FORMAT.to_owned(),
        id: id.to_owned(),
        state,
        session: Some(session.to_owned()),
        created_ns,
        finished_ns: None,
        mode: "rootless".to_owned(),
        identity: "user".to_owned(),
        net: "block".to_owned(),
        store: "memory".to_owned(),
        elevated: false,
        backend: None,
        uid: Some(1000),
        gid: Some(1000),
        command: vec!["make".to_owned()],
        cwd: "/home/user/app".to_owned(),
        limit: 2 << 30,
        used: 0,
        mounts_overlaid: 3,
        mounts_readonly: 1,
        mounts_hidden: 2,
        runs: Vec::new(),
        counts: LayerCounts::default(),
        committed_op: None,
        notes: vec!["fs_readonly:/mnt/data".to_owned()],
    }
}

/// Covers the case: the record carries the record of the layer, its last exit code and the next steps.
#[test]
fn the_record_carries_the_layer_and_the_next_steps() {
    let mut layer = manifest("sb4", LayerState::Pending, "s1", 5 * SECOND);
    layer.runs.push(LayerRun {
        command: vec!["make".to_owned()],
        exit_code: Some(2),
        ..LayerRun::default()
    });
    layer.counts.created = 7;
    let record = layer_record(&layer, LayerState::Pending, 4096);
    assert_eq!(record.id, "sb4");
    assert_eq!(record.state, "pending");
    assert_eq!(record.exit_code, Some(2));
    assert_eq!(record.created_files, 7);
    assert_eq!(record.used.bytes(), 4096);
    assert_eq!(record.created, Instant::from_unix_nanos(5 * SECOND));
    assert!(!record.applied);
    assert_eq!(record.next, ["sandbox.show sb4", "sandbox.discard sb4"]);
    assert!(next_steps("sb4", LayerState::Committed).is_empty());
    assert_eq!(
        next_steps("sb4", LayerState::Lost),
        ["sandbox.show sb4 part: mounts", "sandbox.discard sb4"]
    );
}

/// Covers the case: the list shows the layers of the session, by state and the last ones only.
#[test]
fn the_list_selects_by_session_state_and_number() {
    let dir = state("list");
    let store = Store::new(&dir);
    store.create(&manifest("sb1", LayerState::Pending, "s1", 0)).unwrap();
    store.create(&manifest("sb2", LayerState::Discarded, "s1", 0)).unwrap();
    store.create(&manifest("sb3", LayerState::Pending, "s2", 0)).unwrap();
    store.create(&manifest("sb4", LayerState::Running, "s1", 0)).unwrap();
    store.create(&manifest("sb5", LayerState::Pending, "s1", 0)).unwrap();
    std::fs::write(store.layer_dir("sb5").join("layer.json"), "damaged").unwrap();
    let ids = |query: &ListQuery| -> Vec<String> {
        list(&store, query).unwrap().into_iter().map(|record| record.id).collect()
    };
    let session = ListQuery {
        session: Some("s1".to_owned()),
        ..ListQuery::default()
    };
    assert_eq!(ids(&session), ["sb1", "sb2", "sb4"]);
    assert_eq!(ids(&ListQuery::default()), ["sb1", "sb2", "sb3", "sb4"]);
    let lost = ListQuery {
        state: Some(LayerState::Lost),
        ..session.clone()
    };
    assert_eq!(ids(&lost), ["sb4"], "a running layer that no process holds is lost");
    let last = ListQuery {
        limit: Some(2),
        ..session
    };
    assert_eq!(ids(&last), ["sb2", "sb4"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: the steps of a saved plan of mounts become records, and a layer without one has none.
#[test]
fn the_plan_of_the_mounts_becomes_records() {
    let dir = state("mounts");
    let store = Store::new(&dir);
    store.create(&manifest("sb1", LayerState::Pending, "s1", 0)).unwrap();
    assert!(mount_records(&store, "sb1").unwrap().is_empty());
    let plan = crate::mounts::MountPlan {
        steps: vec![crate::mounts::MountStep::Kernel {
            mount_point: b"/proc".to_vec(),
            kind: crate::mounts::Pseudo::Proc,
        }],
        skipped: 0,
        notes: Vec::new(),
    };
    std::fs::write(
        store.layer_dir("sb1").join("plan.json"),
        serde_json::to_vec(&plan).unwrap(),
    )
    .unwrap();
    let records = mount_records(&store, "sb1").unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].get("layer"), Some(&Value::Text("sb1".to_owned())));
    assert_eq!(records[0].get("no"), Some(&Value::Int(1)));
    assert_eq!(records[0].get("step"), Some(&Value::Text("kernel".to_owned())));
    std::fs::write(store.layer_dir("sb1").join("plan.json"), "{").unwrap();
    assert_eq!(
        mount_records(&store, "sb1").unwrap_err().code(),
        ErrorCode::SandboxCorrupt
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: one layer is discarded unless a process holds it, also when its record is damaged.
#[test]
fn one_layer_is_discarded_unless_a_process_holds_it() {
    let dir = state("one");
    let store = Store::new(&dir);
    store.create(&manifest("sb1", LayerState::Pending, "s1", 0)).unwrap();
    store.create(&manifest("sb2", LayerState::Running, "s1", 0)).unwrap();
    store.create(&manifest("sb3", LayerState::Pending, "s1", 0)).unwrap();
    std::fs::write(store.layer_dir("sb3").join("layer.json"), "damaged").unwrap();
    let held = store.hold("sb2").unwrap();
    let busy = select(&store, &Selection::One("sb2".to_owned()), 0).unwrap_err();
    assert_eq!(busy.code(), ErrorCode::InUse);
    assert_eq!(
        select(&store, &Selection::One("sb9".to_owned()), 0).unwrap_err().code(),
        ErrorCode::NotFound
    );
    assert_eq!(
        select(&store, &Selection::One("layer".to_owned()), 0).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    for id in ["sb1", "sb3"] {
        let ids = select(&store, &Selection::One(id.to_owned()), 0).unwrap();
        let removed = discard(&store, &ids).unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].0, id);
    }
    assert_eq!(store.ids().unwrap(), ["sb2"]);
    drop(held);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: an age selects the layers that ended earlier and skips held ones.
#[test]
fn an_age_selects_the_older_layers_that_no_process_holds() {
    let dir = state("age");
    let store = Store::new(&dir);
    let now = 10_000 * SECOND;
    store.create(&manifest("sb1", LayerState::Pending, "s1", now - 900 * SECOND)).unwrap();
    store.create(&manifest("sb2", LayerState::Running, "s1", now - 900 * SECOND)).unwrap();
    store.create(&manifest("sb3", LayerState::Pending, "s2", now - 10 * SECOND)).unwrap();
    let held = store.hold("sb2").unwrap();
    let ids = select(&store, &Selection::OlderThan(60 * SECOND), now).unwrap();
    assert_eq!(ids, ["sb1"]);
    drop(held);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: the descriptors name the commands, take no input and have the right interface.
#[test]
fn the_descriptors_name_the_commands() {
    assert_eq!(List.descriptor().command, "sandbox.list");
    assert_eq!(Show.descriptor().command, "sandbox.show");
    assert_eq!(Discard.descriptor().command, "sandbox.discard");
    assert_eq!(Discard.descriptor().input, InputKinds::None);
    assert!(List.as_read().is_some() && Show.as_read().is_some());
    assert!(Discard.as_effect().is_some() && Discard.as_read().is_none());
    let effect = discarded("sb3", 512);
    assert_eq!(effect.target.as_deref(), Some("sandbox:sb3"));
    assert_eq!(effect.summary.and_then(|summary| summary.get("bytes").copied()), Some(512));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
