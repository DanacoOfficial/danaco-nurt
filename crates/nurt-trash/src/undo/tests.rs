// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::undo::tests
// Responsibility:   Tests of undo.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::time::{Duration, Instant};

use nurt_contracts::env::{BootId, ClockStamp, WallTime};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::FileKind;
use nurt_contracts::log::{
    EntryState, ExpiryReason, HistoryQuery, OnConflict, OpId, OpKind, PinRequest, PreserveMode,
    RedoRequest, RollbackReason, Since, TargetAction, TargetIndex, UndoOutcome, UndoRequest,
    UndoScope, UndoSelector,
};
use nurt_fs::failpoint::{FailAction, FailPoint};

use super::testkit::{FailOnce, Node, TestLog, abs, fs_path, hash_of, program, value_path, volume};
use super::{
    apply_source_updates, redo_with as redo, rollback_committed_with as rollback_committed,
    undo_with as undo,
};
use crate::history::{self, ItemSource, LogEntry};
use crate::manifest::{
    AfterRecord, BeforeRecord, FORMAT_VERSION, Integrity, ItemRef, ItemState, Items, Manifest,
    PartRef, StateRecord, TargetRecord, TargetRole,
};
use crate::pin;

/// Number of targets of the bulk tests of the regular run.
const BULK: usize = 10_000;
/// Number of targets of the full-scale bulk run.
const FULL_SCALE: usize = 1_000_000;

/// Builds the undo request for the selector, the conflict policy and the session.
fn request(selector: UndoSelector, on_conflict: OnConflict, session: Option<&str>) -> UndoRequest {
    UndoRequest {
        selector,
        on_conflict,
        session: session.map(super::testkit::session),
        program: program(),
    }
}

/// Undoes the operation `op` with the conflict policy `on_conflict`.
fn undo_op(log: &TestLog, op: u64, on_conflict: OnConflict) -> Result<UndoOutcome> {
    undo(log, &request(UndoSelector::Op(OpId(op)), on_conflict, None))
}

/// Redoes the undo entry `undo_entry`, or the default one, in `session`.
fn redo_entry(
    log: &TestLog,
    undo_entry: Option<u64>,
    session: Option<&str>,
) -> Result<UndoOutcome> {
    redo(
        log,
        &RedoRequest {
            undo_entry: undo_entry.map(OpId),
            session: session.map(super::testkit::session),
            program: program(),
        },
    )
}

/// Returns the error code of the failed result.
fn code<T: std::fmt::Debug>(result: Result<T>) -> ErrorCode {
    result.unwrap_err().code
}

/// Returns the kinds of the conflicts that the error reports.
fn conflict_kinds(error: &Error) -> Vec<String> {
    error.details["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| found["kind"]["kind"].as_str().unwrap().to_owned())
        .collect()
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "compared with the optional node found at an address"
)]
/// Builds the file node with the content.
fn file(content: &[u8]) -> Option<Node> {
    Some(Node::file(content))
}

/// Checks that undo last selects newest entry of the session.
#[test]
fn undo_last_selects_newest_entry_of_the_session() {
    let log = TestLog::new();
    log.op(Some("a")).create("/home/user/a", b"a").commit();
    log.op(Some("b")).create("/home/user/b", b"b").commit();
    let outcome = undo(
        &log,
        &request(UndoSelector::Last, OnConflict::Report, Some("a")),
    )
    .unwrap();
    assert_eq!(outcome.sources, [OpId(1)]);
    assert_eq!(outcome.scope, UndoScope::Op);
    assert_eq!(log.get("/home/user/a"), None);
    assert_eq!(log.get("/home/user/b"), file(b"b"));
}

/// Checks that undo last without session selects newest entry of the account.
#[test]
fn undo_last_without_session_selects_newest_entry_of_the_account() {
    let log = TestLog::new();
    log.op(Some("a")).create("/home/user/a", b"a").commit();
    log.op(Some("b")).create("/home/user/b", b"b").commit();
    let outcome = undo(&log, &request(UndoSelector::Last, OnConflict::Report, None)).unwrap();
    assert_eq!(outcome.sources, [OpId(2)]);
}

/// Checks that undo last skips undo entries and accepts redo entries.
#[test]
fn undo_last_skips_undo_entries_and_accepts_redo_entries() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    log.op(None).create("/home/user/b", b"b").commit();
    let last = request(UndoSelector::Last, OnConflict::Report, None);
    assert_eq!(undo(&log, &last).unwrap().sources, [OpId(2)]);
    assert_eq!(undo(&log, &last).unwrap().sources, [OpId(1)]);
    let redone = redo_entry(&log, None, None).unwrap();
    assert_eq!(log.get("/home/user/a"), file(b"a"));
    assert_eq!(undo(&log, &last).unwrap().sources, [redone.entry]);
    assert_eq!(log.get("/home/user/a"), None);
}

/// Checks that undo last without candidate reports noop.
#[test]
fn undo_last_without_candidate_reports_noop() {
    let log = TestLog::new();
    let last = request(UndoSelector::Last, OnConflict::Report, None);
    assert_eq!(code(undo(&log, &last)), ErrorCode::LogNoop);
    log.op(Some("a")).create("/home/user/a", b"a").commit();
    let other = request(UndoSelector::Last, OnConflict::Report, Some("x"));
    assert_eq!(code(undo(&log, &other)), ErrorCode::LogNoop);
}

/// Undoes `op`, compares the world with `before`, redoes and compares the
/// world with the state after the operation.
fn roundtrip(
    log: &TestLog,
    op: OpId,
    before: &std::collections::BTreeMap<nurt_contracts::log::TargetPath, Node>,
) -> bool {
    let after = log.world();
    let outcome = undo_op(log, op.0, OnConflict::Report).unwrap();
    assert_eq!(&log.world(), before);
    assert_eq!(log.entry(op).state, EntryState::Undone);
    redo_entry(log, Some(outcome.entry.0), None).unwrap();
    assert_eq!(log.world(), after);
    assert_eq!(log.entry(outcome.entry).state, EntryState::Undone);
    true
}

/// Checks that undo op roundtrip restores overwritten file for every overwrite mode.
#[test]
fn undo_op_roundtrip_restores_overwritten_file_for_every_overwrite_mode() {
    let modes = [
        PreserveMode::Exchange,
        PreserveMode::ReplaceBackup,
        PreserveMode::Hardlink,
        PreserveMode::Clone,
        PreserveMode::Copy,
    ];
    for mode in modes {
        let log = TestLog::new();
        log.put("/home/user/a", b"old");
        let before = log.world();
        let op = log
            .op(None)
            .write_with("/home/user/a", b"new", mode)
            .commit();
        assert!(roundtrip(&log, op, &before));
    }
}

/// Checks that undo op roundtrip restores deleted file and directory.
#[test]
fn undo_op_roundtrip_restores_deleted_file_and_directory() {
    let log = TestLog::new();
    log.put("/home/user/a", b"a");
    log.put_dir("/home/user/d");
    let before = log.world();
    let op = log
        .op(None)
        .delete("/home/user/a")
        .delete("/home/user/d")
        .commit();
    assert!(roundtrip(&log, op, &before));
}

/// Checks that undo op roundtrip removes created entries.
#[test]
fn undo_op_roundtrip_removes_created_entries() {
    let log = TestLog::new();
    let before = log.world();
    let op = log
        .op(None)
        .create("/home/user/a", b"a")
        .create_dir("/home/user/d")
        .commit();
    assert!(roundtrip(&log, op, &before));
}

/// Checks that undo op roundtrip restores metadata append value and rename.
#[test]
fn undo_op_roundtrip_restores_metadata_append_value_and_rename() {
    let log = TestLog::new();
    log.put("/home/user/m", b"m");
    log.put("/home/user/log", b"abc");
    log.put("/home/user/r", b"r");
    log.put_node(value_path("PATH"), Node::file(b"/usr/bin"));
    let before = log.world();
    let op = log
        .op(None)
        .chmod("/home/user/m", 0o600)
        .append("/home/user/log", b"def")
        .set_value("PATH", b"/opt/bin")
        .rename("/home/user/r", "/home/user/s")
        .commit();
    assert_eq!(log.get("/home/user/s"), file(b"r"));
    roundtrip(&log, op, &before);
    let prior = log.world();
    let created = log.op(None).set_value("HOME", b"/home/user").commit();
    let before_value = log.entry(created).items[0].target.before.exists;
    assert!(!before_value);
    undo_op(&log, created.0, OnConflict::Report).unwrap();
    assert_eq!(log.world(), prior);
}

/// The mode of the file in the test world.
fn mode_of(log: &TestLog, path: &str) -> u32 {
    match log.get(path) {
        Some(Node::File { mode, .. } | Node::Dir { mode }) => mode,
        None => panic!("{path} does not exist"),
    }
}

/// A later write of the content is not a conflict for the undo of a change of
/// the permissions: the permissions are restored and the content stays.
#[test]
fn a_later_append_does_not_conflict_with_the_undo_of_a_change_of_attributes() {
    let log = TestLog::new();
    log.put("/home/user/m", b"one");
    let original = mode_of(&log, "/home/user/m");
    log.op(None).chmod("/home/user/m", 0o600).commit();
    log.op(None).append("/home/user/m", b"two").commit();
    undo_op(&log, 1, OnConflict::Report).unwrap();
    assert_eq!(mode_of(&log, "/home/user/m"), original);
    assert_eq!(
        log.get("/home/user/m"),
        Some(Node::File {
            content: b"onetwo".to_vec(),
            mode: original
        })
    );
}

/// A later change of the permissions of the same file is still a conflict for
/// the undo of an earlier one, and so is a later removal.
#[test]
fn a_later_change_of_attributes_or_a_removal_still_conflicts() {
    let log = TestLog::new();
    log.put("/home/user/m", b"one");
    log.op(None).chmod("/home/user/m", 0o600).commit();
    log.op(None).chmod("/home/user/m", 0o640).commit();
    assert_eq!(
        undo_op(&log, 1, OnConflict::Report).unwrap_err().code,
        ErrorCode::LogConflict
    );
    assert_eq!(mode_of(&log, "/home/user/m"), 0o640);

    let log = TestLog::new();
    log.put("/home/user/n", b"one");
    log.op(None).chmod("/home/user/n", 0o600).commit();
    log.op(None).delete("/home/user/n").commit();
    assert_eq!(
        undo_op(&log, 1, OnConflict::Report).unwrap_err().code,
        ErrorCode::LogConflict
    );
}

/// A later append conflicts with the undo of an earlier write of the content,
/// as before.
#[test]
fn a_later_append_still_conflicts_with_the_undo_of_a_write() {
    let log = TestLog::new();
    log.put("/home/user/w", b"one");
    log.op(None).write("/home/user/w", b"two").commit();
    log.op(None).append("/home/user/w", b"!").commit();
    assert_eq!(
        undo_op(&log, 1, OnConflict::Report).unwrap_err().code,
        ErrorCode::LogConflict
    );
}

/// Checks that undo of an expired entry says why it expired.
#[test]
fn undo_of_an_expired_entry_says_why_it_expired() {
    let log = TestLog::new();
    for name in ["a", "b", "c"] {
        log.op(None)
            .create(&format!("/home/user/{name}"), b"x")
            .commit();
    }
    log.expire_because(OpId(1), ExpiryReason::Time);
    log.expire_because(OpId(2), ExpiryReason::Space);
    let error = undo_op(&log, 1, OnConflict::Report).unwrap_err();
    assert_eq!(error.code, ErrorCode::TrashExpired);
    assert_eq!(error.details["reasons"], serde_json::json!({"1": "time"}));
    assert!(
        error.message.contains("nurt-trash.max_age"),
        "{}",
        error.message
    );
    let error = undo_op(&log, 2, OnConflict::Report).unwrap_err();
    assert_eq!(error.details["reasons"], serde_json::json!({"2": "space"}));
    assert!(error.message.contains("free space"), "{}", error.message);
}

/// Checks that undo states report expired undone corrupt unknown and transient entries.
#[test]
fn undo_states_report_expired_undone_corrupt_unknown_and_transient_entries() {
    let log = TestLog::new();
    for name in ["a", "b", "c", "d"] {
        log.op(None)
            .create(&format!("/home/user/{name}"), b"x")
            .commit();
    }
    log.expire(OpId(1));
    log.set_state(OpId(2), EntryState::Undone);
    log.set_state(OpId(3), EntryState::Corrupt);
    log.set_state(OpId(4), EntryState::Prepared);
    let expired = undo_op(&log, 1, OnConflict::Report).unwrap_err();
    assert_eq!(expired.code, ErrorCode::TrashExpired);
    assert_eq!(expired.details["expired"], serde_json::json!([1]));
    assert_eq!(
        code(undo_op(&log, 2, OnConflict::Report)),
        ErrorCode::LogNoop
    );
    assert_eq!(
        code(undo_op(&log, 3, OnConflict::Report)),
        ErrorCode::TrashCorrupt
    );
    assert_eq!(
        code(undo_op(&log, 4, OnConflict::Report)),
        ErrorCode::LogNoop
    );
    assert_eq!(
        code(undo_op(&log, 9, OnConflict::Report)),
        ErrorCode::LogNoop
    );
}

/// Checks that undo of external effect only reports noop.
#[test]
fn undo_of_external_effect_only_reports_noop() {
    let log = TestLog::new();
    log.op(None).external_only().commit();
    let error = undo_op(&log, 1, OnConflict::Report).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop);
    assert_eq!(error.problem.as_deref(), Some("nothing_restorable"));
}

/// Checks that conflict kinds report each difference.
#[test]
fn conflict_kinds_report_each_difference() {
    let later = TestLog::new();
    later.put("/home/user/a", b"0");
    later.op(None).write("/home/user/a", b"1").commit();
    later.op(None).write("/home/user/a", b"2").commit();
    let error = undo_op(&later, 1, OnConflict::Report).unwrap_err();
    assert_eq!(conflict_kinds(&error), ["later_entry"]);
    assert_eq!(error.details["conflicts"][0]["kind"]["op"], 2);
    // The file exists, so the conflict names its hash.
    assert_eq!(
        error.details["conflicts"][0]["actual"],
        hash_of(b"2").to_string()
    );

    let modified = TestLog::new();
    modified.op(None).create("/home/user/a", b"x").commit();
    modified.put("/home/user/a", b"y");
    let error = undo_op(&modified, 1, OnConflict::Report).unwrap_err();
    assert_eq!(conflict_kinds(&error), ["modified"]);
    assert_eq!(
        error.details["conflicts"][0]["actual"],
        hash_of(b"y").to_string()
    );

    let deleted = TestLog::new();
    deleted.op(None).create("/home/user/a", b"x").commit();
    deleted.remove("/home/user/a");
    assert_eq!(
        conflict_kinds(&undo_op(&deleted, 1, OnConflict::Report).unwrap_err()),
        ["deleted"]
    );

    let created = TestLog::new();
    created.put("/home/user/a", b"x");
    created.op(None).delete("/home/user/a").commit();
    created.put("/home/user/a", b"new");
    assert_eq!(
        conflict_kinds(&undo_op(&created, 1, OnConflict::Report).unwrap_err()),
        ["created"]
    );

    let replaced = TestLog::new();
    replaced.op(None).create("/home/user/a", b"x").commit();
    replaced.remove("/home/user/a");
    replaced.put_dir("/home/user/a");
    assert_eq!(
        conflict_kinds(&undo_op(&replaced, 1, OnConflict::Report).unwrap_err()),
        ["type_changed"]
    );

    let blob = TestLog::new();
    blob.put("/home/user/a", b"old");
    blob.op(None).write("/home/user/a", b"new").commit();
    blob.tamper_blob(OpId(1), 0, b"written through an open descriptor");
    assert_eq!(
        conflict_kinds(&undo_op(&blob, 1, OnConflict::Report).unwrap_err()),
        ["blob_modified"]
    );
}

/// Checks that conflict writes nothing.
#[test]
fn conflict_writes_nothing() {
    type Scenario = (UndoSelector, fn(&TestLog));
    let scenarios: Vec<Scenario> = vec![
        (UndoSelector::Op(OpId(1)), |j| {
            j.put("/home/user/a", b"other");
        }),
        (UndoSelector::Op(OpId(1)), |j| {
            j.op(None).write("/home/user/a", b"later").commit();
        }),
        (UndoSelector::Last, |j| j.remove("/home/user/b")),
        (
            UndoSelector::To {
                after: OpId(0),
                all_sessions: false,
            },
            |j| j.put("/home/user/b", b"x"),
        ),
        (
            UndoSelector::File {
                path: abs("/home/user/a"),
                since: None,
            },
            |j| j.put("/home/user/a", b"x"),
        ),
        (
            UndoSelector::Paths {
                op: OpId(1),
                paths: vec![fs_path("/home/user/a")],
            },
            |j| j.tamper_blob(OpId(1), 0, b"changed"),
        ),
    ];
    for (selector, disturb) in scenarios {
        let log = TestLog::new();
        log.put("/home/user/a", b"0");
        log.op(None)
            .write("/home/user/a", b"1")
            .create("/home/user/b", b"b")
            .commit();
        disturb(&log);
        let snapshot = log.snapshot();
        let error = undo(&log, &request(selector.clone(), OnConflict::Report, None)).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogConflict, "{selector:?}");
        assert_eq!(log.snapshot(), snapshot, "{selector:?}");
    }
}

/// Checks that the preview of an undo with a mode that decides the
/// differences fails as the undo does, and otherwise reports them.
#[test]
fn preview_of_include_later_fails_as_the_undo_for_a_change_outside_the_log() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"x").commit();
    log.put("/home/user/a", b"y");
    let selector = UndoSelector::Op(OpId(1));
    let previewed = super::preview_with(
        &log,
        &request(selector.clone(), OnConflict::IncludeLater, None),
    )
    .unwrap_err();
    let applied = undo_op(&log, 1, OnConflict::IncludeLater).unwrap_err();
    assert_eq!(previewed.code, ErrorCode::LogConflict);
    assert_eq!(previewed.message, applied.message);
    let reported = super::preview_with(&log, &request(selector, OnConflict::Report, None)).unwrap();
    assert_eq!(reported.conflicts.len(), 1);
}

/// Checks that on conflict report lists conflicts and ready programs.
#[test]
fn on_conflict_report_lists_conflicts_and_ready_programs() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"x").commit();
    log.put("/home/user/a", b"y");
    let error = undo_op(&log, 1, OnConflict::Report).unwrap_err();
    assert!(error.fix.contains(&"undo 1 on_conflict: force".to_owned()));
    // The file was changed outside the log: `include_later` has no later
    // entry to undo and would fail with the same conflict.
    assert!(
        !error
            .fix
            .contains(&"undo 1 on_conflict: include_later".to_owned())
    );
    let again = undo_op(&log, 1, OnConflict::IncludeLater).unwrap_err();
    assert_eq!(again.code, ErrorCode::LogConflict);
    let file = undo(
        &log,
        &request(
            UndoSelector::File {
                path: abs("/home/user/a"),
                since: Some(Since::Op(OpId(0))),
            },
            OnConflict::Report,
            None,
        ),
    )
    .unwrap_err();
    assert_eq!(
        file.fix,
        [format!(
            "undo file: \"{}\" since: 0 on_conflict: force",
            nurt_testkit::paths::abs("/home/user/a")
        )]
    );
}

/// Checks that `on_conflict: partial` fails on a difference with a message that
/// states that partial decides only released items, and changes nothing.
#[test]
fn on_conflict_partial_names_its_scope_when_a_file_differs_from_the_log() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"x").commit();
    log.put("/home/user/a", b"y");
    let error = undo_op(&log, 1, OnConflict::Partial).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    assert!(
        error
            .message
            .contains("applies only to items released for space"),
        "{}",
        error.message
    );
    assert!(error.fix.contains(&"undo 1 on_conflict: force".to_owned()));
    assert_eq!(log.get("/home/user/a"), file(b"y"));
}

/// Checks that on conflict force keeps current content in the undo entry.
#[test]
fn on_conflict_force_keeps_current_content_in_the_undo_entry() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"x").commit();
    log.put("/home/user/a", b"y");
    let outcome = undo_op(&log, 1, OnConflict::Force).unwrap();
    assert_eq!(outcome.forced.len(), 1);
    assert_eq!(log.get("/home/user/a"), None);
    redo_entry(&log, Some(outcome.entry.0), None).unwrap();
    assert_eq!(log.get("/home/user/a"), file(b"y"));
}

/// Checks that on conflict include later undoes later entries transitively newest first.
#[test]
fn on_conflict_include_later_undoes_later_entries_transitively_newest_first() {
    let log = TestLog::new();
    log.put("/home/user/a", b"0");
    log.op(None).write("/home/user/a", b"1").commit();
    log.op(None)
        .write("/home/user/a", b"2")
        .create("/home/user/b", b"b")
        .commit();
    log.op(None).write("/home/user/b", b"b2").commit();
    log.op(None).create("/home/user/c", b"c").commit();
    let outcome = undo_op(&log, 1, OnConflict::IncludeLater).unwrap();
    assert_eq!(outcome.sources, [OpId(3), OpId(2), OpId(1)]);
    assert_eq!(log.get("/home/user/a"), file(b"0"));
    assert_eq!(log.get("/home/user/b"), None);
    assert_eq!(log.get("/home/user/c"), file(b"c"));
}

/// Checks that on conflict include later with expiring later entry changes nothing.
#[test]
fn on_conflict_include_later_with_expiring_later_entry_changes_nothing() {
    let log = TestLog::new();
    log.put("/home/user/a", b"0");
    log.op(None).write("/home/user/a", b"1").commit();
    log.op(None).write("/home/user/a", b"2").commit();
    log.set_state(OpId(2), EntryState::Expiring);
    let snapshot = log.snapshot();
    let error = undo_op(&log, 1, OnConflict::IncludeLater).unwrap_err();
    assert_eq!(error.code, ErrorCode::TrashExpired);
    assert_eq!(error.details["expired"], serde_json::json!([2]));
    assert_eq!(log.snapshot(), snapshot);
}

/// Checks that on conflict abort reports only the abort.
#[test]
fn on_conflict_abort_reports_only_the_abort() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"x").commit();
    log.op(None).create("/home/user/b", b"x").commit();
    log.put("/home/user/a", b"y");
    let error = undo_op(&log, 1, OnConflict::Abort).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    assert_eq!(error.problem.as_deref(), Some("aborted"));
    assert!(!error.details.contains_key("conflicts"));
    undo_op(&log, 2, OnConflict::Abort).unwrap();
    assert_eq!(log.get("/home/user/b"), None);
}

/// Checks that undo partial entry follows on conflict.
#[test]
fn undo_partial_entry_follows_on_conflict() {
    let setup = || {
        let log = TestLog::new();
        log.op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        log.release_item(OpId(1), 1);
        log
    };
    for mode in [
        OnConflict::Report,
        OnConflict::Abort,
        OnConflict::IncludeLater,
    ] {
        let log = setup();
        let snapshot = log.snapshot();
        let error = undo_op(&log, 1, mode).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogPartial);
        assert_eq!(
            error.details["unavailable"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(log.snapshot(), snapshot);
    }
    for mode in [OnConflict::Partial, OnConflict::Force] {
        let log = setup();
        let outcome = undo_op(&log, 1, mode).unwrap();
        assert_eq!(outcome.unavailable, [fs_path("/home/user/b")]);
        assert_eq!(log.get("/home/user/a"), None);
        assert_eq!(log.get("/home/user/b"), file(b"b"));
        assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
    }
}

/// Checks that undo to undoes the range newest first in one entry.
#[test]
fn undo_to_undoes_the_range_newest_first_in_one_entry() {
    let log = TestLog::new();
    for name in ["a", "b", "c"] {
        log.op(None)
            .create(&format!("/home/user/{name}"), b"x")
            .commit();
    }
    let outcome = undo(
        &log,
        &request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: false,
            },
            OnConflict::Report,
            None,
        ),
    )
    .unwrap();
    assert_eq!(outcome.sources, [OpId(3), OpId(2)]);
    let entry = log.entry(outcome.entry);
    assert_eq!(entry.undo_of, [OpId(3), OpId(2)]);
    assert_eq!(entry.scope, Some(UndoScope::To));
    assert_eq!(log.get("/home/user/a"), file(b"x"));
    assert_eq!(
        (log.get("/home/user/b"), log.get("/home/user/c")),
        (None, None)
    );
    assert_eq!(log.entry(OpId(2)).state, EntryState::Undone);
}

/// Checks that undo to with conflict in the middle changes nothing.
#[test]
fn undo_to_with_conflict_in_the_middle_changes_nothing() {
    let log = TestLog::new();
    for name in ["a", "b", "c"] {
        log.op(None)
            .create(&format!("/home/user/{name}"), b"x")
            .commit();
    }
    log.put("/home/user/b", b"edited");
    let snapshot = log.snapshot();
    let to = request(
        UndoSelector::To {
            after: OpId(1),
            all_sessions: false,
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(code(undo(&log, &to)), ErrorCode::LogConflict);
    assert_eq!(log.snapshot(), snapshot);
    let forced = request(
        UndoSelector::To {
            after: OpId(1),
            all_sessions: false,
        },
        OnConflict::IncludeLater,
        None,
    );
    assert_eq!(code(undo(&log, &forced)), ErrorCode::LogConflict);
}

/// Checks that undo to skips other sessions unless all sessions.
#[test]
fn undo_to_skips_other_sessions_unless_all_sessions() {
    let setup = || {
        let log = TestLog::new();
        log.op(Some("a")).create("/home/user/a", b"a").commit();
        log.op(Some("b")).create("/home/user/b", b"b").commit();
        log.op(Some("a")).create("/home/user/c", b"c").commit();
        log
    };
    let log = setup();
    let own = request(
        UndoSelector::To {
            after: OpId(1),
            all_sessions: false,
        },
        OnConflict::Report,
        Some("a"),
    );
    let outcome = undo(&log, &own).unwrap();
    assert_eq!(
        outcome.skipped.iter().map(|s| s.op).collect::<Vec<_>>(),
        [OpId(2)]
    );
    assert_eq!(log.get("/home/user/b"), file(b"b"));
    assert_eq!(log.get("/home/user/c"), None);
    let log = setup();
    let all = request(
        UndoSelector::To {
            after: OpId(1),
            all_sessions: true,
        },
        OnConflict::Report,
        Some("a"),
    );
    let outcome = undo(&log, &all).unwrap();
    assert!(outcome.skipped.is_empty());
    assert_eq!(log.get("/home/user/b"), None);
}

/// Checks that undo to with expired entry in the range reports expired.
#[test]
fn undo_to_with_expired_entry_in_the_range_reports_expired() {
    let log = TestLog::new();
    for name in ["a", "b", "c"] {
        log.op(None)
            .create(&format!("/home/user/{name}"), b"x")
            .commit();
    }
    log.expire(OpId(2));
    let snapshot = log.snapshot();
    let error = undo(
        &log,
        &request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: false,
            },
            OnConflict::Force,
            None,
        ),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::TrashExpired);
    assert_eq!(error.details["expired"], serde_json::json!([2]));
    assert_eq!(log.snapshot(), snapshot);
}

/// Checks that undo to skips undo pairs and undoes redo inside the range.
#[test]
fn undo_to_skips_undo_pairs_and_undoes_redo_inside_the_range() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    log.op(None).create("/home/user/b", b"b").commit();
    undo_op(&log, 2, OnConflict::Report).unwrap();
    let to = request(
        UndoSelector::To {
            after: OpId(1),
            all_sessions: false,
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(code(undo(&log, &to)), ErrorCode::LogNoop);
    redo_entry(&log, Some(3), None).unwrap();
    assert_eq!(log.get("/home/user/b"), file(b"b"));
    let outcome = undo(&log, &to).unwrap();
    assert_eq!(outcome.sources, [OpId(4)]);
    assert_eq!(log.get("/home/user/b"), None);
    assert_eq!(log.get("/home/user/a"), file(b"a"));
}

/// Builds a test log in which `/home/user/a` and `/home/user/c` are created and then `a` is rewritten.
fn file_history() -> TestLog {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"1")
        .create("/home/user/c", b"c")
        .commit();
    log.op(None).write("/home/user/a", b"2").commit();
    log.op(None)
        .write("/home/user/a", b"3")
        .create("/home/user/d", b"d")
        .commit();
    log
}

/// Checks that undo file restores state before oldest entry and leaves other targets.
#[test]
fn undo_file_restores_state_before_oldest_entry_and_leaves_other_targets() {
    let log = file_history();
    let outcome = undo(
        &log,
        &request(
            UndoSelector::File {
                path: abs("/home/user/a"),
                since: None,
            },
            OnConflict::Report,
            None,
        ),
    )
    .unwrap();
    assert_eq!(outcome.scope, UndoScope::File);
    assert_eq!(outcome.sources, [OpId(3), OpId(2), OpId(1)]);
    assert_eq!(log.get("/home/user/a"), None);
    assert_eq!(log.get("/home/user/c"), file(b"c"));
    assert_eq!(log.get("/home/user/d"), file(b"d"));
    assert_eq!(log.entry(OpId(1)).state, EntryState::Partial);
    assert_eq!(log.entry(OpId(2)).state, EntryState::Undone);
    assert_eq!(log.entry(OpId(3)).state, EntryState::Partial);
    assert_eq!(log.entry(OpId(1)).items[0].undone_by, Some(outcome.entry));
}

/// Checks that undo file since operation or instant.
#[test]
fn undo_file_since_operation_or_instant() {
    let log = file_history();
    let since_op = request(
        UndoSelector::File {
            path: abs("/home/user/a"),
            since: Some(Since::Op(OpId(1))),
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(undo(&log, &since_op).unwrap().sources, [OpId(3), OpId(2)]);
    assert_eq!(log.get("/home/user/a"), file(b"1"));
    let log = file_history();
    let instant = log.entry(OpId(3)).time;
    let since_time = request(
        UndoSelector::File {
            path: abs("/home/user/a"),
            since: Some(Since::Time(instant)),
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(undo(&log, &since_time).unwrap().sources, [OpId(3)]);
    assert_eq!(log.get("/home/user/a"), file(b"2"));
    log.expire(OpId(1));
    let expired = request(
        UndoSelector::File {
            path: abs("/home/user/a"),
            since: Some(Since::Op(OpId(0))),
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(code(undo(&log, &expired)), ErrorCode::TrashExpired);
    let untouched = request(
        UndoSelector::File {
            path: abs("/home/user/none"),
            since: None,
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(code(undo(&log, &untouched)), ErrorCode::LogNoop);
}

/// Checks that undo paths undoes selected items until the entry is undone.
#[test]
fn undo_paths_undoes_selected_items_until_the_entry_is_undone() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/b", b"b")
        .create("/home/user/c", b"c")
        .commit();
    let first = undo(
        &log,
        &request(
            UndoSelector::Paths {
                op: OpId(1),
                paths: vec![fs_path("/home/user/a")],
            },
            OnConflict::Report,
            None,
        ),
    )
    .unwrap();
    assert_eq!(first.scope, UndoScope::Paths);
    assert_eq!(log.get("/home/user/a"), None);
    assert_eq!(log.get("/home/user/b"), file(b"b"));
    assert_eq!(log.entry(OpId(1)).state, EntryState::Partial);
    assert_eq!(log.entry(OpId(1)).items[0].undone_by, Some(first.entry));
    let again = request(
        UndoSelector::Paths {
            op: OpId(1),
            paths: vec![fs_path("/home/user/a")],
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(code(undo(&log, &again)), ErrorCode::LogNoop);
    let rest = vec![fs_path("/home/user/b"), fs_path("/home/user/c")];
    undo(
        &log,
        &request(
            UndoSelector::Paths {
                op: OpId(1),
                paths: rest,
            },
            OnConflict::Report,
            None,
        ),
    )
    .unwrap();
    assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
    let whole = undo_op(&log, 1, OnConflict::Report).unwrap_err();
    assert_eq!(whole.code, ErrorCode::LogNoop);
}

/// Covers the case: undo of paths whose changes are already undone reports
/// the paths, and the state of the operation that is only partly undone.
#[test]
fn undo_paths_already_undone_reports_the_partial_state_of_the_entry() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/b", b"b")
        .commit();
    let paths = request(
        UndoSelector::Paths {
            op: OpId(1),
            paths: vec![fs_path("/home/user/a")],
        },
        OnConflict::Report,
        None,
    );
    undo(&log, &paths).unwrap();
    let error = undo(&log, &paths).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop);
    assert_eq!(error.problem.as_deref(), Some("already_undone"));
    assert_eq!(
        error.details.get("state"),
        Some(&serde_json::json!("partial"))
    );
    assert!(
        !error.message.contains("operation 1 is already undone"),
        "{}",
        error.message
    );
    assert_eq!(log.entry(OpId(1)).state, EntryState::Partial);
}

/// Checks that undo paths checks only selected items.
#[test]
fn undo_paths_checks_only_selected_items() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/b", b"b")
        .commit();
    log.put("/home/user/b", b"edited");
    undo(
        &log,
        &request(
            UndoSelector::Paths {
                op: OpId(1),
                paths: vec![fs_path("/home/user/a")],
            },
            OnConflict::Report,
            None,
        ),
    )
    .unwrap();
    let unknown = request(
        UndoSelector::Paths {
            op: OpId(1),
            paths: vec![fs_path("/home/user/z")],
        },
        OnConflict::Report,
        None,
    );
    let error = undo(&log, &unknown).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop);
    assert_eq!(error.problem.as_deref(), Some("path_not_in_operation"));
    assert_eq!(error.sample, [nurt_testkit::paths::abs("/home/user/z")]);
}

/// Checks that undo entry manifest records sources scope and step.
#[test]
fn undo_entry_manifest_records_sources_scope_and_step() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/b", b"b")
        .commit();
    let seq = log.seq();
    let outcome = undo_op(&log, 1, OnConflict::Report).unwrap();
    assert_eq!(log.seq(), seq + 1);
    assert_eq!(log.last_plan_counts_as_step(), Some(true));
    let entry = log.entry(outcome.entry);
    assert_eq!(entry.kind, OpKind::undo());
    assert_eq!(entry.undo_of, [OpId(1)]);
    assert_eq!(entry.scope, Some(UndoScope::Op));
    let sources: Vec<_> = entry.items.iter().map(|item| item.source).collect();
    assert_eq!(
        sources,
        [
            Some(ItemSource {
                op: OpId(1),
                index: TargetIndex(1)
            }),
            Some(ItemSource {
                op: OpId(1),
                index: TargetIndex(0)
            }),
        ]
    );
    assert_eq!(outcome.restored.len(), 2);
}

/// Checks that redo selects latest undo of the session.
#[test]
fn redo_selects_latest_undo_of_the_session() {
    let log = TestLog::new();
    log.op(Some("a")).create("/home/user/a", b"a").commit();
    log.op(Some("b")).create("/home/user/b", b"b").commit();
    undo(
        &log,
        &request(UndoSelector::Last, OnConflict::Report, Some("a")),
    )
    .unwrap();
    undo(
        &log,
        &request(UndoSelector::Last, OnConflict::Report, Some("b")),
    )
    .unwrap();
    let outcome = redo_entry(&log, None, Some("a")).unwrap();
    assert_eq!(outcome.sources, [OpId(3)]);
    assert_eq!(log.entry(outcome.entry).redo_of, Some(OpId(3)));
    assert_eq!(log.get("/home/user/a"), file(b"a"));
    assert_eq!(log.get("/home/user/b"), None);
    assert_eq!(code(redo_entry(&log, None, Some("c"))), ErrorCode::LogNoop);
}

/// Checks that redo of file scope restores only its items.
#[test]
fn redo_of_file_scope_restores_only_its_items() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/c", b"c")
        .commit();
    let undone = undo(
        &log,
        &request(
            UndoSelector::File {
                path: abs("/home/user/a"),
                since: None,
            },
            OnConflict::Report,
            None,
        ),
    )
    .unwrap();
    log.remove("/home/user/c");
    redo_entry(&log, Some(undone.entry.0), None).unwrap();
    assert_eq!(log.get("/home/user/a"), file(b"a"));
    assert_eq!(log.get("/home/user/c"), None);
    assert_eq!(log.entry(undone.entry).state, EntryState::Undone);
}

/// Checks that redo is invalidated by a later operation and requires an undo entry.
#[test]
fn redo_is_invalidated_by_a_later_operation_and_requires_an_undo_entry() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    undo_op(&log, 1, OnConflict::Report).unwrap();
    log.op(None).create("/home/user/a", b"new").commit();
    let snapshot = log.snapshot();
    let error = redo_entry(&log, Some(2), None).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    assert_eq!(log.snapshot(), snapshot);
    let not_undo = redo_entry(&log, Some(3), None).unwrap_err();
    assert_eq!(not_undo.problem.as_deref(), Some("not_an_undo"));
}

/// Checks that undo crash at each point leaves the state before the undo.
#[test]
fn undo_crash_at_each_point_leaves_the_state_before_the_undo() {
    let points = [
        (FailPoint::UndoChecked, None),
        (FailPoint::UndoRestored, Some(0)),
        (FailPoint::UndoRestored, Some(1)),
    ];
    for (point, n) in points {
        let log = TestLog::with_failpoints(Box::new(FailOnce::new(point, n, FailAction::Crash)));
        log.put("/home/user/a", b"0");
        log.op(None)
            .write("/home/user/a", b"1")
            .create("/home/user/b", b"b")
            .commit();
        let world = log.world();
        assert_eq!(code(undo_op(&log, 1, OnConflict::Report)), ErrorCode::Io);
        assert_eq!(log.world(), world, "{point:?} {n:?}");
        assert_eq!(log.entry(OpId(1)).state, EntryState::Committed);
        undo_op(&log, 1, OnConflict::Report).unwrap();
        assert_eq!(log.get("/home/user/a"), file(b"0"));
    }
}

/// Checks that undo fault rolls back and reports the error.
#[test]
fn undo_fault_rolls_back_and_reports_the_error() {
    let fault = FailAction::Error(nurt_contracts::fs::FsErrorKind::PermissionDenied);
    let log = TestLog::with_failpoints(Box::new(FailOnce::new(
        FailPoint::UndoRestored,
        Some(0),
        fault,
    )));
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/b", b"b")
        .commit();
    let world = log.world();
    assert_eq!(
        code(undo_op(&log, 1, OnConflict::Report)),
        ErrorCode::Permission
    );
    assert_eq!(log.world(), world);
    log.fail_restore_at(1);
    log.fail_rollback();
    assert_eq!(
        code(undo_op(&log, 1, OnConflict::Report)),
        ErrorCode::RollbackFailed
    );
}

/// Records one bulk operation of `count` targets and checks that undo
/// restores the world byte for byte; returns the durations of the
/// operation and of the undo.
fn bulk(count: usize, kind: &str) -> (Duration, Duration) {
    let log = TestLog::new();
    for n in 0..count {
        log.put(&format!("/home/user/f{n}"), format!("{n}").as_bytes());
    }
    let before = log.world();
    let started = Instant::now();
    let mut builder = log.op(None);
    for n in 0..count {
        let path = format!("/home/user/f{n}");
        builder = match kind {
            "remove" => builder.delete(&path),
            "move" => builder.rename(&path, &format!("/home/user/g{n}")),
            "replace" => builder.write(&path, b"replaced"),
            _ => builder.create(&format!("/home/user/x/e{n}"), b"extracted"),
        };
    }
    let op = builder.commit();
    let operation = started.elapsed();
    let started = Instant::now();
    undo_op(&log, op.0, OnConflict::Report).unwrap();
    let restore = started.elapsed();
    assert_eq!(log.world(), before, "{kind}");
    (operation, restore)
}

/// Covers the case: undo mass operations restore every target.
#[test]
fn undo_mass_operations_restore_every_target() {
    for kind in ["remove", "move", "replace", "extract"] {
        let (_, restore) = bulk(BULK, kind);
        assert!(
            restore < std::time::Duration::from_secs(120),
            "{kind}: the restore took {restore:?}"
        );
    }
}

/// Covers the case: undo mass full scale within six times the operation.
#[test]
#[ignore = "full-scale run"]
fn undo_mass_full_scale_within_six_times_the_operation() {
    for kind in ["remove", "move", "replace", "extract"] {
        let (operation, restore) = bulk(FULL_SCALE, kind);
        assert!(
            restore <= operation * 6,
            "{kind}: {restore:?} > 6 x {operation:?}"
        );
    }
}

/// Checks that undo multi volume entry restores every part.
#[test]
fn undo_multi_volume_entry_restores_every_part() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/media/disk/b", b"b")
        .on_volumes(&[1, 2])
        .commit();
    let outcome = undo_op(&log, 1, OnConflict::Report).unwrap();
    assert_eq!(outcome.restored.len(), 2);
    assert_eq!(
        (log.get("/home/user/a"), log.get("/media/disk/b")),
        (None, None)
    );
}

/// Checks that history no expiry fields.
#[test]
fn history_no_expiry_fields() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    log.op(None).create("/home/user/b", b"b").commit();
    let pinned = pin::pin_with(
        &log,
        &PinRequest {
            ids: vec![OpId(1)],
            release: false,
            until: None,
        },
    )
    .unwrap();
    let outcome = undo_op(&log, 2, OnConflict::Report).unwrap();
    let records = history::history_with(&log, &HistoryQuery::default()).unwrap();
    let details = history::details_with(&log, OpId(1)).unwrap();
    let texts = [
        serde_json::to_string(&records).unwrap(),
        serde_json::to_string(&details).unwrap(),
        serde_json::to_string(&outcome).unwrap(),
        serde_json::to_string(&pinned).unwrap(),
    ];
    for text in texts {
        for forbidden in [
            "deadline",
            "after_seconds",
            "after_ops",
            "expires",
            "until",
            "remaining",
        ] {
            assert!(!text.contains(forbidden), "{forbidden} in {text}");
        }
    }
}

/// Checks that rollback committed restores and marks the source.
#[test]
fn rollback_committed_restores_and_marks_the_source() {
    let log = TestLog::new();
    log.put("/home/user/a", b"0");
    log.op(None).write("/home/user/a", b"1").commit();
    let outcome = rollback_committed(&log, OpId(1), RollbackReason::VerifyFailed).unwrap();
    assert_eq!(outcome.sources, [OpId(1)]);
    assert_eq!(log.get("/home/user/a"), file(b"0"));
    assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
    assert_eq!(log.entry(outcome.entry).undo_of, [OpId(1)]);
    let last = request(UndoSelector::Last, OnConflict::Report, None);
    assert_eq!(code(undo(&log, &last)), ErrorCode::LogNoop);
    assert_eq!(
        code(rollback_committed(
            &log,
            OpId(1),
            RollbackReason::ValidateFailed
        )),
        ErrorCode::LogNoop
    );
    assert_eq!(
        code(rollback_committed(&log, OpId(9), RollbackReason::Cancelled)),
        ErrorCode::LogNoop
    );
}

/// Checks that rollback committed reports items not restored.
#[test]
fn rollback_committed_reports_items_not_restored() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    log.fail_restore_at(0);
    let error = rollback_committed(&log, OpId(1), RollbackReason::TargetFailed).unwrap_err();
    assert_eq!(error.code, ErrorCode::RollbackFailed);
    assert_eq!(error.details["failed"].as_array().map(Vec::len), Some(1));
    log.op(None).external_only().commit();
    assert_eq!(
        code(rollback_committed(
            &log,
            OpId(2),
            RollbackReason::VerifyFailed
        )),
        ErrorCode::LogNoop
    );
}

/// Checks that concurrent undo of one entry restores once.
#[test]
fn concurrent_undo_of_one_entry_restores_once() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/b", b"b")
        .commit();
    let results: Vec<Result<UndoOutcome>> = std::thread::scope(|scope| {
        let first = scope.spawn(|| undo_op(&log, 1, OnConflict::Report));
        let second = scope.spawn(|| undo_op(&log, 1, OnConflict::Report));
        vec![first.join().unwrap(), second.join().unwrap()]
    });
    let succeeded = results.iter().filter(|result| result.is_ok()).count();
    assert_eq!(succeeded, 1);
    for result in results.iter().filter_map(|result| result.as_ref().err()) {
        assert!(
            matches!(
                result.code,
                ErrorCode::LogNoop | ErrorCode::Stale | ErrorCode::LogConflict
            ),
            "{result:?}"
        );
    }
    assert_eq!(
        (log.get("/home/user/a"), log.get("/home/user/b")),
        (None, None)
    );
    assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
}

/// Builds the manifest of the operation with the targets.
fn manifest(op: u64, targets: Vec<TargetRecord>) -> Manifest {
    let time = WallTime::from_unix_nanos(5);
    Manifest {
        v: FORMAT_VERSION,
        op: OpId(op),
        uuid: uuid::Uuid::nil(),
        time,
        time_basis: ClockStamp {
            wall: time,
            boot: BootId("boot".to_owned()),
            since_boot_with_suspend: Duration::ZERO,
            since_boot_active: Duration::ZERO,
        },
        kind: OpKind::undo(),
        session: None,
        account: None,
        ast_hash: hash_of(b"program"),
        ast: serde_json::Value::Null,
        corrections: Vec::new(),
        bulk: false,
        counts_as_step: true,
        targets,
        parts: vec![
            PartRef {
                vol: volume(1),
                dir: abs("/home/user/nurt.trash"),
            },
            PartRef {
                vol: volume(2),
                dir: abs("/media/disk/nurt.trash"),
            },
        ],
        bytes_held: 0,
        irreversible: Vec::new(),
        notable: Vec::new(),
        exempt: Vec::new(),
        expires: None,
        undo_of: vec![OpId(3)],
        redo_of: None,
        scope: Some(UndoScope::Paths),
        items: Vec::new(),
        integrity: Integrity::default(),
    }
}

/// Builds the target record with the index and the path.
fn record(index: u32, path: &str) -> TargetRecord {
    TargetRecord {
        index: TargetIndex(index),
        path: fs_path(path),
        action: TargetAction::Modify,
        role: TargetRole::Whole,
        before: BeforeRecord {
            exists: true,
            kind: Some(FileKind::File),
            size: Some(1),
            mode: Some(0o644),
            uid: None,
            gid: None,
            modified_ns: None,
            hash: Some(hash_of(b"x")),
            links: Some(1),
            file_id: None,
            store: PreserveMode::Exchange,
            blob: None,
            meta: None,
            inline: None,
        },
        replaced: None,
        after: Some(AfterRecord {
            exists: true,
            kind: Some(FileKind::File),
            size: Some(4),
            mode: Some(0o644),
            hash: Some(hash_of(b"yyyy")),
            modified_ns: None,
            content: None,
        }),
        in_place: false,
        bytes_held: 1,
        irreversible: None,
        notable: Vec::new(),
    }
}

/// Checks that entry from parts joins manifests states and item states.
#[test]
fn entry_from_parts_joins_manifests_states_and_item_states() {
    let mut first = manifest(7, vec![record(0, "/home/user/a")]);
    first.items = vec![
        ItemRef {
            op: OpId(3),
            index: TargetIndex(4),
            path: fs_path("/home/user/a"),
        },
        ItemRef {
            op: OpId(3),
            index: TargetIndex(5),
            path: fs_path("/media/disk/b"),
        },
    ];
    first.integrity.manifest_sha256 = Some(hash_of(b"manifest"));
    let mut second = first.clone();
    second.targets = vec![record(1, "/media/disk/b")];
    let released = Items {
        items: vec![ItemState {
            index: TargetIndex(1),
            released: true,
            undone_by: None,
        }],
    };
    let parts = vec![
        (
            first,
            StateRecord::new(EntryState::Committed),
            Items { items: Vec::new() },
        ),
        (second, StateRecord::new(EntryState::Partial), released),
    ];
    let entry = LogEntry::from_parts(&parts).unwrap();
    assert_eq!(entry.state, EntryState::Partial);
    assert_eq!(entry.files, 2);
    assert_eq!(entry.bytes, 8);
    assert_eq!(entry.volumes, [volume(1), volume(2)]);
    assert_eq!(entry.manifest_hash, hash_of(b"manifest"));
    assert_eq!(
        entry.items[1].source,
        Some(ItemSource {
            op: OpId(3),
            index: TargetIndex(5)
        })
    );
    assert!(entry.items[1].released && !entry.items[0].released);
    assert!(LogEntry::from_parts(&[]).is_none());
}

/// Checks that view finds items of parts stored out of index order.
#[test]
fn view_finds_items_of_parts_stored_out_of_index_order() {
    let first = manifest(7, vec![record(1, "/home/user/b")]);
    let mut second = first.clone();
    second.targets = vec![record(0, "/home/user/a")];
    let committed = || StateRecord::new(EntryState::Committed);
    let parts = vec![
        (first, committed(), Items { items: Vec::new() }),
        (second, committed(), Items { items: Vec::new() }),
    ];
    let entry = LogEntry::from_parts(&parts).unwrap();
    let view = super::View::from_entries(vec![entry.clone()]);
    let path_of = |index: u32| {
        view.item(&entry, TargetIndex(index))
            .map(|item| item.target.path.clone())
    };
    assert_eq!(path_of(0), Some(fs_path("/home/user/a")));
    assert_eq!(path_of(1), Some(fs_path("/home/user/b")));
    assert_eq!(path_of(2), None);
}

/// Checks that apply source updates completes an interrupted update idempotently.
#[test]
fn apply_source_updates_completes_an_interrupted_update_idempotently() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/b", b"b")
        .commit();
    let mut undo_entry = manifest(7, vec![record(0, "/home/user/a")]);
    undo_entry.items = vec![ItemRef {
        op: OpId(1),
        index: TargetIndex(0),
        path: fs_path("/home/user/a"),
    }];
    apply_source_updates(&log, &undo_entry).unwrap();
    let once = log.entry(OpId(1));
    apply_source_updates(&log, &undo_entry).unwrap();
    assert_eq!(log.entry(OpId(1)), once);
    assert_eq!(once.state, EntryState::Partial);
    assert_eq!(once.items[0].undone_by, Some(OpId(7)));
    assert_eq!(once.items[1].undone_by, None);
    undo_entry.items.push(ItemRef {
        op: OpId(1),
        index: TargetIndex(1),
        path: fs_path("/home/user/b"),
    });
    undo_entry.scope = None;
    apply_source_updates(&log, &undo_entry).unwrap();
    assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
}

/// Checks that net applied ends a chain of sources that loops.
#[test]
fn net_applied_ends_a_chain_of_sources_that_loops() {
    let log = TestLog::new();
    let op = log.op(None).create("/home/user/a", b"a").commit();
    let mut entry = log.entry(op);
    entry.items[0].source = Some(ItemSource {
        op,
        index: TargetIndex(0),
    });
    let view = super::View::from_entries(vec![entry.clone()]);
    assert!(!super::net_applied(
        &view,
        &entry.items[0],
        super::Bound::All
    ));
}

/// Checks that net applied counts the sources inside the range.
#[test]
fn net_applied_counts_the_sources_inside_the_range() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    undo_op(&log, 1, OnConflict::Report).unwrap();
    redo_entry(&log, Some(2), None).unwrap();
    let entries: Vec<LogEntry> = (1..=3).map(|op| log.entry(OpId(op))).collect();
    let view = super::View::from_entries(entries.clone());
    let item = |op: usize| &entries[op - 1].items[0];
    assert!(super::net_applied(&view, item(1), super::Bound::All));
    assert!(!super::net_applied(&view, item(2), super::Bound::All));
    assert!(super::net_applied(&view, item(3), super::Bound::All));
    let after_first = super::Bound::After(OpId(1));
    assert!(super::net_applied(&view, item(2), after_first));
    assert!(!super::net_applied(&view, item(3), after_first));
}

/// Covers the case: quoted escapes backslashes and quotes and keeps multi byte text.
#[test]
fn quoted_escapes_backslashes_and_quotes_and_keeps_multi_byte_text() {
    assert_eq!(super::quoted("a\"b\\c"), "\"a\\\"b\\\\c\"");
    assert_eq!(super::quoted(""), "\"\"");
    assert_eq!(super::quoted("zażółć/ü"), "\"zażółć/ü\"");
}

/// Covers the case: path list of a selection names file paths only.
#[test]
fn path_list_of_a_selection_names_file_paths_only() {
    assert_eq!(
        super::fs_path_list(&[fs_path("/home/user/a"), fs_path("/home/user/b")]),
        Some(format!(
            "\"{}\", \"{}\"",
            nurt_testkit::paths::abs("/home/user/a"),
            nurt_testkit::paths::abs("/home/user/b")
        ))
    );
    assert_eq!(
        super::fs_path_list(&[fs_path("/home/user/a"), value_path("PATH")]),
        None
    );
    assert_eq!(super::fs_path_list(&[]), Some(String::new()));
}

/// Checks that rollback reasons map to the cause of the undone entry.
#[test]
fn rollback_reasons_map_to_the_cause_of_the_undone_entry() {
    use nurt_contracts::log::UndoneCause;

    assert_eq!(
        super::cause_of(RollbackReason::VerifyFailed),
        UndoneCause::VerifyFailed
    );
    assert_eq!(
        super::cause_of(RollbackReason::ValidateFailed),
        UndoneCause::ValidateFailed
    );
    assert_eq!(
        super::cause_of(RollbackReason::Cancelled),
        UndoneCause::RolledBack
    );
}

/// Checks that undo of a rename reports a recreated source and a changed destination.
#[test]
fn undo_of_a_rename_reports_a_recreated_source_and_a_changed_destination() {
    let recreated = TestLog::new();
    recreated.put("/home/user/r", b"r");
    let op = recreated
        .op(None)
        .rename("/home/user/r", "/home/user/s")
        .commit();
    recreated.put("/home/user/r", b"new");
    let error = undo_op(&recreated, op.0, OnConflict::Report).unwrap_err();
    assert_eq!(conflict_kinds(&error), ["created"]);
    assert_eq!(recreated.get("/home/user/r"), file(b"new"));

    let changed = TestLog::new();
    changed.put("/home/user/r", b"r");
    let op = changed
        .op(None)
        .rename("/home/user/r", "/home/user/s")
        .commit();
    changed.put("/home/user/s", b"x");
    let error = undo_op(&changed, op.0, OnConflict::Report).unwrap_err();
    assert_eq!(conflict_kinds(&error), ["modified"]);
    assert_eq!(changed.get("/home/user/s"), file(b"x"));
}

/// Checks that on conflict force undoes over a later entry.
#[test]
fn on_conflict_force_undoes_over_a_later_entry() {
    let log = TestLog::new();
    log.put("/home/user/a", b"0");
    log.op(None).write("/home/user/a", b"1").commit();
    log.op(None).write("/home/user/a", b"2").commit();
    let outcome = undo_op(&log, 1, OnConflict::Force).unwrap();
    assert_eq!(outcome.forced.len(), 1);
    assert_eq!(log.get("/home/user/a"), file(b"0"));
    assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
    assert_eq!(log.entry(OpId(2)).state, EntryState::Committed);
}

/// Checks that undo to reports a corrupt entry of the range.
#[test]
fn undo_to_reports_a_corrupt_entry_of_the_range() {
    let log = TestLog::new();
    for name in ["a", "b", "c"] {
        log.op(None)
            .create(&format!("/home/user/{name}"), b"x")
            .commit();
    }
    log.set_state(OpId(2), EntryState::Corrupt);
    let snapshot = log.snapshot();
    let to = request(
        UndoSelector::To {
            after: OpId(1),
            all_sessions: false,
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(code(undo(&log, &to)), ErrorCode::TrashCorrupt);
    assert_eq!(log.snapshot(), snapshot);
}

/// Checks that undo to without newer entries reports noop.
#[test]
fn undo_to_without_newer_entries_reports_noop() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    let to = request(
        UndoSelector::To {
            after: OpId(1),
            all_sessions: false,
        },
        OnConflict::Report,
        None,
    );
    assert_eq!(code(undo(&log, &to)), ErrorCode::LogNoop);
    assert_eq!(log.get("/home/user/a"), file(b"a"));
}

/// Checks that undo file reports a corrupt entry only when it touched the file.
#[test]
fn undo_file_reports_a_corrupt_entry_only_when_it_touched_the_file() {
    let select_a = || {
        request(
            UndoSelector::File {
                path: abs("/home/user/a"),
                since: None,
            },
            OnConflict::Report,
            None,
        )
    };
    let other = TestLog::new();
    other.op(None).create("/home/user/a", b"a").commit();
    other.op(None).create("/home/user/b", b"b").commit();
    other.set_state(OpId(2), EntryState::Corrupt);
    assert_eq!(undo(&other, &select_a()).unwrap().sources, [OpId(1)]);
    assert_eq!(other.get("/home/user/a"), None);

    let touching = TestLog::new();
    touching.op(None).create("/home/user/a", b"a").commit();
    touching.op(None).create("/home/user/b", b"b").commit();
    touching.set_state(OpId(1), EntryState::Corrupt);
    assert_eq!(code(undo(&touching, &select_a())), ErrorCode::TrashCorrupt);
    assert_eq!(touching.get("/home/user/a"), file(b"a"));
}

/// Checks that rollback committed rejects an entry that is not committed.
#[test]
fn rollback_committed_rejects_an_entry_that_is_not_committed() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    log.set_state(OpId(1), EntryState::Partial);
    assert_eq!(
        code(rollback_committed(
            &log,
            OpId(1),
            RollbackReason::VerifyFailed
        )),
        ErrorCode::LogNoop
    );
    assert_eq!(log.get("/home/user/a"), file(b"a"));
}

/// Checks that paths conflict offers ready programs with quoted paths.
#[test]
fn paths_conflict_offers_ready_programs_with_quoted_paths() {
    let log = TestLog::new();
    log.op(None)
        .create("/home/user/a", b"a")
        .create("/home/user/b", b"b")
        .commit();
    log.put("/home/user/a", b"y");
    let error = undo(
        &log,
        &request(
            UndoSelector::Paths {
                op: OpId(1),
                paths: vec![fs_path("/home/user/a")],
            },
            OnConflict::Report,
            None,
        ),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    // A file changed outside the log is not an operation of the log, so
    // `include_later` would fail with the same conflict and is not offered.
    assert_eq!(
        error.fix,
        [format!(
            "undo 1 paths: [\"{}\"] on_conflict: force",
            nurt_testkit::paths::abs("/home/user/a")
        )]
    );
}

/// Checks that redo of an expired or unknown undo entry is refused.
#[test]
fn redo_of_an_expired_or_unknown_undo_entry_is_refused() {
    let log = TestLog::new();
    log.op(None).create("/home/user/a", b"a").commit();
    undo_op(&log, 1, OnConflict::Report).unwrap();
    log.expire(OpId(2));
    assert_eq!(
        code(redo_entry(&log, Some(2), None)),
        ErrorCode::TrashExpired
    );
    assert_eq!(code(redo_entry(&log, Some(9), None)), ErrorCode::LogNoop);
    assert_eq!(log.get("/home/user/a"), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
