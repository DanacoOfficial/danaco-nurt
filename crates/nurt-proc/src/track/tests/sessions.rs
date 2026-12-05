// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::tests::sessions
// Responsibility:   Changes of other sessions in a watched directory are left out and counted.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Two sessions write in one watched directory: the list of the run holds
//! only the changes that the journal does not record as operations of the
//! other session, and the other changes are counted.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use nurt_contracts::config::Config;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::journal::{
    BeginRequest, HistoryQuery, ItemDetail, JournalState, JournalStore, LimitsOutcome,
    LimitsRequest, MutationTx, OpId, OperationDetails, OperationRecord, PinOutcome, PinRequest,
    PreserveMode, PurgeOutcome, PurgePlan, PurgeRequest, RecoveryReport, RedoRequest,
    RollbackReason, StatusRequest, SweepReport, TargetAction, TargetPath, UndoOutcome, UndoRequest,
    VolumeSpace,
};

use super::support::{Harness, RecordingTx};
use crate::iface::TrackMode;
use crate::track::sessions::is_shared_directory;

/// Journal store that holds the operations given to it and answers the
/// queries `history` and `details`; the other methods are not used by the
/// change tracker.
#[derive(Default)]
struct FakeJournal {
    entries: Mutex<Vec<Entry>>,
}

/// Number, session and changed paths of one operation.
type Entry = (u64, Option<String>, Vec<PathBuf>);

impl FakeJournal {
    fn record(&self, id: u64, session: &str, paths: &[PathBuf]) {
        self.entries
            .lock()
            .unwrap()
            .push((id, Some(session.to_owned()), paths.to_vec()));
    }
}

fn unused(method: &str) -> Error {
    Error::new(
        ErrorCode::Internal,
        format!("the change tracker does not call `{method}`"),
    )
}

impl JournalStore for FakeJournal {
    fn recover(&self) -> Result<RecoveryReport> {
        Err(unused("recover"))
    }

    fn begin(&self, _request: BeginRequest) -> Box<dyn MutationTx + '_> {
        panic!("the change tracker does not begin a transaction here");
    }

    fn rollback_committed(&self, _op: OpId, _reason: RollbackReason) -> Result<UndoOutcome> {
        Err(unused("rollback_committed"))
    }

    fn history(&self, query: &HistoryQuery) -> Result<Vec<OperationRecord>> {
        let mut entries: Vec<_> = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, ..)| query.since.is_none_or(|since| *id > since.0))
            .cloned()
            .collect();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        entries.truncate(query.limit.map_or(usize::MAX, |limit| limit as usize));
        Ok(entries
            .into_iter()
            .map(|(id, session, _)| OperationRecord {
                id,
                session,
                ..OperationRecord::default()
            })
            .collect())
    }

    fn details(&self, op: OpId) -> Result<OperationDetails> {
        let entries = self.entries.lock().unwrap();
        let (id, session, paths) = entries
            .iter()
            .find(|(id, ..)| *id == op.0)
            .cloned()
            .ok_or_else(|| unused("details of an unknown entry"))?;
        Ok(OperationDetails {
            record: OperationRecord {
                id,
                session,
                ..OperationRecord::default()
            },
            items: paths
                .iter()
                .map(|path| ItemDetail {
                    path: TargetPath::Fs(AbsPath::new(path).unwrap()),
                    action: TargetAction::Modify,
                    mode: PreserveMode::None,
                    before_hash: None,
                    after_hash: None,
                    undone: false,
                    released: false,
                })
                .collect(),
        })
    }

    fn undo(&self, _request: &UndoRequest) -> Result<UndoOutcome> {
        Err(unused("undo"))
    }

    fn redo(&self, _request: &RedoRequest) -> Result<UndoOutcome> {
        Err(unused("redo"))
    }

    fn pin(&self, _request: &PinRequest) -> Result<PinOutcome> {
        Err(unused("pin"))
    }

    fn purge(&self, _request: &PurgeRequest) -> Result<PurgeOutcome> {
        Err(unused("purge"))
    }

    fn purge_plan(&self, _request: &PurgeRequest) -> Result<PurgePlan> {
        Err(unused("purge_plan"))
    }

    fn status_for(&self, _request: &StatusRequest) -> Result<Vec<JournalState>> {
        Err(unused("status"))
    }

    fn limits(&self, _request: &LimitsRequest) -> Result<LimitsOutcome> {
        Err(unused("limits"))
    }

    fn space(&self, _volume: Option<&AbsPath>) -> Result<Vec<VolumeSpace>> {
        Err(unused("space"))
    }

    fn sweep(&self) -> Result<SweepReport> {
        Err(unused("sweep"))
    }
}

fn harness(journal: &Arc<FakeJournal>) -> Harness {
    let store: Arc<dyn JournalStore> = journal.clone();
    Harness::with_journal(Config::default(), Some(store), Some("session-a"))
}

#[test]
fn changes_recorded_as_operations_of_other_sessions_are_left_out_and_counted() {
    let journal = Arc::new(FakeJournal::default());
    let harness = harness(&journal);
    journal.record(5, "session-b", &[harness.path("older.txt")]);
    let mut tx = RecordingTx::new();
    let spec = harness.spec(TrackMode::Scan);
    let outcome = harness.run(&spec, &mut tx, |harness| {
        harness.write("mine.txt", "program");
        harness.write("theirs.txt", "other session");
        harness.write("dir/inside.txt", "other session");
        journal.record(6, "session-b", &[harness.path("theirs.txt")]);
        journal.record(7, "session-b", &[harness.path("dir")]);
        journal.record(8, "session-a", &[harness.path("mine.txt")]);
    });
    let listed: Vec<String> = harness
        .actions(&outcome)
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(listed, ["mine.txt"]);
    assert_eq!(outcome.other_sessions, 3, "theirs.txt, dir, dir/inside.txt");
    assert!(outcome.shared);
    let warning = outcome
        .notes
        .iter()
        .filter_map(|note| note.detail.as_deref())
        .find(|detail| detail.contains("narrow `watch`"))
        .unwrap();
    assert!(warning.contains("3 changes by other sessions are not shown"));
}

#[test]
fn a_run_without_operations_of_other_sessions_lists_every_change() {
    let journal = Arc::new(FakeJournal::default());
    let harness = harness(&journal);
    journal.record(5, "session-b", &[harness.path("older.txt")]);
    let mut tx = RecordingTx::new();
    let spec = harness.spec(TrackMode::Scan);
    let outcome = harness.run(&spec, &mut tx, |harness| {
        harness.write("one.txt", "1");
        harness.write("two.txt", "2");
        journal.record(6, "session-a", &[harness.path("one.txt")]);
    });
    assert_eq!(outcome.changes.len(), 2);
    assert_eq!(outcome.other_sessions, 0);
    assert!(!outcome.shared);
}

#[test]
fn without_a_journal_every_change_stays_in_the_list() {
    let harness = Harness::new();
    let mut tx = RecordingTx::new();
    let spec = harness.spec(TrackMode::Scan);
    let outcome = harness.run(&spec, &mut tx, |harness| harness.write("a.txt", "1"));
    assert_eq!(outcome.changes.len(), 1);
    assert_eq!(outcome.other_sessions, 0);
}

#[test]
fn the_temporary_directory_of_the_system_is_shared() {
    let temp = Path::new("/tmp");
    assert!(is_shared_directory(temp, &[PathBuf::from("/tmp")]));
    assert!(is_shared_directory(
        Path::new("/var/folders/t"),
        &[PathBuf::from("/var/folders/t")]
    ));
    assert!(is_shared_directory(temp, &[PathBuf::from("/var/tmp")]));
    assert!(!is_shared_directory(temp, &[PathBuf::from("/tmp/work")]));
    assert!(!is_shared_directory(
        temp,
        &[PathBuf::from("/home/user/project")]
    ));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
