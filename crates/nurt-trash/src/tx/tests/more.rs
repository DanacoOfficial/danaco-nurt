// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::tests::more
// Responsibility:   Second part of the tests of the transaction of the log
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn a_hashed_etag_detects_a_same_size_rewrite_that_kept_the_modification_time() {
    let env = Env::new();
    let path = env.file("vol-a/racy.txt", b"aaaa");
    let kept = std::fs::metadata(path.as_path())
        .unwrap()
        .modified()
        .unwrap();
    let mut etag = env.fixture.fs.etag(&path, Follow::NoFollow).unwrap();
    etag.hash = Some(manifest::hash_bytes(b"aaaa"));
    racy_modify(&env, &path, etag.clone()).unwrap();
    foreign_rewrite_keeping_time(&path, b"bbbb", kept);
    let error = racy_modify(&env, &path, etag).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(env.read(&path), b"bbbb");
}

#[test]
pub(super) fn a_metadata_etag_of_a_file_changed_a_moment_ago_is_accepted() {
    let env = Env::new();
    let path = env.file("vol-a/fresh.txt", b"aaaa");
    let future = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    foreign_rewrite_keeping_time(&path, b"bbbb", future);
    let etag = env.fixture.fs.etag(&path, Follow::NoFollow).unwrap();
    assert!(etag.hash.is_none());
    racy_modify(&env, &path, etag).unwrap();
    assert_eq!(env.read(&path), b"bbbb");
}

#[test]
pub(super) fn provider_value_removal_is_restored_by_rollback() {
    let env = Env::new();
    let key = ProviderKey {
        scheme: ProviderScheme("registry".to_owned()),
        segments: vec!["HKCU".to_owned(), "Software".to_owned()],
        value: Some("Theme".to_owned()),
    };
    env.fixture
        .registry
        .values
        .lock()
        .unwrap()
        .insert(key.clone(), ProviderValue::Text("dark".to_owned()));
    let target = TargetSpec {
        path: TargetPath::Provider(key.clone()),
        action: TargetAction::Delete,
        expect: Expect::Unchecked,
        size_hint: None,
    };
    let mut tx = begin(&env.ctx, request("registry.remove"));
    let preserved = tx.preserve(&[target]).unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::Value);
    tx.apply(TargetIndex(0), Mutation::ProviderRemove).unwrap();
    assert!(env.fixture.registry.values.lock().unwrap().is_empty());
    tx.rollback(RollbackReason::Cancelled).unwrap();
    assert_eq!(
        env.fixture.registry.values.lock().unwrap().get(&key),
        Some(&ProviderValue::Text("dark".to_owned()))
    );
}

pub(super) fn theme_key(name: &str) -> ProviderKey {
    ProviderKey {
        scheme: ProviderScheme("registry".to_owned()),
        segments: vec!["HKCU".to_owned(), "Software".to_owned()],
        value: Some(name.to_owned()),
    }
}

pub(super) fn provider_target(
    key: ProviderKey,
    action: TargetAction,
    expect: Expect,
) -> TargetSpec {
    TargetSpec {
        path: TargetPath::Provider(key),
        action,
        expect,
        size_hint: None,
    }
}

#[test]
pub(super) fn provider_copy_creates_the_destination_and_rollback_removes_it() {
    let env = Env::new();
    let dark = ProviderValue::Text("dark".to_owned());
    env.fixture
        .registry
        .values
        .lock()
        .unwrap()
        .insert(theme_key("Theme"), dark.clone());
    let target = provider_target(theme_key("Copy"), TargetAction::Create, Expect::Absent);
    let mut tx = begin(&env.ctx, request("registry.copy"));
    tx.preserve(&[target]).unwrap();
    tx.apply(TargetIndex(0), Mutation::ProviderCopy(theme_key("Theme")))
        .unwrap();
    assert_eq!(
        env.fixture
            .registry
            .values
            .lock()
            .unwrap()
            .get(&theme_key("Copy")),
        Some(&dark)
    );
    tx.rollback(RollbackReason::Cancelled).unwrap();
    let values = env.fixture.registry.values.lock().unwrap();
    assert_eq!(values.get(&theme_key("Copy")), None);
    assert_eq!(values.get(&theme_key("Theme")), Some(&dark));
}

#[test]
pub(super) fn provider_copy_is_accepted_only_for_a_created_target() {
    let env = Env::new();
    env.fixture
        .registry
        .values
        .lock()
        .unwrap()
        .insert(theme_key("Theme"), ProviderValue::Text("dark".to_owned()));
    let target = provider_target(theme_key("Copy"), TargetAction::Modify, Expect::Unchecked);
    let mut tx = begin(&env.ctx, request("registry.copy"));
    tx.preserve(&[target]).unwrap();
    let error = tx
        .apply(TargetIndex(0), Mutation::ProviderCopy(theme_key("Theme")))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::StageFailed);
}

#[test]
pub(super) fn an_existing_provider_target_cannot_be_declared_as_created() {
    let env = Env::new();
    env.fixture
        .registry
        .values
        .lock()
        .unwrap()
        .insert(theme_key("Copy"), ProviderValue::Text("old".to_owned()));
    let target = provider_target(theme_key("Copy"), TargetAction::Create, Expect::Absent);
    let mut tx = begin(&env.ctx, request("registry.copy"));
    let error = tx.preserve(&[target]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Exists);
}

#[test]
pub(super) fn a_missing_provider_target_cannot_be_declared_as_deleted() {
    let env = Env::new();
    let target = provider_target(theme_key("Gone"), TargetAction::Delete, Expect::Unchecked);
    let mut tx = begin(&env.ctx, request("registry.remove"));
    let error = tx.preserve(&[target]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
}

#[test]
pub(super) fn provider_restore_hands_the_snapshot_to_the_provider() {
    let env = Env::new();
    let old = ProviderValue::Text("old".to_owned());
    env.fixture
        .registry
        .values
        .lock()
        .unwrap()
        .insert(theme_key("Theme"), ProviderValue::Text("new".to_owned()));
    let snapshot = ProviderSnapshot {
        key: theme_key("Theme"),
        existed: true,
        value: Some(old.clone()),
        subtree: Some(b"subtree".to_vec()),
    };
    let target = provider_target(theme_key("Theme"), TargetAction::Modify, Expect::Unchecked);
    let mut tx = begin(&env.ctx, request("registry.undo"));
    tx.preserve(&[target]).unwrap();
    tx.apply(TargetIndex(0), Mutation::ProviderRestore(snapshot.clone()))
        .unwrap();
    assert_eq!(
        env.fixture.registry.restored.lock().unwrap().first(),
        Some(&snapshot)
    );
    assert_eq!(
        env.fixture
            .registry
            .values
            .lock()
            .unwrap()
            .get(&theme_key("Theme")),
        Some(&old)
    );
}

#[test]
pub(super) fn file_mutation_on_a_provider_target_is_a_protocol_violation() {
    let env = Env::new();
    let key = ProviderKey {
        scheme: ProviderScheme("registry".to_owned()),
        segments: vec!["HKCU".to_owned()],
        value: Some("Theme".to_owned()),
    };
    let target = TargetSpec {
        path: TargetPath::Provider(key),
        action: TargetAction::Modify,
        expect: Expect::Unchecked,
        size_hint: None,
    };
    let mut tx = begin(&env.ctx, request("registry.set"));
    tx.preserve(&[target]).unwrap();
    let error = tx
        .apply(TargetIndex(0), Mutation::WriteBytes(Vec::new()))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::StageFailed);
}

#[test]
pub(super) fn symbolic_link_is_created_and_recorded() {
    let env = Env::new();
    let link = env.fixture.fs.path("vol-a/link");
    let mut tx = begin(&env.ctx, request("link"));
    tx.preserve(&[spec(&link, TargetAction::Link)]).unwrap();
    tx.apply(
        TargetIndex(0),
        Mutation::CreateLink {
            target: std::path::PathBuf::from("a.txt"),
            kind: nurt_contracts::fs::LinkKind::SymlinkFile,
        },
    )
    .unwrap();
    let handle = tx.commit().unwrap();
    assert_eq!(handle.targets[0].mode, PreserveMode::Created);
    assert_eq!(
        std::fs::read_link(link.as_path()).unwrap(),
        std::path::PathBuf::from("a.txt")
    );
}

#[test]
pub(super) fn staged_content_is_switched_in_by_commit_staged() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    let mut handle = tx.stage(TargetIndex(0)).unwrap();
    std::io::Write::write_all(&mut handle, b"streamed").unwrap();
    drop(handle);
    let applied = tx.apply(TargetIndex(0), Mutation::CommitStaged).unwrap();
    assert_eq!(applied.after.hash, Some(manifest::hash_bytes(b"streamed")));
    let source = env.file("vol-a/source.txt", b"copied");
    let target = env.fixture.fs.path("vol-a/copy.txt");
    tx.commit().unwrap();
    assert_eq!(env.read(&a), b"streamed");
    let mut tx = begin(&env.ctx, request("copy"));
    tx.preserve(&[spec(&target, TargetAction::Create)]).unwrap();
    let applied = tx
        .apply(
            TargetIndex(0),
            Mutation::CopyFrom {
                source,
                clone: CloneMode::Auto,
            },
        )
        .unwrap();
    assert_eq!(applied.after.hash, Some(manifest::hash_bytes(b"copied")));
    tx.apply(
        TargetIndex(0),
        Mutation::WriteAt {
            offset: 0,
            bytes: Vec::new(),
        },
    )
    .unwrap_err();
}

#[test]
pub(super) fn protocol_steps_happen_in_order() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    env.fixture.fs.clear_log();
    env.overwrite(&a, b"A");
    let log = env.fixture.fs.log();
    let steps = [
        position(&log, |e| e.starts_with("rename ") && e.ends_with("/seq")),
        position(&log, |e| {
            e.starts_with("create_new ") && e.ends_with("pending/000000000001")
        }),
        position(&log, |e| {
            e.starts_with("create_new ") && e.ends_with(".tmp/op.json")
        }),
        position(&log, |e| {
            e.starts_with("sync_file ") && e.ends_with(".tmp/op.json")
        }),
        position(&log, |e| {
            e.starts_with("rename ") && e.ends_with("ops/000000000001")
        }),
        position(&log, |e| e.starts_with("sync_dir ") && e.ends_with("/ops")),
        position(&log, |e| e.starts_with("exchange ")),
        position(&log, |e| e.starts_with("rename ") && e.ends_with("/STATE")),
        position(&log, |e| e.ends_with("ops.jsonl")),
        position(&log, |e| {
            e.starts_with("remove_file ") && e.ends_with("pending/000000000001")
        }),
    ];
    assert!(
        steps.windows(2).all(|pair| pair[0] < pair[1]),
        "{steps:?} {log:#?}"
    );
}

#[test]
pub(super) fn no_target_changes_outside_a_prepared_entry() {
    let env = Env::audited();
    let a = env.file("vol-a/a.txt", b"a");
    let gone = env.file("vol-a/gone.txt", b"gone");
    let created = env.fixture.fs.path("vol-a/new.txt");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[
        spec(&a, TargetAction::Modify),
        spec(&gone, TargetAction::Delete),
        spec(&created, TargetAction::Create),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    tx.apply(TargetIndex(1), Mutation::Remove).unwrap();
    tx.apply(TargetIndex(2), Mutation::WriteBytes(b"n".to_vec()))
        .unwrap();
    tx.commit().unwrap();
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"B".to_vec()))
        .unwrap();
    tx.rollback(RollbackReason::TargetFailed).unwrap();
    assert_eq!(env.read(&a), b"A");
}

/// A rolled back change of a file that did not exist is undone on a volume
/// without the log: the created file is removed, so the rollback does not
/// fail with `E_ROLLBACK_FAILED`.
#[test]
pub(super) fn rollback_removes_a_created_file_on_a_volume_without_the_trash() {
    let env = Env::new();
    *env.fixture.admission.eligibility.lock().unwrap() =
        Eligibility::Inactive(InactiveReason::MemoryVolume);
    let created = env.fixture.fs.path("vol-a/new.json");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&created, TargetAction::Create)])
        .unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"{bad".to_vec()))
        .unwrap();
    assert!(env.fixture.exists(&created));
    let report = tx.rollback(RollbackReason::ValidateFailed).unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(!env.fixture.exists(&created));
}

#[test]
pub(super) fn inactive_volumes_map_to_irreversible_reasons() {
    let table = [
        (InactiveReason::ServiceDown, Irreversible::TrashInactive),
        (InactiveReason::BelowReserve, Irreversible::NoSpaceForCopy),
        (InactiveReason::Disabled, Irreversible::TrashInactive),
    ];
    for (reason, expected) in table {
        assert_eq!(reason.irreversible(), expected, "{reason:?}");
        let env = Env::new();
        *env.fixture.admission.eligibility.lock().unwrap() = Eligibility::Inactive(reason);
        let a = env.file("vol-a/a.txt", b"a");
        let handle = env.overwrite(&a, b"A");
        assert_eq!(handle.targets[0].irreversible, Some(expected));
        assert_eq!(env.read(&a), b"A");
    }
}

/// Checks that a class of volume without trash keeps the content in the cascade.
#[test]
pub(super) fn a_class_of_volume_without_trash_keeps_the_content_in_the_cascade() {
    // A class of volume that holds no trash and that no other volume
    // serves is not a failure: the previous content goes to a directory of
    // the cascade of preservation paths and the entry names it.
    let classes = [
        (InactiveReason::NetworkVolume, Irreversible::NetworkVolume),
        (
            InactiveReason::RemovableVolume,
            Irreversible::RemovableVolume,
        ),
        (InactiveReason::MemoryVolume, Irreversible::TrashInactive),
        (InactiveReason::NoAnchor, Irreversible::TrashInactive),
        (InactiveReason::NotDurable, Irreversible::TrashInactive),
    ];
    for (reason, expected) in classes {
        assert_eq!(reason.irreversible(), expected, "{reason:?}");
        let env = Env::new();
        env.decline_volume(1, reason);
        let a = env.file("vol-b/a.txt", b"a");
        let handle = env.overwrite(&a, b"A");
        assert_eq!(handle.targets[0].irreversible, None, "{reason:?}");
        assert_eq!(handle.targets[0].mode, PreserveMode::Copy, "{reason:?}");
        assert!(handle.irreversible.is_empty(), "{reason:?}: {handle:?}");
        assert!(
            handle
                .notable
                .iter()
                .any(|note| matches!(note, LogNotable::PreviousContentRelocated { .. })),
            "{reason:?}: {handle:?}"
        );
        assert_eq!(env.read(&a), b"A");
    }
}

#[test]
pub(super) fn a_service_that_is_down_and_a_skipped_admission_report_the_reason() {
    let env = Env::new();
    *env.fixture.admission.liveness.lock().unwrap() = ServiceLiveness::Down;
    let a = env.file("vol-a/a.txt", b"a");
    assert_eq!(
        env.overwrite(&a, b"A").targets[0].irreversible,
        Some(Irreversible::TrashInactive)
    );
    for reason in [Irreversible::TrashInactive, Irreversible::NetworkVolume] {
        let env = Env::new();
        *env.fixture.admission.decision.lock().unwrap() = AdmissionDecision::Skip { reason };
        let a = env.file("vol-a/a.txt", b"a");
        let handle = env.overwrite(&a, b"A");
        assert_eq!(handle.targets[0].irreversible, Some(reason));
        let alert = handle.irreversible[0].detail.as_deref().unwrap();
        assert!(alert.contains("without any possibility of undo"), "{alert}");
        assert!(alert.contains("not a failure of the trash"), "{alert}");
    }
}

/// A refusal for lack of space is overcome by the cascade of preservation
/// paths: the previous content goes to another volume and the entry names
/// it.
#[test]
pub(super) fn a_refusal_for_lack_of_space_is_overcome_by_another_volume() {
    let env = Env::new();
    *env.fixture.admission.decision.lock().unwrap() = AdmissionDecision::Skip {
        reason: Irreversible::NoSpaceForCopy,
    };
    let a = env.file("vol-a/a.txt", b"a");
    let handle = env.overwrite(&a, b"A");
    assert_eq!(handle.targets[0].irreversible, None);
    assert_eq!(handle.targets[0].mode, PreserveMode::Copy);
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert!(matches!(
        handle.notable.as_slice(),
        [LogNotable::PreviousContentRelocated {
            site: RescueSite::OtherVolume,
            ..
        }]
    ));
    assert_eq!(env.read(&a), b"A");
}

/// Checks that oversized operation is not preserved and reports the limit.
#[test]
pub(super) fn oversized_operation_is_not_preserved_and_reports_the_limit() {
    let env = Env::new();
    env.fixture.limits.0.lock().unwrap().max_op_size.value =
        ByteLimit::Bytes(SizeSetting::from_bytes(1));
    *env.fixture.admission.decision.lock().unwrap() = AdmissionDecision::Skip {
        reason: Irreversible::TooLargeForTrash,
    };
    let a = env.file("vol-a/a.txt", b"abc");
    let handle = env.overwrite(&a, b"A");
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TooLargeForTrash)
    );
    assert_eq!(
        handle.notable,
        vec![LogNotable::TrashOversize { size: 3, limit: 1 }]
    );
    let request = &env.fixture.admission.requests.lock().unwrap()[0];
    assert_eq!(request.op_size_limit, Some(1));
    assert_eq!(request.extra, 3);
}

/// Checks that log space and lock failures never fail the operation.
#[test]
pub(super) fn log_space_and_lock_failures_never_fail_the_operation() {
    let env = Env::new();
    env.fixture
        .fs
        .fail_always("create_new", "pending", FsErrorKind::NoSpace);
    let a = env.file("vol-a/a.txt", b"a");
    let handle = env.overwrite(&a, b"A");
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashError)
    );
    assert_eq!(env.read(&a), b"A");
    env.fixture.fs.clear_faults();

    let env = Env::new();
    let held = env.ctx.lock_account().unwrap();
    let a = env.file("vol-a/a.txt", b"a");
    let handle = env.overwrite(&a, b"A");
    drop(held);
    assert_eq!(handle.op, None);
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashError)
    );
    assert_eq!(env.read(&a), b"A");

    let env = Env::new();
    env.ctx
        .startup
        .set(Err(Error::new(ErrorCode::Io, "recovery failed")))
        .unwrap();
    let a = env.file("vol-a/a.txt", b"a");
    let handle = env.overwrite(&a, b"A");
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashError)
    );

    let env = Env::new();
    let version = env.layout(0).version().unwrap();
    env.fixture.write(&version, b"nurt-trash 9\n");
    let a = env.file("vol-a/a.txt", b"a");
    assert_eq!(
        env.overwrite(&a, b"A").targets[0].irreversible,
        Some(Irreversible::TrashError)
    );
}

#[test]
pub(super) fn results_carry_no_expiry() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let mut tx = begin(&env.ctx, request("write"));
    let preserved = tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    let handle = tx.commit().unwrap();
    let text = format!(
        "{}{}",
        serde_json::to_string(&handle).unwrap(),
        serde_json::to_string(&preserved).unwrap()
    );
    for word in ["expires", "deadline", "after_seconds", "after_ops"] {
        assert!(!text.contains(word), "{word} in {text}");
    }
    assert!(env.manifest(0, 1).expires.is_some());
}

#[test]
pub(super) fn marker_exists_from_before_the_entry_until_after_the_terminal_state() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    assert_eq!(env.pending(0), vec![OpId(1)]);
    tx.commit().unwrap();
    assert!(env.pending(0).is_empty());
    let log = env.fixture.fs.log();
    let marker = position(&log, |e| {
        e.starts_with("create_new ") && e.contains("pending/")
    });
    let entry = position(&log, |e| {
        e.starts_with("create_dir ") && e.ends_with("ops/000000000001.tmp")
    });
    assert!(marker < entry);
    let removed = position(&log, |e| {
        e.starts_with("remove_file ") && e.contains("pending/")
    });
    let indexed = position(&log, |e| e.ends_with("ops.jsonl"));
    assert!(indexed < removed);
}

pub(super) fn scenario(env: &Env) -> std::result::Result<OpHandle, Error> {
    let a = env.fixture.fs.path("vol-a/a.txt");
    let gone = env.fixture.fs.path("vol-a/gone.txt");
    env.fixture.write(&a, b"old");
    env.fixture.write(&gone, b"gone");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[
        spec(&a, TargetAction::Modify),
        spec(&gone, TargetAction::Delete),
    ])?;
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"new".to_vec()))?;
    tx.apply(TargetIndex(1), Mutation::Remove)?;
    tx.commit()
}

pub(super) const PROTOCOL_POINTS: [FailPoint; 22] = [
    FailPoint::SeqBefore,
    FailPoint::SeqWritten,
    FailPoint::PlanDecided,
    FailPoint::ManifestWritten,
    FailPoint::ManifestSynced,
    FailPoint::PreparedRenamed,
    FailPoint::PreparedDurable,
    FailPoint::PreserveBefore,
    FailPoint::PreserveMoved,
    FailPoint::PreserveDurable,
    FailPoint::StageWritten,
    FailPoint::StageSynced,
    FailPoint::ApplySwitched,
    FailPoint::ApplyDone,
    FailPoint::CommitWritten,
    FailPoint::CommitRenamed,
    FailPoint::CommitDurable,
    FailPoint::RollbackStarted,
    FailPoint::RollbackRestored,
    FailPoint::SeqBefore,
    FailPoint::SeqBefore,
    FailPoint::SeqBefore,
];

#[test]
pub(super) fn every_injected_error_ends_rolled_back_or_irreversible() {
    let kinds = [
        FsErrorKind::Io,
        FsErrorKind::PermissionDenied,
        FsErrorKind::CrossDevice,
        FsErrorKind::InUse,
        FsErrorKind::Stale,
        FsErrorKind::Unsupported,
        FsErrorKind::NoSpace,
    ];
    for point in &PROTOCOL_POINTS[..19] {
        for kind in kinds {
            let mut env = Env::new();
            env.ctx.settings.overwrite = OverwriteStrategy::CloneOrCopy;
            env.ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan::at(
                0,
                FailRule {
                    point: *point,
                    n: None,
                    occurrence: 0,
                    action: FailAction::Error(kind),
                },
            )));
            let a = env.fixture.fs.path("vol-a/a.txt");
            let gone = env.fixture.fs.path("vol-a/gone.txt");
            match scenario(&env) {
                Ok(handle) => {
                    assert_eq!(env.read(&a), b"new", "{point:?} {kind:?}");
                    assert!(!env.fixture.exists(&gone));
                    for target in &handle.targets {
                        assert!(
                            target.mode.is_preserved() || target.irreversible.is_some(),
                            "silent loss at {point:?} {kind:?}"
                        );
                    }
                }
                Err(error) => {
                    assert_ne!(error.code(), ErrorCode::Internal);
                    assert_eq!(env.read(&a), b"old", "{point:?} {kind:?}");
                    assert_eq!(env.read(&gone), b"gone");
                    assert_ne!(
                        (error.code(), *point),
                        (ErrorCode::NoSpace, FailPoint::ManifestWritten)
                    );
                }
            }
        }
    }
}

#[test]
pub(super) fn injected_errors_during_rollback_still_restore_targets() {
    let mut env = Env::new();
    let rules = [
        FailPoint::StageWritten,
        FailPoint::RollbackStarted,
        FailPoint::RollbackRestored,
    ];
    env.ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan {
        seed: 0,
        rules: rules
            .iter()
            .map(|point| FailRule {
                point: *point,
                n: None,
                occurrence: 0,
                action: FailAction::Error(FsErrorKind::Io),
            })
            .collect(),
        random: nurt_fs::failpoint::RandomFaults::default(),
    }));
    let a = env.fixture.fs.path("vol-a/a.txt");
    assert!(scenario(&env).is_err());
    assert_eq!(env.read(&a), b"old");
}

#[test]
pub(super) fn injected_crash_stops_without_cleanup() {
    let mut env = Env::new();
    env.ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan::at(
        0,
        FailRule {
            point: FailPoint::StageSynced,
            n: None,
            occurrence: 0,
            action: FailAction::Crash,
        },
    )));
    let error = scenario(&env).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Internal);
    assert_eq!(env.state(0, 1).state, EntryState::Prepared);
    assert_eq!(env.pending(0), vec![OpId(1)]);
    assert!(
        env.fixture
            .exists(&env.fixture.fs.path("vol-a/.nurt-tmp-1-0"))
    );
}

#[test]
pub(super) fn every_protocol_point_is_reached() {
    let mut hit = BTreeSet::new();
    for stage_error in [false, true] {
        let mut env = Env::new();
        env.fixture
            .fs
            .configure(0, |volume| volume.features.exchange = !stage_error);
        env.ctx.settings.overwrite = if stage_error {
            OverwriteStrategy::CloneOrCopy
        } else {
            OverwriteStrategy::Exchange
        };
        let plan = if stage_error {
            FailPlan::at(
                0,
                FailRule {
                    point: FailPoint::ApplySwitched,
                    n: Some(1),
                    occurrence: 0,
                    action: FailAction::Error(FsErrorKind::Io),
                },
            )
        } else {
            FailPlan::observe(0)
        };
        let failpoints = Arc::new(SeededFailpoints::new(plan));
        env.ctx.failpoints = failpoints.clone();
        scenario(&env).ok();
        hit.extend(failpoints.record().hits.iter().map(|record| record.point));
    }
    for point in &PROTOCOL_POINTS[..19] {
        assert!(hit.contains(point), "{point:?} not reached");
    }
}

/// Checks that linked entry records its sources and runs the update before releasing.
#[test]
pub(super) fn linked_entry_records_its_sources_and_runs_the_update_before_releasing() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let updated = Arc::new(std::sync::Mutex::new(None));
    let seen = updated.clone();
    let link = Link {
        undo_of: vec![OpId(7)],
        redo_of: None,
        scope: Some(UndoScope::Op),
        items: vec![ItemRef {
            op: OpId(7),
            index: TargetIndex(0),
            path: TargetPath::Fs(a.clone()),
        }],
        recorded: Vec::new(),
        after_commit: Some(Box::new(move |ctx: &LogCtx, op| {
            let layout = TrashLayout::new(ctx.logs.active()[0].clone());
            let pending = layout::pending_entries(ctx.fs.as_ref(), &layout).unwrap();
            *seen.lock().unwrap() = Some((op, pending));
            Ok(())
        })),
    };
    let mut tx = begin_linked(&env.ctx, request("undo"), link);
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"b".to_vec()))
        .unwrap();
    Box::new(tx).commit().unwrap();
    assert_eq!(*updated.lock().unwrap(), Some((OpId(1), vec![OpId(1)])));
    let manifest = env.manifest(0, 1);
    assert_eq!(manifest.undo_of, vec![OpId(7)]);
    assert_eq!(manifest.scope, Some(UndoScope::Op));
    assert!(env.pending(0).is_empty());
    let debug = format!(
        "{:?}",
        begin_linked(&env.ctx, request("redo"), Link::default())
    );
    assert!(debug.starts_with("Tx"));
}

/// Checks that log store begins transactions.
#[test]
pub(super) fn log_store_begins_transactions() {
    use nurt_contracts::log::LogStore as _;

    let fixture = Fixture::new();
    let log = fixture.log();
    let a = fixture.fs.path("vol-a/a.txt");
    fixture.write(&a, b"a");
    let mut tx = log.begin(request("write"));
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    assert_eq!(tx.commit().unwrap().op, Some(OpId(1)));
    assert_eq!(
        log.space(None).unwrap_err().code,
        ErrorCode::ServiceNotRunning
    );
}

/// Position of the last rename that replaces the state file of an entry.
pub(super) fn last_state_rename(log: &[String]) -> usize {
    log.iter()
        .rposition(|entry| entry.starts_with("rename ") && entry.ends_with("/STATE"))
        .unwrap_or_else(|| panic!("no state rename in {log:#?}"))
}

/// Asserts that every change logged before the last state rename is
/// durable when that rename is made, and every change of the log at its
/// end.
pub(super) fn assert_durable_before_state(label: &str, log: &[String]) {
    let early = unflushed(log, last_state_rename(log));
    assert!(early.is_empty(), "{label}: {early:#?}\n{log:#?}");
    let late = unflushed(log, log.len());
    assert!(late.is_empty(), "{label}: {late:#?}\n{log:#?}");
}

pub(super) fn rename_over(from: &AbsPath, to: &AbsPath) -> TargetSpec {
    spec(
        from,
        TargetAction::Rename {
            to: to.clone(),
            replace: true,
        },
    )
}

#[test]
pub(super) fn every_change_is_durable_before_the_committed_state() {
    let overwrites = [
        ("exchange", OverwriteStrategy::Exchange, true, false),
        ("hard link", OverwriteStrategy::Exchange, false, false),
        ("clone", OverwriteStrategy::CloneOrCopy, true, true),
        ("copy", OverwriteStrategy::CloneOrCopy, true, false),
    ];
    for (label, strategy, exchange, reflink) in overwrites {
        let mut env = Env::new();
        env.ctx.settings.overwrite = strategy;
        env.fixture.fs.configure(0, |volume| {
            volume.features.exchange = exchange;
            volume.features.reflink = reflink;
        });
        let path = env.file("vol-a/a.txt", b"old");
        let handle = env.overwrite(&path, b"new");
        assert!(handle.irreversible.is_empty(), "{label}: {handle:?}");
        assert_durable_before_state(label, &env.fixture.fs.log());
    }
    let env = Env::new();
    let gone = env.file("vol-a/gone.txt", b"gone");
    let tree = env.fixture.fs.path("vol-a/tree");
    std::fs::create_dir_all(tree.as_path().join("sub")).unwrap();
    std::fs::write(tree.as_path().join("sub/x"), b"x").unwrap();
    let from = env.file("vol-a/from.txt", b"from");
    let to = env.file("vol-a/to.txt", b"to");
    let made = env.fixture.fs.path("vol-a/made");
    let log = env.file("vol-a/log.txt", b"line\n");
    let meta = env.file("vol-a/meta.txt", b"m");
    let mut tx = begin(&env.ctx, request("bulk"));
    tx.preserve(&[
        spec(&gone, TargetAction::Delete),
        spec(&tree, TargetAction::Delete),
        rename_over(&from, &to),
        spec(&made, TargetAction::Create),
        spec(&log, TargetAction::Append),
        spec(&meta, TargetAction::Attributes),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    tx.apply(TargetIndex(1), Mutation::Remove).unwrap();
    tx.apply(TargetIndex(2), Mutation::Rename).unwrap();
    tx.apply(TargetIndex(3), Mutation::CreateDir { mode: 0o755 })
        .unwrap();
    tx.apply(TargetIndex(4), Mutation::AppendBytes(b"more\n".to_vec()))
        .unwrap();
    let change = MetaChange {
        mode: Some(0o600),
        ..MetaChange::default()
    };
    tx.apply(TargetIndex(5), Mutation::SetMeta(change)).unwrap();
    let handle = tx.commit().unwrap();
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert_durable_before_state("bulk", &env.fixture.fs.log());
}

#[test]
pub(super) fn overwrite_flushes_by_strategy() {
    for (strategy, expected) in [
        (OverwriteStrategy::Exchange, 19),
        (OverwriteStrategy::CloneOrCopy, 21),
    ] {
        let mut env = Env::new();
        env.ctx.settings.overwrite = strategy;
        let path = env.file("vol-a/a.txt", b"old");
        env.overwrite(&path, b"first");
        env.fixture.fs.clear_log();
        env.overwrite(&path, b"second");
        let log = env.fixture.fs.log();
        let flushes = log
            .iter()
            .filter(|entry| entry.starts_with("sync_"))
            .count();
        assert_eq!(flushes, expected, "{strategy:?}: {log:#?}");
    }
}

#[test]
pub(super) fn restored_targets_are_durable_before_the_rollback_ends() {
    let env = Env::new();
    let created = env.fixture.fs.path("vol-a/new.txt");
    let meta = env.file("vol-a/meta.txt", b"m");
    let gone = env.file("vol-a/gone.txt", b"gone");
    let changed = env.file("vol-a/a.txt", b"a");
    let from = env.file("vol-a/from.txt", b"from");
    let to = env.file("vol-a/to.txt", b"to");
    let mut tx = begin(&env.ctx, request("mixed"));
    tx.preserve(&[
        spec(&created, TargetAction::Create),
        spec(&meta, TargetAction::Attributes),
        spec(&gone, TargetAction::Delete),
        spec(&changed, TargetAction::Modify),
        rename_over(&from, &to),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"c".to_vec()))
        .unwrap();
    let change = MetaChange {
        mode: Some(0o600),
        ..MetaChange::default()
    };
    tx.apply(TargetIndex(1), Mutation::SetMeta(change)).unwrap();
    tx.apply(TargetIndex(2), Mutation::Remove).unwrap();
    tx.apply(TargetIndex(3), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    tx.apply(TargetIndex(4), Mutation::Rename).unwrap();
    env.fixture.fs.clear_log();
    let report = tx.rollback(RollbackReason::Cancelled).unwrap();
    assert!(report.failed.is_empty(), "{report:?}");
    assert!(!env.fixture.exists(&created));
    assert_eq!(env.read(&gone), b"gone");
    assert_eq!(env.read(&changed), b"a");
    assert_eq!(env.read(&from), b"from");
    assert_eq!(env.read(&to), b"to");
    assert_eq!(
        env.state(0, 1),
        StateRecord::undone(UndoneCause::RolledBack)
    );
    assert_durable_before_state("rollback", &env.fixture.fs.log());
}

#[test]
pub(super) fn recovery_recreates_a_lost_lock_directory() {
    let env = Env::new();
    let layout = env.layout(0);
    let marker = layout.pending(OpId(1)).unwrap();
    std::fs::create_dir_all(marker.as_path().parent().unwrap()).unwrap();
    env.fixture.write(&marker, b"");
    assert!(!env.fixture.exists(&layout.lock_dir().unwrap()));
    let report = crate::recovery::recover(&env.ctx).unwrap();
    assert!(report.rolled_back.is_empty(), "{report:?}");
    assert!(env.pending(0).is_empty());
    assert!(env.fixture.exists(&layout.lock_dir().unwrap()));
}

#[test]
pub(super) fn recovery_after_a_crash_before_commit_is_durable_and_idempotent() {
    let mut env = Env::new();
    env.ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan::at(
        0,
        FailRule {
            point: FailPoint::ApplyDone,
            n: None,
            occurrence: 0,
            action: FailAction::Crash,
        },
    )));
    let path = env.file("vol-a/a.txt", b"old");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&path, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"new".to_vec()))
        .unwrap();
    let error = tx.commit().unwrap_err();
    assert_eq!(error.code(), ErrorCode::Internal);
    assert_eq!(error.problem.as_deref(), Some("injected_crash"));
    env.ctx.failpoints = Arc::new(NoFailpoints);
    env.fixture.fs.clear_log();
    let report = crate::recovery::recover(&env.ctx).unwrap();
    assert_eq!(report.rolled_back, vec![OpId(1)]);
    assert_eq!(env.read(&path), b"old");
    let log = env.fixture.fs.log();
    let lacking = unflushed(&log, log.len());
    assert!(lacking.is_empty(), "{lacking:#?}\n{log:#?}");
    env.fixture.fs.clear_log();
    let again = crate::recovery::recover(&env.ctx).unwrap();
    assert!(again.rolled_back.is_empty(), "{again:?}");
    assert_eq!(env.read(&path), b"old");
    let log = env.fixture.fs.log();
    assert!(
        log.iter()
            .all(|entry| !entry.starts_with("rename ") && !entry.starts_with("remove")),
        "{log:#?}"
    );
}

#[test]
pub(super) fn crash_after_a_rename_over_a_destination_restores_both_names() {
    let mut env = Env::new();
    env.ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan::at(
        0,
        FailRule {
            point: FailPoint::ApplySwitched,
            n: None,
            occurrence: 0,
            action: FailAction::Crash,
        },
    )));
    let from = env.file("vol-a/from.txt", b"from");
    let to = env.file("vol-a/to.txt", b"to");
    let mut tx = begin(&env.ctx, request("move"));
    tx.preserve(&[rename_over(&from, &to)]).unwrap();
    let replaced = env.manifest(0, 1).targets[0].replaced.clone();
    assert!(replaced.is_some_and(|before| before.blob.is_some()));
    let error = tx.apply(TargetIndex(0), Mutation::Rename).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Internal);
    drop(tx);
    env.ctx.failpoints = Arc::new(NoFailpoints);
    let report = crate::recovery::recover(&env.ctx).unwrap();
    assert_eq!(report.rolled_back, vec![OpId(1)]);
    assert_eq!(env.read(&from), b"from");
    assert_eq!(env.read(&to), b"to");
}

/// Checks that lost race for a number takes a new number instead of giving up the log.
#[test]
pub(super) fn lost_race_for_a_number_takes_a_new_number_instead_of_giving_up_the_log() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"old");
    env.fixture
        .fs
        .fail("create_new", "pending", FsErrorKind::Exists);
    let handle = env.overwrite(&a, b"new");
    assert_eq!(handle.op, Some(OpId(2)));
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert_eq!(handle.targets[0].mode, PreserveMode::Exchange);
    assert_eq!(env.read(&env.blob(0, 2, 0, BlobRole::Previous)), b"old");
    assert_eq!(env.read(&a), b"new");
}

#[test]
pub(super) fn persistent_conflict_over_the_marker_gives_up_after_a_bounded_number_of_attempts() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"old");
    env.fixture
        .fs
        .fail_always("create_new", "pending", FsErrorKind::Exists);
    let handle = env.overwrite(&a, b"new");
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashError)
    );
    assert_eq!(env.read(&a), b"new");
}

/// Checks that two state directories sharing a trash never share a number.
#[test]
pub(super) fn two_state_directories_sharing_a_trash_never_share_a_number() {
    let env = Env::new();
    let other_state = env.fixture.fs.path("vol-a/state-other");
    std::fs::create_dir(other_state.as_path()).unwrap();
    let mut other = env.fixture.ctx();
    other.state = layout::StateLayout::new(other_state);
    let own = env.file("vol-a/own.txt", b"o");
    let foreign = env.file("vol-a/foreign.txt", b"f");
    let rounds = 12;
    let run = |ctx: &LogCtx, path: &AbsPath| -> Vec<OpHandle> {
        (0..rounds)
            .map(|round| {
                let mut tx = begin(ctx, request("write"));
                tx.preserve(&[spec(path, TargetAction::Modify)]).unwrap();
                tx.apply(
                    TargetIndex(0),
                    Mutation::WriteBytes(format!("{round}").into_bytes()),
                )
                .unwrap();
                tx.commit().unwrap()
            })
            .collect()
    };
    let (mine, theirs) = std::thread::scope(|scope| {
        let first = scope.spawn(|| run(&env.ctx, &own));
        let second = scope.spawn(|| run(&other, &foreign));
        (first.join().unwrap(), second.join().unwrap())
    });
    let mut ops = Vec::new();
    for handle in mine.iter().chain(&theirs) {
        assert!(handle.irreversible.is_empty(), "{handle:?}");
        ops.push(handle.op.unwrap());
    }
    let total = ops.len();
    ops.sort();
    ops.dedup();
    assert_eq!(ops.len(), total);
}

#[test]
pub(super) fn a_number_whose_entry_lock_another_process_holds_is_replaced() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"old");
    let first = env.overwrite(&a, b"one").op.unwrap();
    let taken = OpId(first.0 + 1);
    let held = env
        .ctx
        .fs
        .lock_exclusive(
            &env.layout(0).entry_lock(taken).unwrap(),
            std::time::Duration::ZERO,
        )
        .unwrap();
    let handle = env.overwrite(&a, b"two");
    drop(held);
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert_ne!(handle.op, Some(taken));
    assert_eq!(env.read(&a), b"two");
}

/// Checks that a number whose entry lock another process holds is replaced
/// as soon as the log names it: the holder uses it, and waiting for the lock
/// only let the holder take the next number too, so a second state directory
/// of a shared trash could lose every number in turn.
#[test]
pub(super) fn a_held_number_is_replaced_without_waiting_for_its_lock() {
    let mut env = Env::new();
    env.ctx.settings.lock_timeout = std::time::Duration::from_secs(60);
    let a = env.file("vol-a/a.txt", b"old");
    let first = env.overwrite(&a, b"one").op.unwrap();
    let taken = OpId(first.0 + 1);
    let held = env
        .ctx
        .fs
        .lock_exclusive(
            &env.layout(0).entry_lock(taken).unwrap(),
            std::time::Duration::ZERO,
        )
        .unwrap();
    let marker = env.layout(0).pending(taken).unwrap();
    let started = std::time::Instant::now();
    let handle = std::thread::scope(|scope| {
        // The holder names its number a moment after it takes the lock, as a
        // transaction does with its marker.
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::write(marker.as_path(), b"").unwrap();
        });
        env.overwrite(&a, b"two")
    });
    let waited = started.elapsed();
    drop(held);
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert_ne!(handle.op, Some(taken));
    assert!(
        waited < std::time::Duration::from_secs(30),
        "the operation waited {waited:?} for the lock of a taken number"
    );
}

/// Checks that the held lock of a number that the log does not name is
/// waited for, and the operation keeps its number: the holder does not use
/// the number, as another program that holds a new lock file on Windows for
/// a moment, and gives the lock up a moment later.
#[test]
pub(super) fn a_held_lock_of_a_number_the_log_does_not_name_is_waited_for() {
    let mut env = Env::new();
    env.ctx.settings.lock_timeout = std::time::Duration::from_secs(60);
    let a = env.file("vol-a/a.txt", b"old");
    let first = env.overwrite(&a, b"one").op.unwrap();
    let taken = OpId(first.0 + 1);
    let held = env
        .ctx
        .fs
        .lock_exclusive(
            &env.layout(0).entry_lock(taken).unwrap(),
            std::time::Duration::ZERO,
        )
        .unwrap();
    let handle = std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(held);
        });
        env.overwrite(&a, b"two")
    });
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert_eq!(handle.op, Some(taken));
    assert_eq!(env.read(&a), b"two");
}

/// Checks that failed move of a removed file into the trash keeps the file.
#[test]
pub(super) fn failed_move_of_a_removed_file_into_the_log_keeps_the_file() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"precious");
    env.fixture.fs.fail("rename", ".blob", FsErrorKind::Io);
    let mut tx = begin(&env.ctx, request("remove"));
    tx.preserve(&[spec(&a, TargetAction::Delete)]).unwrap();
    let error = tx.apply(TargetIndex(0), Mutation::Remove).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Io);
    assert_eq!(env.read(&a), b"precious");
    assert_eq!(
        env.state(0, 1),
        StateRecord::undone(UndoneCause::RolledBack)
    );
}

/// A volume that the log declined up front because of its class keeps
/// the removed content in a directory of the cascade of preservation paths.
#[test]
pub(super) fn removal_the_log_declined_up_front_is_kept_by_the_cascade() {
    let env = Env::new();
    env.decline_volume(1, InactiveReason::NoAnchor);
    let a = env.file("vol-b/a.txt", b"a");
    let mut tx = begin(&env.ctx, request("remove"));
    let preserved = tx.preserve(&[spec(&a, TargetAction::Delete)]).unwrap();
    assert_eq!(preserved[0].irreversible, None);
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    let handle = tx.commit().unwrap();
    assert!(!env.fixture.exists(&a));
    assert!(handle.irreversible.is_empty(), "{handle:?}");
}

/// A disabled log is a decision: the removal proceeds unpreserved.
#[test]
pub(super) fn removal_with_a_disabled_log_proceeds_unpreserved() {
    let env = Env::new();
    *env.fixture.admission.eligibility.lock().unwrap() =
        Eligibility::Inactive(InactiveReason::Disabled);
    let a = env.file("vol-a/a.txt", b"a");
    let mut tx = begin(&env.ctx, request("remove"));
    let preserved = tx.preserve(&[spec(&a, TargetAction::Delete)]).unwrap();
    assert_eq!(preserved[0].irreversible, Some(Irreversible::TrashInactive));
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    tx.commit().unwrap();
    assert!(!env.fixture.exists(&a));
}

#[test]
pub(super) fn failed_move_of_the_destination_keeps_it_and_rolls_back() {
    let env = Env::new();
    let from = env.file("vol-a/from.txt", b"from");
    let to = env.file("vol-a/to.txt", b"to");
    env.fixture.fs.fail("rename", ".blob", FsErrorKind::Io);
    let mut tx = begin(&env.ctx, request("move"));
    tx.preserve(&[rename_over(&from, &to)]).unwrap();
    let error = tx.apply(TargetIndex(0), Mutation::Rename).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Io);
    assert_eq!(env.read(&from), b"from");
    assert_eq!(env.read(&to), b"to");
    assert_eq!(
        env.state(0, 1),
        StateRecord::undone(UndoneCause::RolledBack)
    );

    let env = Env::new();
    *env.fixture.admission.eligibility.lock().unwrap() =
        Eligibility::Inactive(InactiveReason::NoAnchor);
    let from = env.file("vol-a/from.txt", b"from");
    let to = env.file("vol-a/to.txt", b"to");
    let mut tx = begin(&env.ctx, request("move"));
    let preserved = tx.preserve(&[rename_over(&from, &to)]).unwrap();
    assert_eq!(preserved[0].irreversible, Some(Irreversible::TrashInactive));
    tx.apply(TargetIndex(0), Mutation::Rename).unwrap();
    let handle = tx.commit().unwrap();
    assert_eq!(env.read(&to), b"from");
    let destination = to.to_string();
    assert!(
        handle
            .irreversible
            .iter()
            .any(|entry| entry.path.as_deref() == Some(destination.as_str())),
        "{handle:?}"
    );
}

#[test]
pub(super) fn the_report_names_the_operations_released_for_space() {
    let env = Env::new();
    *env.fixture.admission.decision.lock().unwrap() = AdmissionDecision::KeepAfterReclaim {
        released: vec![OpId(3), OpId(4)],
    };
    let a = env.file("vol-a/a.txt", b"abc");
    let handle = env.overwrite(&a, b"A");
    assert_eq!(handle.targets[0].irreversible, None);
    let marker = handle
        .irreversible
        .iter()
        .find(|entry| entry.reason == Irreversible::TrashEntriesExpired)
        .expect("marker of the released operations");
    assert_eq!(marker.count, Some(2));
    let detail = marker.detail.as_deref().unwrap();
    assert!(detail.contains("operations 4, 3 can no longer"), "{detail}");
    assert!(detail.contains("free space"), "{detail}");
}

#[test]
pub(super) fn the_marker_of_released_operations_names_a_few_and_counts_the_rest() {
    let ops: Vec<OpId> = (1..=15).map(OpId).collect();
    let entry = released_entry(&ops, ExpiryReason::Size);
    assert_eq!(entry.count, Some(15));
    let detail = entry.detail.unwrap();
    assert!(detail.contains("15, 14, 13"), "{detail}");
    assert!(detail.contains("and 3 older"), "{detail}");
    assert!(!detail.contains(", 3,"), "{detail}");
    assert!(detail.contains("size budget"), "{detail}");
}

/// Returns the forecast of the log for one change of `path` by `bytes` bytes that keeps the previous content.
pub(super) fn forecast_of(env: &Env, path: &AbsPath, bytes: u64) -> nurt_contracts::log::Forecast {
    crate::forecast::forecast(
        &env.ctx,
        &[nurt_contracts::log::ForecastTarget {
            path: path.clone(),
            bytes,
            keeps_previous: true,
        }],
    )
}

/// Checks that the forecast names an operation above the single operation limit.
#[test]
pub(super) fn the_forecast_names_an_operation_above_the_single_operation_limit() {
    let env = Env::new();
    env.fixture.limits.0.lock().unwrap().max_op_size.value =
        ByteLimit::Bytes(SizeSetting::from_bytes(10));
    let a = env.file("vol-a/a.txt", b"abc");
    let found = forecast_of(&env, &a, 11);
    assert_eq!(found.not_kept.len(), 1, "{found:?}");
    assert_eq!(found.not_kept[0].reason, Irreversible::TooLargeForTrash);
    assert_eq!(found.not_kept[0].count, Some(1));
    let detail = found.not_kept[0].detail.as_deref().unwrap();
    assert!(detail.contains("nurt-trash.max_op_size"), "{detail}");
    assert!(forecast_of(&env, &a, 10).is_clean());
}

/// Checks that the forecast ignores targets whose content is not kept for undo.
#[test]
pub(super) fn the_forecast_ignores_targets_whose_content_is_not_kept_for_undo() {
    let env = Env::new();
    env.fixture.limits.0.lock().unwrap().max_op_size.value =
        ByteLimit::Bytes(SizeSetting::from_bytes(1));
    let a = env.file("vol-a/a.txt", b"abc");
    let found = crate::forecast::forecast(
        &env.ctx,
        &[nurt_contracts::log::ForecastTarget {
            path: a,
            bytes: 99,
            keeps_previous: false,
        }],
    );
    assert!(found.is_clean());
}

#[test]
pub(super) fn the_forecast_names_a_stopped_service() {
    let env = Env::new();
    *env.fixture.admission.liveness.lock().unwrap() = ServiceLiveness::Down;
    let a = env.file("vol-a/a.txt", b"a");
    let found = forecast_of(&env, &a, 1);
    assert_eq!(found.not_kept[0].reason, Irreversible::TrashInactive);
    let detail = found.not_kept[0].detail.as_deref().unwrap();
    assert!(detail.contains("approve the change"), "{detail}");
}

/// A volume without a trash and without a fallback keeps the previous
/// content in a directory of the cascade, so nothing is forecast; a
/// log disabled by the configuration is a decision, not a forecast.
#[test]
pub(super) fn the_forecast_leaves_a_disabled_log_alone() {
    let env = Env::new();
    *env.fixture.admission.eligibility.lock().unwrap() =
        Eligibility::Inactive(InactiveReason::Disabled);
    let a = env.file("vol-a/a.txt", b"a");
    assert!(forecast_of(&env, &a, 1).is_clean());
}

#[test]
pub(super) fn the_forecast_names_a_volume_class_that_no_other_volume_serves() {
    for (reason, expected) in [
        (InactiveReason::NetworkVolume, Irreversible::NetworkVolume),
        (InactiveReason::MemoryVolume, Irreversible::TrashInactive),
        (InactiveReason::NoAnchor, Irreversible::TrashInactive),
    ] {
        let env = Env::new();
        *env.fixture.admission.eligibility.lock().unwrap() = Eligibility::Inactive(reason);
        let a = env.file("vol-a/a.txt", b"a");
        let found = forecast_of(&env, &a, 1);
        assert_eq!(found.not_kept.len(), 1, "{reason:?}: {found:?}");
        assert_eq!(found.not_kept[0].reason, expected, "{reason:?}");
    }
}

#[test]
pub(super) fn the_forecast_leaves_a_volume_below_its_reserve_to_the_cascade() {
    let env = Env::new();
    *env.fixture.admission.eligibility.lock().unwrap() =
        Eligibility::Inactive(InactiveReason::BelowReserve);
    let a = env.file("vol-a/a.txt", b"a");
    assert!(forecast_of(&env, &a, 1).is_clean());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
