// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::prepared
// Responsibility:   State captured before a run and its comparison after the run.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! State captured before a run and its comparison after the run.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use nurt_contracts::error::Result;
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{MutationTx, OpId, PreserveMode};
use nurt_contracts::record::{Preimage as KeptContent, Tracking};
use nurt_contracts::report::{Notable, NotableEntry, Severity};
use nurt_contracts::stage::ExecCtx;

use super::POST_SCAN_MIN;
use super::attribution::Watch;
use super::diff;
use super::disposable::Disposable;
use super::log::Recorder;
use super::preimage::Preimage;
use super::scan::{
    Bound, Racy, ScanLimits, Scope, Snapshot, Stop, expand_created, has_name, refresh, scan,
};
use super::sessions;
use super::watch_events::EventWatch;
use crate::iface::{PreparedScan, TrackOutcome};

/// What the note of the scope adds when the system gives no process of a
/// write: the changes of other processes in the watched directories stay in
/// the list.
const UNATTRIBUTED: &str = "; the system gives no process of a write to this call, so the changes of other processes in these directories are not told apart from the changes of the program";

/// Flag of a changed file below a name of `run.preimage_exclude`.
const FLAG_EXCLUDED: &str = "preimage_excluded";

/// How changes are detected after the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Detection {
    /// Not detected.
    None,
    /// By a second scan.
    Scan,
    /// By file system events, with a second scan when events were lost.
    Events,
}

/// State captured before a run. The job thread that prepares a run also
/// finishes it, so the state never leaves the process.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct State {
    /// Detection mechanism.
    pub(super) detection: Detection,
    /// Scanned directories and files.
    pub(super) roots: Vec<AbsPath>,
    /// Watched directories as reported.
    pub(super) watch: Vec<PathBuf>,
    /// Names excluded from detection.
    pub(super) ignore: Vec<String>,
    /// Entries with an ignored name that existed before the run.
    pub(super) ignored_tops: BTreeSet<PathBuf>,
    /// Names excluded from keeping previous content.
    pub(super) exclude: Vec<String>,
    /// Previous content of watched files was kept within the limits.
    pub(super) preimage_enabled: bool,
    /// Content hashes are compared.
    pub(super) scan_hash: bool,
    /// Racy-entry cutoff of the before-scan, see `Racy::cutoff_ns`.
    pub(super) racy_cutoff_ns: Option<i64>,
    /// Largest file hashed because it is racy, see `Racy::max_bytes`.
    pub(super) racy_max_bytes: u64,
    /// State before the run.
    pub(super) snapshot: Snapshot,
    /// Directories that could not be listed before the run.
    pub(super) denied: u64,
    /// Kept previous content.
    pub(super) preimage: Preimage,
    /// Log operation of the transaction that kept the content.
    pub(super) op: Option<u64>,
    /// Bounds of the scan after the run.
    pub(super) limits: ScanLimits,
    /// End of the time limit of the run.
    pub(super) deadline: Option<Instant>,
    /// Directories on other volumes that were not entered.
    pub(super) foreign: u64,
    /// Why automatic detection was skipped, for the `detection_scope` note.
    pub(super) skipped: Option<String>,
    /// Newest log entry when the run started; `None` when the log
    /// could not be read, so that no change is attributed to other sessions.
    pub(super) log_mark: Option<Option<OpId>>,
}

impl State {
    /// State of a run without detection.
    pub(super) fn inactive(watch: Vec<PathBuf>) -> Self {
        Self {
            detection: Detection::None,
            roots: Vec::new(),
            watch,
            ignore: Vec::new(),
            ignored_tops: BTreeSet::new(),
            exclude: Vec::new(),
            preimage_enabled: false,
            scan_hash: false,
            racy_cutoff_ns: None,
            racy_max_bytes: 0,
            snapshot: Snapshot::new(),
            denied: 0,
            preimage: Preimage::default(),
            op: None,
            limits: ScanLimits::UNLIMITED,
            deadline: None,
            foreign: 0,
            skipped: None,
            log_mark: None,
        }
    }

    /// Returns the scope of the scan for the bound.
    fn scope<'a>(&'a self, bound: &'a Bound) -> Scope<'a> {
        Scope {
            roots: &self.roots,
            ignore: &self.ignore,
            hash: self.scan_hash,
            racy: self.racy_cutoff_ns.map(|cutoff_ns| Racy {
                cutoff_ns,
                max_bytes: self.racy_max_bytes,
                previous: Some(&self.snapshot),
            }),
            bound: Some(bound),
        }
    }

    /// Scope for the helpers that need no bound.
    fn unbounded_scope(&self) -> Scope<'_> {
        Scope {
            roots: &self.roots,
            ignore: &self.ignore,
            hash: self.scan_hash,
            racy: None,
            bound: None,
        }
    }

    /// Flag of a changed file of `path` without kept content.
    fn not_kept(&self, path: &Path) -> Option<&'static str> {
        let excluded = self.unbounded_scope().root_of(path).is_some_and(|root| {
            path.strip_prefix(root)
                .is_ok_and(|relative| has_name(relative, &self.exclude))
        });
        if excluded {
            return Some(FLAG_EXCLUDED);
        }
        if !self.preimage_enabled || self.preimage.unreadable.contains(path) {
            return None;
        }
        self.preimage.shortfall.map(|shortfall| shortfall.flag())
    }

    /// Kind, number of files and bytes of the kept content.
    fn kept_summary(&self) -> (KeptContent, u64, u64) {
        let kept: Vec<_> = self
            .preimage
            .kept
            .values()
            .filter(|kept| kept.mode.is_preserved())
            .collect();
        let entries = u64::try_from(kept.len()).unwrap_or(u64::MAX);
        let bytes = kept.iter().map(|kept| kept.bytes).sum();
        let partial = self.preimage.shortfall.is_some()
            || !self.preimage.unreadable.is_empty()
            || kept.len() < self.preimage.kept.len();
        let summary = if kept.is_empty() {
            KeptContent::None
        } else if partial {
            KeptContent::Partial
        } else if kept.iter().all(|kept| kept.mode == PreserveMode::Clone) {
            KeptContent::Clone
        } else {
            KeptContent::Copy
        };
        (summary, entries, bytes)
    }

    /// Note of the directories in which changes are detected, with the
    /// number of directories that could not be read and the number of those
    /// on other file systems. Both counts are part of this one note, so that
    /// a scan of a large directory does not add a warning of its own.
    fn scope_note(&self, foreign: u64, denied: u64) -> NotableEntry {
        let watched: Vec<String> = self
            .watch
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        let mut detail = format!(
            "changes are detected only in {}; changes elsewhere are not detected and not \
             recorded, so `undo` cannot revert them",
            watched.join(", ")
        );
        if foreign > 0 {
            detail.push_str(&format!(
                "; {foreign} directories on other file systems were not entered"
            ));
        }
        if denied > 0 {
            detail.push_str(&format!("; {denied} unreadable directories were skipped"));
        }
        NotableEntry {
            detail: Some(detail),
            ..NotableEntry::new(Notable::DetectionScope)
        }
    }

    /// Warning that the list of changes may hold changes of other processes,
    /// with the way to narrow it.
    fn shared_note(&self, other_sessions: u64) -> NotableEntry {
        let watched: Vec<String> = self
            .watch
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        let mut detail = format!(
            "{} is shared with other processes: the changes are those observed there while \
             the program ran, not only those the program made, and the list may hold changes \
             of other processes; narrow `watch` to the working directory of the program",
            watched.join(", ")
        );
        if other_sessions > 0 {
            detail.push_str(&format!(
                "; {other_sessions} changes by other sessions are not shown"
            ));
        }
        NotableEntry {
            severity: Severity::Warning,
            detail: Some(detail),
            ..NotableEntry::new(Notable::DetectionScope)
        }
    }

    /// Builds the notes about the tracking.
    fn notes(
        &self,
        tracking: Tracking,
        ignored: u64,
        denied: u64,
        foreign: u64,
    ) -> Vec<NotableEntry> {
        let mut notes = Vec::new();
        if tracking != Tracking::None {
            notes.push(self.scope_note(foreign, denied));
        }
        if ignored > 0 {
            notes.push(NotableEntry {
                count: Some(ignored),
                detail: Some(
                    "changes below names of `run.track_ignore` that existed before the run, \
                     such as `.git`, are not recorded in the log and `undo` does not \
                     revert them"
                        .to_owned(),
                ),
                ..NotableEntry::new(Notable::Ignored)
            });
        }
        notes
    }
}

/// State before a run, with the event watcher when one runs.
#[derive(Debug)]
pub(super) struct Prepared {
    /// Captured state.
    pub(super) state: State,
    /// Event watcher; absent when changes are found by scanning.
    pub(super) watch: Option<EventWatch>,
    /// Watcher of the processes that write the files; absent when the system
    /// does not give them.
    pub(super) attribution: Option<Watch>,
}

/// The outcome of a run whose changes are not detected, with the reason noted.
fn undetected(state: &State, mut outcome: TrackOutcome) -> TrackOutcome {
    if let Some(reason) = &state.skipped {
        outcome.notes.push(NotableEntry {
            severity: Severity::Notice,
            detail: Some(reason.clone()),
            ..NotableEntry::new(Notable::DetectionScope)
        });
    }
    outcome
}

/// Why the scan after a run stopped before it was complete.
fn stop_reason(stop: Stop) -> &'static str {
    match stop {
        Stop::Cancelled => "the execution was cancelled",
        Stop::TimeLimit => "the time limit of the run ended",
        Stop::Budget => "it took longer than the time budget of automatic detection",
        Stop::Entries => "the scope holds more entries than automatic detection accepts",
    }
}

impl PreparedScan for Prepared {
    /// The watched directories, when the changes in them are detected, the
    /// automatic detection was not skipped and the previous content of every
    /// watched file was kept: no shortfall of the budget, the number of entries
    /// or the bytes. Otherwise none, so that a program the run starts records
    /// its own changes.
    fn kept_watch(&self) -> Vec<PathBuf> {
        let state = &self.state;
        let complete = state.detection != Detection::None
            && state.skipped.is_none()
            && state.preimage_enabled
            && state.preimage.shortfall.is_none();
        if complete {
            state.watch.clone()
        } else {
            Vec::new()
        }
    }

    /// Finishes the tracking of a run: finds the changes the program made, either from the events of the watcher or by scanning, leaves out the changes covered by other sessions, records the rest in the transaction `tx` and returns the outcome with its notes.
    ///
    /// # Errors
    ///
    /// Returns an error when the context has no file system or when a change cannot be recorded in the transaction.
    fn finish(self: Box<Self>, ctx: &ExecCtx, tx: &mut dyn MutationTx) -> Result<TrackOutcome> {
        let Self {
            state,
            watch,
            attribution,
        } = *self;
        let (summary, preimage_entries, preimage_bytes) = state.kept_summary();
        let mut outcome = TrackOutcome {
            watch: state.watch.clone(),
            preimage: summary,
            preimage_entries,
            preimage_bytes,
            ..TrackOutcome::default()
        };
        if state.detection == Detection::None {
            return Ok(undetected(&state, outcome));
        }
        let fs = ctx.require_fs()?;
        let grace = Instant::now().checked_add(POST_SCAN_MIN);
        let deadline = match (state.deadline, grace) {
            (Some(deadline), Some(grace)) => Some(deadline.max(grace)),
            (deadline, _) => deadline,
        };
        let bound = Bound::new(state.limits, deadline, ctx.cancel().clone());
        let scope = state.scope(&bound);
        let (after, tracking, ignored, denied, foreign) = match watch.and_then(EventWatch::finish) {
            Some(touched) => {
                let mut after = state.snapshot.clone();
                let ignored = refresh(fs, scope, &mut after, &touched, &state.ignored_tops);
                (
                    after,
                    Tracking::Events,
                    ignored,
                    state.denied,
                    state.foreign,
                )
            }
            None => {
                let mut scanned = scan(fs, scope);
                for top in scanned.ignored_tops.difference(&state.ignored_tops) {
                    expand_created(fs, scope, top, &mut scanned.entries);
                }
                let denied = state.denied.max(scanned.denied);
                (scanned.entries, Tracking::Scan, 0, denied, scanned.foreign)
            }
        };
        if let Some(stop) = bound.stopped() {
            outcome.notes.push(NotableEntry {
                severity: Severity::Warning,
                detail: Some(format!(
                    "changes made by the program were not detected: the scan after the run \
                     stopped because {}",
                    stop_reason(stop)
                )),
                ..NotableEntry::new(Notable::DetectionScope)
            });
            return Ok(outcome);
        }
        let attributed = attribution.is_some();
        let mut detected = diff::compare(&state.snapshot, &after);
        // The state directory of Nurt (log, trash, jobs) changes with every
        // call; its files are never changes of the program that ran.
        if let Some(own) = ctx.state_dir() {
            detected.retain(|change| !change.path.starts_with(own));
        }
        if let Some(writers) = attribution.map(Watch::finish) {
            // A file that only processes outside the tree of Nurt wrote is not
            // a change of the run.
            detected.retain(|change| !writers.only_foreign(&change.path));
        }
        let others = state
            .log_mark
            .map(|mark| sessions::other_session_paths(ctx, mark))
            .unwrap_or_default();
        if !others.is_empty() {
            let found = detected.len();
            detected.retain(|change| {
                let renamed_from = match &change.action {
                    diff::Action::Rename { from, .. } => Some(from.as_path()),
                    _ => None,
                };
                !(sessions::covered(&others, &change.path)
                    || renamed_from.is_some_and(|from| sessions::covered(&others, from)))
            });
            outcome.other_sessions = u64::try_from(found - detected.len()).unwrap_or(u64::MAX);
        }
        outcome.shared = outcome.other_sessions > 0 || sessions::is_shared(ctx, &state.watch);
        let not_kept = |path: &Path| state.not_kept(path);
        let disposable_rules = Disposable::new(&state.exclude);
        let disposable =
            |path: &Path| disposable_rules.covers(state.unbounded_scope().root_of(path), path);
        let recorder = Recorder {
            preimage: &state.preimage,
            declared: state.op.is_some() && tx.op().map(|op| op.0) == state.op,
            not_kept: &not_kept,
            disposable: &disposable,
        };
        outcome.changes = recorder.record(&detected, tx)?;
        outcome.tracking = tracking;
        outcome.notes = state.notes(tracking, ignored, denied, foreign);
        if !attributed {
            for note in &mut outcome.notes {
                if note.code == Notable::DetectionScope
                    && let Some(detail) = note.detail.as_mut()
                {
                    detail.push_str(UNATTRIBUTED);
                }
            }
        }
        if outcome.shared {
            outcome
                .notes
                .push(state.shared_note(outcome.other_sessions));
        }
        Ok(outcome)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
