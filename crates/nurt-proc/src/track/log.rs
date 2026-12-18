// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::log
// Responsibility:   Recording of detected changes in the operation log and their change records.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Recording of detected changes in the operation log and their change
//! records.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use nurt_contracts::error::Result;
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{ExternalChange, ExternalChangeKind, MutationTx, TargetIndex};
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::value::{Path as ValuePath, Size};

use super::diff::{Action, Detected};
use super::preimage::{Kept, Preimage};
use super::scan::{EntryState, Kind};

/// Store name of a created entry.
const STORE_CREATED: &str = "created";

/// Store name of a change without kept content.
const STORE_NONE: &str = "none";

/// Name of the directory of installed dependencies: its content is left out of
/// the log as disposable, but its deletion or change is not undone with the
/// manifests that the log restores, so the entry is marked irreversible.
const DEPENDENCY_DIRECTORY: &str = "node_modules";

/// The outermost directory of installed dependencies that holds `path`.
fn dependency_directory(path: &Path) -> Option<&Path> {
    path.ancestors()
        .filter(|ancestor| {
            ancestor
                .file_name()
                .is_some_and(|name| name == DEPENDENCY_DIRECTORY)
        })
        .last()
}

/// One reason of irreversibility per directory of installed dependencies in
/// which `left_out` holds a deleted or changed path whose previous content was
/// not kept: `undo` restores the manifests of the project, not the installed
/// packages, which the package manager installs again.
fn dependency_markers(left_out: &[&Path]) -> Vec<IrreversibleEntry> {
    let mut counts: std::collections::BTreeMap<&Path, u64> = std::collections::BTreeMap::new();
    for directory in left_out
        .iter()
        .filter_map(|path| dependency_directory(path))
    {
        let count = counts.entry(directory).or_default();
        *count = count.saturating_add(1);
    }
    counts
        .into_iter()
        .map(|(directory, count)| {
            let shown = directory.to_string_lossy().replace('\\', "/");
            IrreversibleEntry {
                path: Some(shown.clone()),
                count: Some(count),
                detail: Some(format!(
                    "the program deleted or changed {count} paths in {shown} without a copy in the trash; `undo` restores the files of the project, and the package manager installs the dependencies again (`npm install`)"
                )),
                ..IrreversibleEntry::new(Irreversible::PreviousContentNotKept)
            }
        })
        .collect()
}

/// The log changes without the created entries inside a directory that
/// the same run created: the log records the directory as one target, and
/// undo removes it together with its content.
fn without_created_descendants(externals: Vec<ExternalChange>) -> Vec<ExternalChange> {
    let created: HashSet<PathBuf> = externals
        .iter()
        .filter(|change| change.kind == ExternalChangeKind::Created)
        .map(|change| change.path.as_path().to_path_buf())
        .collect();
    externals
        .into_iter()
        .filter(|change| {
            change.kind != ExternalChangeKind::Created
                || !change
                    .path
                    .as_path()
                    .ancestors()
                    .skip(1)
                    .any(|ancestor| created.contains(ancestor))
        })
        .collect()
}

/// Context of recording.
pub(super) struct Recorder<'a> {
    /// Kept previous content.
    pub(super) preimage: &'a Preimage,
    /// Declared indexes belong to the transaction being finished.
    pub(super) declared: bool,
    /// Flag of a change record of a file without kept content.
    pub(super) not_kept: &'a dyn Fn(&Path) -> Option<&'static str>,
    /// Whether a path is one whose lost content the report does not announce
    /// (a known cache or a name of `run.preimage_exclude`).
    pub(super) disposable: &'a dyn Fn(&Path) -> bool,
}

impl Recorder<'_> {
    /// Returns the index of the target of the path when it was declared.
    fn index(&self, path: &Path) -> Option<TargetIndex> {
        self.declared
            .then(|| self.preimage.kept(path).map(|kept| TargetIndex(kept.index)))
            .flatten()
    }

    /// The change to report to the log. A change of a disposable path
    /// whose previous content was not kept is left out: the log would
    /// mark it irreversible, and nobody wants that content back. Its change
    /// record stays in the report.
    fn external(&self, path: &Path, kind: ExternalChangeKind) -> Option<ExternalChange> {
        let declared = self.index(path);
        if declared.is_none() && kind != ExternalChangeKind::Created && (self.disposable)(path) {
            return None;
        }
        Some(ExternalChange {
            path: AbsPath::new(path).ok()?,
            kind,
            declared,
        })
    }

    /// The paths of one detected change that [`Recorder::external`] leaves
    /// out of the log: deleted or changed disposable paths without kept
    /// content.
    fn left_out<'c>(&self, change: &'c Detected) -> Vec<&'c Path> {
        let path = change.path.as_path();
        let candidates: Vec<&Path> = match &change.action {
            Action::Create => Vec::new(),
            Action::Rename { from, .. } => vec![from.as_path()],
            _ => vec![path],
        };
        candidates
            .into_iter()
            .filter(|candidate| self.index(candidate).is_none() && (self.disposable)(candidate))
            .collect()
    }

    /// Log changes of one detected change. A file renamed without kept
    /// content of its source reports only the deletion: undo must not remove
    /// the new path when it cannot bring back the old one. A renamed
    /// directory is always reported as created; its files are reported
    /// individually.
    fn externals(&self, change: &Detected) -> Vec<ExternalChange> {
        let path = change.path.as_path();
        let entries = match &change.action {
            Action::Create => vec![self.external(path, ExternalChangeKind::Created)],
            Action::Delete => vec![self.external(path, ExternalChangeKind::Deleted)],
            Action::Rename { from, .. } => {
                let mut entries = vec![self.external(from, ExternalChangeKind::Deleted)];
                let directory = change
                    .after
                    .as_ref()
                    .is_some_and(|state| state.kind == Kind::Directory);
                if directory || self.preimage.kept(from).is_some() {
                    entries.push(self.external(path, ExternalChangeKind::Created));
                }
                entries
            }
            Action::Modify | Action::Attributes | Action::Link | Action::Replace => {
                vec![self.external(path, ExternalChangeKind::Modified)]
            }
        };
        entries.into_iter().flatten().collect()
    }

    /// Reports the changes to `tx` and returns the change records, without
    /// renames implied by the rename of their directory.
    ///
    /// # Errors
    ///
    /// `E_IO` from `MutationTx::observe_external` when the state of a changed
    /// entry cannot be read; the transaction is then rolled back.
    pub(super) fn record(
        &self,
        detected: &[Detected],
        tx: &mut dyn MutationTx,
    ) -> Result<Vec<Change>> {
        let externals: Vec<ExternalChange> = without_created_descendants(
            detected
                .iter()
                .flat_map(|change| self.externals(change))
                .collect(),
        );
        if detected.is_empty() {
            return Ok(Vec::new());
        }
        // The changes of disposable paths are not reported to the log,
        // but their change records stay in the report. Those in a directory of
        // installed dependencies mark the entry irreversible.
        let left_out: Vec<&Path> = detected
            .iter()
            .flat_map(|change| self.left_out(change))
            .collect();
        for marker in dependency_markers(&left_out) {
            tx.mark_irreversible(marker);
        }
        let applied = if externals.is_empty() {
            Vec::new()
        } else {
            tx.observe_external(&externals)?
        };
        let hashes: HashMap<PathBuf, String> =
            if !externals.is_empty() && applied.len() == externals.len() {
                externals
                    .iter()
                    .zip(applied)
                    .filter_map(|(external, applied)| {
                        let hash = applied.after.hash?.to_string();
                        Some((external.path.as_path().to_path_buf(), hash))
                    })
                    .collect()
            } else {
                HashMap::new()
            };
        Ok(detected
            .iter()
            .filter(|change| !matches!(change.action, Action::Rename { implied: true, .. }))
            .map(|change| self.change_record(change, &hashes))
            .collect())
    }

    /// Builds the record of the change.
    fn change_record(&self, change: &Detected, hashes: &HashMap<PathBuf, String>) -> Change {
        let (action, from) = match &change.action {
            Action::Create => (ChangeAction::Create, None),
            Action::Modify | Action::Replace => (ChangeAction::Modify, None),
            Action::Delete => (ChangeAction::Delete, None),
            Action::Rename { from, .. } => (ChangeAction::Rename, Some(from.as_path())),
            Action::Attributes => (ChangeAction::Attributes, None),
            Action::Link => (ChangeAction::Link, None),
        };
        let source = from.unwrap_or(change.path.as_path());
        let kept = self.preimage.kept(source);
        let mut record = Change {
            path: value_path(&change.path),
            action,
            from: from.map(value_path),
            size_before: file_size(change.before.as_ref()),
            size_after: file_size(change.after.as_ref()),
            hash_before: kept
                .and_then(|kept| kept.hash_before.clone())
                .or_else(|| change.before.as_ref().and_then(|state| state.hash.clone())),
            hash_after: hashes
                .get(&change.path)
                .cloned()
                .or_else(|| change.after.as_ref().and_then(|state| state.hash.clone())),
            link_target: change
                .after
                .as_ref()
                .and_then(|state| state.link.as_deref())
                .map(value_path),
            ..Change::default()
        };
        self.store(&mut record, change, source, kept);
        record
    }

    /// Stores the content of the changed file in the record.
    fn store(&self, record: &mut Change, change: &Detected, source: &Path, kept: Option<&Kept>) {
        if matches!(change.action, Action::Create) {
            record.store = Some(STORE_CREATED.to_owned());
            return;
        }
        match kept {
            Some(kept) => {
                record.store = Some(kept.mode.as_str().to_owned());
                record.irreversible = kept.irreversible;
            }
            None => {
                record.store = Some(STORE_NONE.to_owned());
                record.irreversible =
                    (!(self.disposable)(source)).then_some(Irreversible::PreviousContentNotKept);
                record.flags = (self.not_kept)(source).map(|flag| vec![flag.to_owned()]);
            }
        }
    }
}

/// Converts the path to a value path.
fn value_path(path: &Path) -> ValuePath {
    match AbsPath::new(path) {
        Ok(abs) => ValuePath::from(abs.to_language_string()),
        Err(_) => ValuePath::from(path.to_string_lossy().into_owned()),
    }
}

/// Returns the size of the file state.
fn file_size(state: Option<&EntryState>) -> Option<Size> {
    state
        .filter(|state| state.kind == Kind::File)
        .map(|state| Size::from_bytes(state.size))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::indexing_slicing,
        reason = "tests report failures by panicking"
    )]

    use super::*;

    /// Covers the case: the paths left out in a directory of installed
    /// dependencies give one reason of irreversibility per directory, counted
    /// at the outermost `node_modules`; other paths give none.
    #[test]
    fn left_out_dependencies_mark_the_entry_once_per_directory() {
        let left_out = [
            Path::new("/srv/app/node_modules/dep/index.js"),
            Path::new("/srv/app/node_modules/dep/node_modules/inner/a.js"),
            Path::new("/srv/app/node_modules/.package-lock.json"),
            Path::new("/srv/web/node_modules/x/y.js"),
            Path::new("/srv/app/__pycache__/m.pyc"),
        ];
        let markers = dependency_markers(&left_out);
        assert_eq!(markers.len(), 2, "{markers:?}");
        let first = &markers[0];
        assert_eq!(first.reason, Irreversible::PreviousContentNotKept);
        assert_eq!(first.path.as_deref(), Some("/srv/app/node_modules"));
        assert_eq!(first.count, Some(3));
        assert!(
            first
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("npm install"))
        );
        assert_eq!(markers[1].path.as_deref(), Some("/srv/web/node_modules"));
        assert_eq!(markers[1].count, Some(1));
        assert!(dependency_markers(&[Path::new("/srv/app/target/x")]).is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
