// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::rescue_tests
// Responsibility:   Tests of the cascade of preservation paths and of the alert of content that could not be kept.
// Dependencies:     nurt_contracts, nurt_fs
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the cascade of preservation paths and of the alert of content
//! that could not be kept.
//!
//! The log of a volume is made unusable by failing the creation of its
//! markers (`create_new` below `<volume>/nurt.trash`), which is what a
//! full or failing volume does to the first write of an entry. The places of
//! the cascade are refused by failing `create_dir` below their
//! `.nurt-rescue` directories. Every scenario checks that the operation was
//! carried out, whatever the cascade did.

use std::sync::Arc;

use nurt_contracts::bound::{BoundDocument, BoundProgram};
use nurt_contracts::fs::{AbsPath, FsErrorKind};
use nurt_contracts::log::{
    BeginRequest, Expect, ExternalChange, ExternalChangeKind, LogNotable, LogStore,
    Mutation, OnConflict, OpHandle, OpKind, PreserveMode, PurgeRequest, PurgeSelector, RescueSite,
    RollbackReason, TargetAction, TargetIndex, TargetPath, TargetSpec, UndoRequest, UndoSelector,
};
use nurt_contracts::report::Irreversible;
use nurt_fs::failpoint::{
    FailAction, FailPlan, FailPoint, FailRule, NoFailpoints, SeededFailpoints,
};

use crate::layout;
use crate::manifest;
use crate::rescue::{RESCUE_DIR, RESULT_INLINE_MAX, Rescue};
use crate::store::LogCtx;
use crate::store::test_support::Fixture;
use crate::tx::begin;
use crate::undo::undo;

/// Builds the bound document of the test program.
fn program() -> BoundDocument {
    BoundDocument::new(
        "cat-1",
        "corr-1",
        BoundProgram {
            statements: Vec::new(),
        },
    )
}

/// Builds the begin request for the command.
fn request(command: &str) -> BeginRequest {
    BeginRequest {
        kind: OpKind::command(command),
        session: None,
        program: program(),
        corrections: Vec::new(),
        bulk: false,
        counts_as_step: true,
        preserve_budget: None,
    }
}

/// Builds the target specification for the path and the action.
fn spec(path: &AbsPath, action: TargetAction) -> TargetSpec {
    TargetSpec {
        path: TargetPath::Fs(path.clone()),
        action,
        expect: Expect::Unchecked,
        size_hint: None,
    }
}

/// Overwrites the file `path` with `bytes` in a transaction and returns the handle of the operation.
fn overwrite(ctx: &LogCtx, path: &AbsPath, bytes: &[u8]) -> OpHandle {
    let mut tx = begin(ctx, request("write"));
    tx.preserve(&[spec(path, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(bytes.to_vec()))
        .unwrap();
    tx.commit().unwrap()
}

/// Removes the file `path` in a transaction and returns the handle of the operation.
fn remove(ctx: &LogCtx, path: &AbsPath) -> OpHandle {
    let mut tx = begin(ctx, request("remove"));
    tx.preserve(&[spec(path, TargetAction::Delete)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    tx.commit().unwrap()
}

/// Undoes the operation `op`; a conflict is reported.
fn undo_op(ctx: &LogCtx, op: nurt_contracts::log::OpId) {
    undo(
        ctx,
        &UndoRequest {
            selector: UndoSelector::Op(op),
            on_conflict: OnConflict::Report,
            session: None,
            program: program(),
        },
    )
    .unwrap();
}

/// Fails the first write of an entry on volume `volume`, so that its log
/// cannot be used there.
fn break_log(fixture: &Fixture, volume: &str) {
    fixture.fs.fail_always(
        "create_new",
        &format!("{volume}/nurt.trash"),
        FsErrorKind::NoSpace,
    );
}

/// Refuses the rescue directory of a place.
fn refuse(fixture: &Fixture, place: &str) {
    fixture.fs.fail_always(
        "create_dir",
        &format!("{place}/{RESCUE_DIR}"),
        FsErrorKind::NoSpace,
    );
}

/// Makes the fixture refuse every rescue place.
fn refuse_every_place(fixture: &Fixture) {
    for place in ["vol-a", "vol-a/state", "vol-b"] {
        refuse(fixture, place);
    }
}

/// Extracts the site, the location and the content hex of the single relocation notice of `handle`.
fn relocated(handle: &OpHandle) -> (RescueSite, Option<String>, Option<String>) {
    let [
        LogNotable::PreviousContentRelocated {
            site,
            location,
            content_hex,
            ..
        },
    ] = handle.notable.as_slice()
    else {
        panic!("{:?}", handle.notable);
    };
    (*site, location.clone(), content_hex.clone())
}

/// Returns the alert text of the first irreversible entry of the operation.
fn alert(handle: &OpHandle) -> &str {
    handle.irreversible[0].detail.as_deref().unwrap()
}

/// Checks that a failing trash is overcome on the same volume and undo brings the content back.
#[test]
fn a_failing_trash_is_overcome_on_the_same_volume_and_undo_brings_the_content_back() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-b/b.txt");
    fixture.write(&file, b"old");
    break_log(&fixture, "vol-b");

    let handle = overwrite(&ctx, &file, b"new");

    assert_eq!(fixture.read(&file), b"new");
    assert_eq!(handle.targets[0].irreversible, None);
    assert_eq!(handle.targets[0].mode, PreserveMode::Copy);
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    let (site, location, content_hex) = relocated(&handle);
    assert_eq!(site, RescueSite::SameVolume);
    assert_eq!(content_hex, None);
    let kept = AbsPath::new(location.unwrap()).unwrap();
    assert_eq!(fixture.read(&kept), b"old");
    assert!(kept.as_path().starts_with(fixture.fs.path("vol-b")));

    // The entry lives in the log of the state directory volume and names
    // the kept file.
    let op = handle.op.unwrap();
    let entry = layout::TrashLayout::new(fixture.trash_dir(0))
        .entry(op)
        .unwrap();
    let recorded = manifest::read_manifest(&fixture.fs, &entry.manifest().unwrap()).unwrap();
    assert_eq!(
        recorded.targets[0].before.blob.as_deref(),
        Some(format!("rescue:{}", kept.to_language_string()).as_str())
    );

    fixture.fs.clear_faults();
    undo_op(&ctx, op);
    assert_eq!(fixture.read(&file), b"old");
}

/// Checks that a crash after the change is rolled back from the content the cascade kept.
#[test]
fn a_crash_after_the_change_is_rolled_back_from_the_content_the_cascade_kept() {
    let fixture = Fixture::new();
    let mut ctx = fixture.ctx();
    ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan::at(
        0,
        FailRule {
            point: FailPoint::ApplyDone,
            n: None,
            occurrence: 0,
            action: FailAction::Crash,
        },
    )));
    let file = fixture.fs.path("vol-b/b.txt");
    fixture.write(&file, b"old");
    break_log(&fixture, "vol-b");

    let mut tx = begin(&ctx, request("write"));
    tx.preserve(&[spec(&file, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"new".to_vec()))
        .unwrap();
    let error = tx.commit().unwrap_err();
    assert_eq!(error.problem.as_deref(), Some("injected_crash"));
    assert_eq!(fixture.read(&file), b"new");

    // The restarted process finds the entry prepared, names the kept file in
    // its manifest and puts the previous content back.
    ctx.failpoints = Arc::new(NoFailpoints);
    fixture.fs.clear_faults();
    let report = crate::recovery::recover(&ctx).unwrap();
    assert_eq!(report.rolled_back, vec![nurt_contracts::log::OpId(1)]);
    assert_eq!(fixture.read(&file), b"old");
}

/// Checks that content changed by a program is kept by the cascade and comes back with undo.
#[test]
fn content_changed_by_a_program_is_kept_by_the_cascade_and_comes_back_with_undo() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-b/b.txt");
    fixture.write(&file, b"old");
    break_log(&fixture, "vol-b");

    let mut tx = begin(&ctx, request("run"));
    tx.preserve(&[spec(&file, TargetAction::ExternalWrite)])
        .unwrap();
    fixture.write(&file, b"new");
    tx.observe_external(&[ExternalChange {
        path: file.clone(),
        kind: ExternalChangeKind::Modified,
        declared: Some(TargetIndex(0)),
    }])
    .unwrap();
    let handle = tx.commit().unwrap();

    assert_eq!(handle.targets[0].irreversible, None);
    assert_eq!(handle.targets[0].mode, PreserveMode::Copy);
    fixture.fs.clear_faults();
    undo_op(&ctx, handle.op.unwrap());
    assert_eq!(fixture.read(&file), b"old");
}

/// Checks that a removed tree kept by the cascade comes back with undo.
#[test]
fn a_removed_tree_kept_by_the_cascade_comes_back_with_undo() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let dir = fixture.fs.path("vol-b/tree");
    std::fs::create_dir(dir.as_path()).unwrap();
    std::fs::write(dir.as_path().join("leaf"), b"leaf").unwrap();
    break_log(&fixture, "vol-b");

    let handle = remove(&ctx, &dir);

    assert!(!fixture.exists(&dir));
    assert_eq!(handle.targets[0].irreversible, None);
    assert_eq!(handle.targets[0].mode, PreserveMode::Copy);
    fixture.fs.clear_faults();
    undo_op(&ctx, handle.op.unwrap());
    assert_eq!(std::fs::read(dir.as_path().join("leaf")).unwrap(), b"leaf");
}

/// Checks that a full volume skips the places on the same volume.
#[test]
fn a_full_volume_skips_the_places_on_the_same_volume() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"old");
    *fixture.admission.decision.lock().unwrap() =
        nurt_contracts::log::AdmissionDecision::Skip {
            reason: Irreversible::NoSpaceForCopy,
        };

    let handle = overwrite(&ctx, &file, b"new");

    assert_eq!(fixture.read(&file), b"new");
    assert_eq!(handle.targets[0].irreversible, None);
    let (site, location, _) = relocated(&handle);
    assert_eq!(site, RescueSite::OtherVolume);
    let kept = AbsPath::new(location.unwrap()).unwrap();
    assert!(kept.as_path().starts_with(fixture.fs.path("vol-b")));
    assert_eq!(fixture.read(&kept), b"old");
    assert!(
        !fixture
            .fs
            .path(&format!("vol-a/{RESCUE_DIR}"))
            .as_path()
            .exists(),
        "a copy on the full volume would only consume its reserve"
    );
}

/// Checks that small content travels in the result when no place accepts it.
#[test]
fn small_content_travels_in_the_result_when_no_place_accepts_it() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"old");
    break_log(&fixture, "vol-a");
    break_log(&fixture, "vol-b");
    refuse_every_place(&fixture);

    let handle = overwrite(&ctx, &file, b"new");

    assert_eq!(fixture.read(&file), b"new");
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashError)
    );
    let (site, location, content_hex) = relocated(&handle);
    assert_eq!(site, RescueSite::ResultInline);
    assert_eq!(location, None);
    assert_eq!(content_hex.as_deref(), Some(hex::encode(b"old").as_str()));
    let message = alert(&handle);
    assert!(message.contains("`undo` cannot bring it back"), "{message}");
    assert!(message.contains("notable effect"), "{message}");
}

/// Checks that a file next to the result holds content too large for the result.
#[test]
fn a_file_next_to_the_result_holds_content_too_large_for_the_result() {
    let fixture = Fixture::new();
    let mut ctx = fixture.ctx();
    let results = fixture.fs.path("vol-b/results");
    std::fs::create_dir(results.as_path()).unwrap();
    ctx.rescue = Rescue::with_limits(RESULT_INLINE_MAX, 0, 0);
    ctx.rescue.result_dir = Some(results.clone());
    let file = fixture.fs.path("vol-a/a.txt");
    let old = vec![7_u8; usize::try_from(RESULT_INLINE_MAX).unwrap() + 1];
    fixture.write(&file, &old);
    break_log(&fixture, "vol-a");
    break_log(&fixture, "vol-b");
    refuse_every_place(&fixture);

    let handle = overwrite(&ctx, &file, b"new");

    assert_eq!(fixture.read(&file), b"new");
    let (site, location, content_hex) = relocated(&handle);
    assert_eq!(site, RescueSite::ResultFile);
    assert_eq!(content_hex, None);
    let kept = AbsPath::new(location.unwrap()).unwrap();
    assert!(kept.as_path().starts_with(results.as_path()));
    assert_eq!(fixture.read(&kept), old);
    assert!(alert(&handle).contains("in the file"), "{}", alert(&handle));
}

/// Checks that memory is the last path and gives the content back.
#[test]
fn memory_is_the_last_path_and_gives_the_content_back() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    let old = vec![9_u8; usize::try_from(RESULT_INLINE_MAX).unwrap() + 1];
    fixture.write(&file, &old);
    break_log(&fixture, "vol-a");
    break_log(&fixture, "vol-b");
    refuse_every_place(&fixture);

    let handle = overwrite(&ctx, &file, b"new");

    assert_eq!(fixture.read(&file), b"new");
    let (site, location, _) = relocated(&handle);
    assert_eq!(site, RescueSite::Memory);
    assert_eq!(location.as_deref(), Some("memory:1"));
    assert!(alert(&handle).contains("memory of this process"));
    let held = ctx.rescue.held();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].bytes, old);
    assert_eq!(ctx.rescue.take(held[0].id).unwrap().bytes, old);
    assert!(ctx.rescue.held().is_empty());
}

/// Checks that when no path accepts the content the operation still runs and the alert says why.
#[test]
fn when_no_path_accepts_the_content_the_operation_still_runs_and_the_alert_says_why() {
    let fixture = Fixture::new();
    let mut ctx = fixture.ctx();
    ctx.rescue = Rescue::with_limits(RESULT_INLINE_MAX, 0, 0);
    let file = fixture.fs.path("vol-a/a.txt");
    let old = vec![1_u8; usize::try_from(RESULT_INLINE_MAX).unwrap() + 1];
    fixture.write(&file, &old);
    break_log(&fixture, "vol-a");
    break_log(&fixture, "vol-b");
    refuse_every_place(&fixture);

    let handle = overwrite(&ctx, &file, b"new");

    assert_eq!(fixture.read(&file), b"new");
    assert_eq!(handle.targets[0].mode, PreserveMode::None);
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashError)
    );
    assert!(handle.notable.is_empty());
    assert_eq!(handle.irreversible.len(), 1);
    assert_eq!(handle.irreversible[0].reason, Irreversible::TrashError);
    let message = alert(&handle);
    for part in [
        "without any possibility of undo",
        "the trash failed while recording the operation",
        "another place on the volume (no space left)",
        "the state directory (no space left)",
        "another volume (no space left)",
        "the result (the content is too large)",
        "a file next to the result (not available)",
        "memory (the content is too large)",
    ] {
        assert!(message.contains(part), "{part} missing in {message}");
    }
}

/// Checks that a decision of the configuration is reported as such.
#[test]
fn a_decision_of_the_configuration_is_reported_as_such() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"old");
    *fixture.admission.liveness.lock().unwrap() = nurt_contracts::log::ServiceLiveness::Down;

    let handle = overwrite(&ctx, &file, b"new");

    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashInactive)
    );
    let message = alert(&handle);
    assert!(
        message.contains("without any possibility of undo"),
        "{message}"
    );
    assert!(message.contains("not a failure of the trash"), "{message}");
    assert!(
        !fixture
            .fs
            .path(&format!("vol-a/{RESCUE_DIR}"))
            .as_path()
            .exists()
    );
}

/// Checks that recovery leaves a live entry without listing the holders of its lock.
#[test]
fn recovery_leaves_a_live_entry_without_listing_the_holders_of_its_lock() {
    let fixture = Fixture::new();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"old");
    let live = fixture.log();
    let mut tx = live.begin(request("write"));
    tx.preserve(&[spec(&file, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"new".to_vec()))
        .unwrap();

    let report = fixture.log().recover().unwrap();

    assert!(report.rolled_back.is_empty(), "{report:?}");
    assert_eq!(
        fixture.fs.holder_scans(),
        0,
        "the lock of a live entry is an answer; its holders are not looked for"
    );
    tx.commit().unwrap();
    assert_eq!(fixture.read(&file), b"new");
}

/// Checks that a rolled back operation releases what the cascade kept.
#[test]
fn a_rolled_back_operation_releases_what_the_cascade_kept() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-b/b.txt");
    fixture.write(&file, b"old");
    break_log(&fixture, "vol-b");

    let mut tx = begin(&ctx, request("write"));
    tx.preserve(&[spec(&file, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"new".to_vec()))
        .unwrap();
    assert_eq!(fixture.read(&file), b"new");
    tx.rollback(RollbackReason::TargetFailed).unwrap();

    assert_eq!(fixture.read(&file), b"old");
    let rescue_dir = fixture.fs.path(&format!("vol-b/{RESCUE_DIR}"));
    let leftovers: Vec<_> = std::fs::read_dir(rescue_dir.as_path())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    assert!(
        !rescue_dir.as_path().exists(),
        "the rescue directory was left empty"
    );
}

/// Checks that no rescue directory appears next to a target in a directory of the user.
#[test]
fn no_rescue_directory_appears_next_to_a_target_in_a_directory_of_the_user() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-b/tree/inner/b.txt");
    std::fs::create_dir_all(file.as_path().parent().unwrap()).unwrap();
    fixture.write(&file, b"old");
    break_log(&fixture, "vol-b");

    let handle = overwrite(&ctx, &file, b"new");

    assert_eq!(fixture.read(&file), b"new");
    assert!(handle.targets[0].irreversible.is_none(), "{handle:?}");
    for directory in ["vol-b/tree/inner", "vol-b/tree"] {
        let beside = fixture.fs.path(&format!("{directory}/{RESCUE_DIR}"));
        assert!(
            !beside.as_path().exists(),
            "{directory} holds a rescue directory"
        );
    }
}

/// Checks that expiry releases the content the entry names.
#[test]
fn expiry_releases_the_content_the_entry_names() {
    let fixture = Fixture::new();
    let log = fixture.log();
    let file = fixture.fs.path("vol-b/b.txt");
    fixture.write(&file, b"old");
    break_log(&fixture, "vol-b");

    let mut tx = log.begin(request("write"));
    tx.preserve(&[spec(&file, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"new".to_vec()))
        .unwrap();
    let handle = tx.commit().unwrap();
    let (_, location, _) = relocated(&handle);
    let kept = AbsPath::new(location.unwrap()).unwrap();
    assert!(fixture.exists(&kept));

    fixture.fs.clear_faults();
    log
        .purge(&PurgeRequest {
            volume: None,
            selector: PurgeSelector::Ids(vec![handle.op.unwrap()]),
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        })
        .unwrap();

    assert!(!fixture.exists(&kept), "the purged entry left its content");
    let rescue_dir = fixture.fs.path(&format!("vol-b/{RESCUE_DIR}"));
    assert!(
        !rescue_dir.as_path().exists(),
        "the purged entry left its rescue directory"
    );
}

/// Checks that every marker of a target carries a complete alert.
#[test]
fn every_marker_of_a_target_carries_a_complete_alert() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"old");
    for reason in [
        Irreversible::TrashInactive,
        Irreversible::NetworkVolume,
        Irreversible::TooLargeForTrash,
    ] {
        *fixture.admission.decision.lock().unwrap() =
            nurt_contracts::log::AdmissionDecision::Skip { reason };
        let handle = overwrite(&ctx, &file, b"new");
        for entry in &handle.irreversible {
            let detail = entry.detail.as_deref().unwrap_or_default();
            assert!(
                detail.starts_with("The operation changed "),
                "{reason}: {entry:?}"
            );
            assert!(detail.ends_with('.'), "{reason}: {detail}");
        }
        assert!(!handle.irreversible.is_empty(), "{reason}");
    }
}

/// Truncates the file `path` to `length` in a transaction and returns the handle of the operation.
fn truncate(ctx: &LogCtx, path: &AbsPath, length: u64) -> OpHandle {
    let mut tx = begin(ctx, request("truncate"));
    tx.preserve(&[spec(path, TargetAction::Truncate)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::SetLength(length))
        .unwrap();
    tx.commit().unwrap()
}

/// Models the full volume `vol-a`: admission skips the copy of the previous
/// content for lack of space and no staged file can be created next to a
/// target.
fn fill_volume_a(fixture: &Fixture) {
    *fixture.admission.decision.lock().unwrap() =
        nurt_contracts::log::AdmissionDecision::Skip {
            reason: Irreversible::NoSpaceForCopy,
        };
    fixture
        .fs
        .fail_always("create_new", ".nurt-tmp-", FsErrorKind::NoSpace);
}

/// Gives the room back that [`fill_volume_a`] took.
fn free_volume_a(fixture: &Fixture) {
    *fixture.admission.decision.lock().unwrap() = nurt_contracts::log::AdmissionDecision::Keep;
    fixture.fs.clear_faults();
}

/// Covers the case: a truncation on a full volume runs in place and the cascade keeps the content.
#[test]
fn a_truncation_on_a_full_volume_runs_in_place_and_the_cascade_keeps_the_content() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"previous content");
    fill_volume_a(&fixture);

    let handle = truncate(&ctx, &file, 4);

    assert_eq!(fixture.read(&file), b"prev");
    assert_eq!(handle.targets[0].irreversible, None);
    let (site, location, _) = relocated(&handle);
    assert_eq!(site, RescueSite::OtherVolume);
    let kept = AbsPath::new(location.unwrap()).unwrap();
    assert_eq!(fixture.read(&kept), b"previous content");
    free_volume_a(&fixture);
    undo_op(&ctx, handle.op.unwrap());
    assert_eq!(fixture.read(&file), b"previous content");
}

/// Covers the case: an overwrite with shorter content on a full volume runs in place.
#[test]
fn an_overwrite_with_shorter_content_on_a_full_volume_runs_in_place() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"previous content");
    fill_volume_a(&fixture);

    let handle = overwrite(&ctx, &file, b"tiny");

    assert_eq!(fixture.read(&file), b"tiny");
    assert_eq!(handle.targets[0].irreversible, None);
    free_volume_a(&fixture);
    undo_op(&ctx, handle.op.unwrap());
    assert_eq!(fixture.read(&file), b"previous content");
}

/// Checks that a write at an offset and a copy that fit run in place on a full volume.
#[test]
fn a_write_at_an_offset_and_a_copy_that_fit_run_in_place_on_a_full_volume() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"previous content");
    let source = fixture.fs.path("vol-b/source.txt");
    fixture.write(&source, b"copied");
    fill_volume_a(&fixture);

    let mut tx = begin(&ctx, request("write"));
    tx.preserve(&[spec(&file, TargetAction::Modify)]).unwrap();
    tx.apply(
        TargetIndex(0),
        Mutation::WriteAt {
            offset: 9,
            bytes: b"CONTENT".to_vec(),
        },
    )
    .unwrap();
    let handle = tx.commit().unwrap();
    assert_eq!(fixture.read(&file), b"previous CONTENT");
    assert_eq!(handle.targets[0].irreversible, None);

    let mut tx = begin(&ctx, request("copy"));
    tx.preserve(&[spec(&file, TargetAction::Modify)]).unwrap();
    tx.apply(
        TargetIndex(0),
        Mutation::CopyFrom {
            source: source.clone(),
            clone: nurt_contracts::log::CloneMode::Never,
        },
    )
    .unwrap();
    let handle = tx.commit().unwrap();
    assert_eq!(fixture.read(&file), b"copied");
    assert_eq!(handle.targets[0].irreversible, None);
}

/// Covers the case: an in place write that stops half way is rolled back into the same file.
#[cfg(unix)]
#[test]
fn an_in_place_write_that_stops_half_way_is_rolled_back_into_the_same_file() {
    use std::os::unix::fs::MetadataExt;
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"previous content");
    let inode = std::fs::metadata(file.as_path()).unwrap().ino();
    // The log keeps a copy of the previous content, no staged file fits
    // next to the target, and the end of the write into the file fails once.
    fixture
        .fs
        .fail_always("create_new", ".nurt-tmp-", FsErrorKind::NoSpace);
    fixture
        .fs
        .fail("set_length", "vol-a/a.txt", FsErrorKind::Io);

    let mut tx = begin(&ctx, request("write"));
    tx.preserve(&[spec(&file, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"tiny".to_vec()))
        .unwrap_err();
    tx.rollback(RollbackReason::TargetFailed).unwrap();

    assert_eq!(fixture.read(&file), b"previous content");
    assert_eq!(std::fs::metadata(file.as_path()).unwrap().ino(), inode);
}

/// Covers the case: a write that makes the file larger on a full volume fails with no space and changes nothing.
#[test]
fn a_write_that_makes_the_file_larger_on_a_full_volume_fails_with_no_space_and_changes_nothing() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"previous content");
    fill_volume_a(&fixture);

    let mut tx = begin(&ctx, request("write"));
    tx.preserve(&[spec(&file, TargetAction::Modify)]).unwrap();
    let error = tx
        .apply(
            TargetIndex(0),
            Mutation::WriteBytes(b"new content that is longer than the previous one".to_vec()),
        )
        .unwrap_err();
    tx.rollback(RollbackReason::TargetFailed).unwrap();

    assert_eq!(error.code(), nurt_contracts::error::ErrorCode::NoSpace);
    assert_eq!(fixture.read(&file), b"previous content");
    let staged: Vec<_> = std::fs::read_dir(fixture.fs.path("vol-a").as_path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".nurt-tmp-")
        })
        .collect();
    assert!(staged.is_empty(), "{staged:?}");
}

/// Checks that a truncation runs when no place keeps the content and the alert says why.
#[test]
fn a_truncation_runs_when_no_place_keeps_the_content_and_the_alert_says_why() {
    let fixture = Fixture::new();
    let mut ctx = fixture.ctx();
    ctx.rescue = Rescue::with_limits(RESULT_INLINE_MAX, 0, 0);
    let file = fixture.fs.path("vol-a/a.txt");
    let old = vec![1_u8; usize::try_from(RESULT_INLINE_MAX).unwrap() + 1];
    fixture.write(&file, &old);
    break_log(&fixture, "vol-a");
    break_log(&fixture, "vol-b");
    refuse_every_place(&fixture);
    fixture
        .fs
        .fail_always("create_new", ".nurt-tmp-", FsErrorKind::NoSpace);

    let handle = truncate(&ctx, &file, 10);

    assert_eq!(fixture.read(&file), vec![1_u8; 10]);
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashError)
    );
    let message = alert(&handle);
    assert!(
        message.contains("without any possibility of undo"),
        "{message}"
    );
}

/// Checks that a removal runs when the log has no room even to move the entry.
#[test]
fn a_removal_runs_when_the_log_has_no_room_even_to_move_the_entry() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let file = fixture.fs.path("vol-a/a.txt");
    fixture.write(&file, b"previous content");
    fixture
        .fs
        .fail_always("rename", "a.txt", FsErrorKind::NoSpace);

    let handle = remove(&ctx, &file);

    assert!(!file.as_path().exists());
    assert_eq!(handle.targets[0].irreversible, None);
    let (site, location, _) = relocated(&handle);
    assert_eq!(site, RescueSite::OtherVolume);
    let kept = AbsPath::new(location.unwrap()).unwrap();
    assert_eq!(fixture.read(&kept), b"previous content");
    fixture.fs.clear_faults();
    undo_op(&ctx, handle.op.unwrap());
    assert_eq!(fixture.read(&file), b"previous content");
}

/// Checks that a rename over an existing file runs when the trash has no room for the name.
#[test]
fn a_rename_over_an_existing_file_runs_when_the_trash_has_no_room_for_the_name() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let from = fixture.fs.path("vol-a/from.txt");
    let to = fixture.fs.path("vol-a/to.txt");
    fixture.write(&from, b"moved");
    fixture.write(&to, b"replaced");

    let mut tx = begin(&ctx, request("move"));
    tx.preserve(&[TargetSpec {
        path: TargetPath::Fs(from.clone()),
        action: TargetAction::Rename {
            to: to.clone(),
            replace: true,
        },
        expect: Expect::Unchecked,
        size_hint: None,
    }])
    .unwrap();
    // Only the move of the replaced destination into the entry fails.
    fixture
        .fs
        .fail_always("rename", "/blobs/", FsErrorKind::NoSpace);
    tx.apply(TargetIndex(0), Mutation::Rename).unwrap();
    let handle = tx.commit().unwrap();

    assert_eq!(fixture.read(&to), b"moved");
    assert!(!from.as_path().exists());
    let (site, location, _) = relocated(&handle);
    assert_eq!(site, RescueSite::OtherVolume);
    let kept = AbsPath::new(location.unwrap()).unwrap();
    assert_eq!(fixture.read(&kept), b"replaced");
}

/// Kinds of change whose previous content the cascade keeps.
const CHANGES: [&str; 3] = ["overwrite", "remove", "truncate"];

/// Makes the places of the cascade before `site` refuse the content of a file
/// on `vol-a` whose log is broken, so that the place of `site` keeps it.
fn refuse_places_before(fixture: &Fixture, site: RescueSite) {
    break_log(fixture, "vol-a");
    refuse(fixture, "vol-a");
    match site {
        RescueSite::StateDir => {}
        RescueSite::OtherVolume => refuse(fixture, "vol-a/state"),
        _ => {
            break_log(fixture, "vol-b");
            refuse_every_place(fixture);
        }
    }
}

/// Runs the change `kind` on `file` and checks that it was carried out.
fn change_file(ctx: &LogCtx, fixture: &Fixture, file: &AbsPath, kind: &str) -> OpHandle {
    let content = fixture.read(file);
    let handle = match kind {
        "overwrite" => overwrite(ctx, file, b"new"),
        "remove" => remove(ctx, file),
        _ => truncate(ctx, file, 3),
    };
    match kind {
        "overwrite" => assert_eq!(fixture.read(file), b"new"),
        "remove" => assert!(!file.as_path().exists()),
        _ => assert_eq!(fixture.read(file), content[..3]),
    }
    handle
}

/// Checks that the cascade kept `content` at `site`.
fn assert_kept_at(ctx: &LogCtx, fixture: &Fixture, handle: &OpHandle, site: RescueSite) {
    let content = fixture.read(&fixture.fs.path("vol-a/expected"));
    let (kept_at, location, content_hex) = relocated(handle);
    assert_eq!(kept_at, site);
    match site {
        RescueSite::ResultInline => assert_eq!(content_hex, Some(hex::encode(&content))),
        RescueSite::Memory => {
            let held = ctx.rescue.held();
            assert_eq!(held.len(), 1);
            assert_eq!(held[0].bytes, content);
        }
        _ => {
            let kept = AbsPath::new(location.unwrap()).unwrap();
            assert_eq!(fixture.read(&kept), content);
        }
    }
}

/// Covers the case: every path of the cascade keeps every kind of change running.
#[test]
fn every_path_of_the_cascade_keeps_every_kind_of_change_running() {
    let large = usize::try_from(RESULT_INLINE_MAX).unwrap() + 1;
    let sites = [
        (RescueSite::StateDir, 16),
        (RescueSite::OtherVolume, 16),
        (RescueSite::ResultInline, 16),
        (RescueSite::ResultFile, large),
        (RescueSite::Memory, large),
    ];
    for (site, size) in sites {
        for kind in CHANGES {
            let fixture = Fixture::new();
            let mut ctx = fixture.ctx();
            let results = fixture.fs.path("vol-b/results");
            std::fs::create_dir(results.as_path()).unwrap();
            if site == RescueSite::ResultFile {
                ctx.rescue = Rescue::with_limits(RESULT_INLINE_MAX, 0, 0);
                ctx.rescue.result_dir = Some(results);
            }
            let file = fixture.fs.path("vol-a/a.txt");
            fixture.write(&file, &vec![5_u8; size]);
            fixture.write(&fixture.fs.path("vol-a/expected"), &vec![5_u8; size]);
            refuse_places_before(&fixture, site);

            let handle = change_file(&ctx, &fixture, &file, kind);

            assert_kept_at(&ctx, &fixture, &handle, site);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
