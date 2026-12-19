// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::records
// Responsibility:   Conversion of log results into records of the language.
// Dependencies:     nurt_contracts, nurt_fs, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Conversion of log results into records of the language.

use nurt_contracts::fs::{AbsPath, FileKind, Follow, Fs};
use nurt_contracts::log::{
    Conflict, ItemDetail, LogStore, OpId, OperationDetails, PreviewItem, SkippedEntry,
    TargetAction, TargetOutcome, TargetPath, UndoOutcome, UndoPreview, Unrestorable,
};
use nurt_contracts::record::{Change, ChangeAction, Effect, EffectStatus};
use nurt_contracts::report::{FLAG_DIRECTORY, Irreversible, IrreversibleEntry, tree_flags};
use nurt_contracts::stage::{EffectOutcome, RecordStream, StageOutput};
use nurt_contracts::value::{Bytes, Fields, Path, Record, Size, Value};

use super::changes::{FLAG_BINARY, FLAG_TOO_LARGE};
use super::merge_records::{merge_counts, merged_list};

/// A count or number as a value of the language.
pub(super) fn number(value: u64) -> Value {
    Value::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

/// Length of a list as a count of a record.
pub(super) fn count(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

/// Operation numbers as a list value.
pub(super) fn op_list(ops: &[OpId]) -> Value {
    Value::List(ops.iter().map(|op| number(op.0)).collect())
}

/// Address of a target as shown to the language.
pub(super) fn target_text(path: &TargetPath) -> String {
    crate::conflict::display_path(path)
}

/// Native bytes of a target whose [`target_text`] shows U+FFFD in place of
/// bytes that are not valid Unicode.
pub(super) fn target_raw(path: &TargetPath) -> Option<Bytes> {
    crate::conflict::raw_path(path)
}

/// Converts the target action into the change action.
fn change_action(action: &TargetAction) -> ChangeAction {
    match action {
        TargetAction::Create | TargetAction::CreateTree => ChangeAction::Create,
        TargetAction::Delete => ChangeAction::Delete,
        TargetAction::Rename { .. } => ChangeAction::Rename,
        TargetAction::Attributes => ChangeAction::Attributes,
        TargetAction::Link => ChangeAction::Link,
        TargetAction::Truncate => ChangeAction::Truncate,
        _ => ChangeAction::Modify,
    }
}

/// Action that reverses `action` when an entry is undone.
fn reverse_action(action: &TargetAction) -> ChangeAction {
    match action {
        TargetAction::Create | TargetAction::CreateTree | TargetAction::Link => {
            ChangeAction::Delete
        }
        TargetAction::Delete => ChangeAction::Create,
        TargetAction::Rename { .. } => ChangeAction::Rename,
        TargetAction::Attributes => ChangeAction::Attributes,
        TargetAction::Append => ChangeAction::Truncate,
        _ => ChangeAction::Modify,
    }
}

/// Most entries read below a restored directory to count them.
const MAX_COUNTED_ENTRIES: u64 = 200_000;

/// Content of a directory: files (links included), directories below it and
/// the size of the files in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TreeContent {
    files: u64,
    directories: u64,
    bytes: u64,
}

/// Counts the entries below `root`; `None` when a directory cannot be read
/// or the tree is larger than [`MAX_COUNTED_ENTRIES`].
fn count_tree(fs: &dyn Fs, root: &AbsPath) -> Option<TreeContent> {
    let mut content = TreeContent {
        files: 0,
        directories: 0,
        bytes: 0,
    };
    let mut pending = vec![root.clone()];
    while let Some(directory) = pending.pop() {
        for item in fs.read_dir(&directory).ok()? {
            let entry = item.ok()?;
            if content.files.saturating_add(content.directories) >= MAX_COUNTED_ENTRIES {
                return None;
            }
            let path = AbsPath::new(directory.as_path().join(&entry.name)).ok()?;
            let meta = fs.metadata(&path, Follow::NoFollow).ok()?;
            if meta.kind == FileKind::Directory {
                content.directories += 1;
                pending.push(path);
            } else {
                content.files += 1;
                content.bytes = content.bytes.saturating_add(meta.size);
            }
        }
    }
    Some(content)
}

/// Item restored by `undo` or `redo` as a `change` of the report.
///
/// A directory is marked as one. A directory that the item created, as the
/// restoring of a removed tree does, also reports the files and directories
/// below it and their size, read through `fs` when given. A directory has no
/// size of its own: the size that the file system gives a directory (4096 on
/// ext4, 0 on NTFS, another value on btrfs) depends on the host, so only the
/// bytes of the files below it count.
pub(super) fn change(outcome: &TargetOutcome, fs: Option<&dyn Fs>) -> Change {
    let mut change = Change::new(target_text(&outcome.path), change_action(&outcome.action));
    change.raw_path = target_raw(&outcome.path);
    if let TargetAction::Rename { to, .. } = &outcome.action {
        change.from = Some(change.path.clone());
        change.raw_from = change.raw_path.clone();
        change.path = Path::from(to.to_language_string());
        change.raw_path = to.raw_bytes();
        change.to = Some(change.path.clone());
        change.raw_to = to.raw_bytes();
    }
    change.size_before = outcome.before.size.map(Size::from_bytes);
    change.hash_before = outcome.before.hash.as_ref().map(ToString::to_string);
    if let Some(after) = &outcome.after {
        change.size_after = after.size.map(Size::from_bytes);
        change.hash_after = after.hash.as_ref().map(ToString::to_string);
    }
    let kind = outcome
        .after
        .as_ref()
        .filter(|after| after.exists)
        .and_then(|after| after.kind)
        .or_else(|| {
            outcome
                .before
                .exists
                .then_some(outcome.before.kind)
                .flatten()
        });
    if kind == Some(FileKind::Directory) {
        change.size_before = None;
        change.size_after = None;
        let content = match (&outcome.path, fs) {
            (TargetPath::Fs(path), Some(fs)) if change.action == ChangeAction::Create => {
                count_tree(fs, path)
            }
            _ => None,
        };
        change.flags = Some(match content {
            Some(content) => {
                change.size_after = Some(Size::from_bytes(content.bytes));
                tree_flags(content.files, content.directories)
            }
            None => vec![FLAG_DIRECTORY.to_owned()],
        });
    }
    change
}

/// Item of an entry as the `change` that undoing the entry makes: the state
/// recorded after the operation becomes the state before it.
fn reversal(item: &ItemDetail) -> Change {
    let mut change = match &item.action {
        TargetAction::Rename { to, .. } => {
            let mut change = Change::new(target_text(&item.path), ChangeAction::Rename);
            change.raw_path = target_raw(&item.path);
            change.from = Some(Path::from(to.to_language_string()));
            change.raw_from = to.raw_bytes();
            change.to = Some(change.path.clone());
            change.raw_to = change.raw_path.clone();
            change
        }
        action => {
            let mut change = Change::new(target_text(&item.path), reverse_action(action));
            change.raw_path = target_raw(&item.path);
            change
        }
    };
    change.hash_before = item.after_hash.as_ref().map(ToString::to_string);
    change.hash_after = item.before_hash.as_ref().map(ToString::to_string);
    change
}

/// Planned changes of undoing the items of an entry that are still kept,
/// limited to `only` when given.
pub(super) fn reversals(details: &OperationDetails, only: Option<&[TargetPath]>) -> Vec<Change> {
    details
        .items
        .iter()
        .filter(|item| !item.undone && !item.released)
        .filter(|item| only.is_none_or(|paths| paths.contains(&item.path)))
        .map(reversal)
        .collect()
}

/// Planned change of one file that an undo would return to an earlier state.
fn preview_change(item: &PreviewItem) -> Change {
    let restored = &item.restored;
    let present = item.now.as_ref().is_some_and(|now| now.exists);
    let mut change = match &item.action {
        TargetAction::Rename { to, .. } => {
            let mut change = Change::new(target_text(&item.path), ChangeAction::Rename);
            change.raw_path = target_raw(&item.path);
            change.from = Some(Path::from(to.to_language_string()));
            change.raw_from = to.raw_bytes();
            change.to = Some(change.path.clone());
            change.raw_to = change.raw_path.clone();
            change
        }
        _ => {
            let action = match (restored.exists, present) {
                (true, true) => ChangeAction::Modify,
                (true, false) => ChangeAction::Create,
                (false, _) => ChangeAction::Delete,
            };
            let mut change = Change::new(target_text(&item.path), action);
            change.raw_path = target_raw(&item.path);
            change
        }
    };
    if let Some(now) = &item.now {
        change.size_before = now.size.map(Size::from_bytes);
        change.hash_before = now.hash.as_ref().map(ToString::to_string);
    }
    change.size_after = restored.size.map(Size::from_bytes);
    change.hash_after = restored.hash.as_ref().map(ToString::to_string);
    change.operations = Some(count(item.ops.len()));
    change
}

/// Planned changes of an undo: every file with the state it returns to.
pub(super) fn preview_changes(preview: &UndoPreview) -> Vec<Change> {
    preview.items.iter().map(preview_change).collect()
}

/// Items that an undo would leave as they are, as irreversible markers: one
/// per item, with the operation and the reason.
pub(super) fn preview_irreversible(preview: &UndoPreview) -> Vec<IrreversibleEntry> {
    preview
        .unrestorable
        .iter()
        .map(|item| {
            let reason = match item.reason {
                Unrestorable::ReleasedForSpace => Irreversible::ReleasedForSpace,
                Unrestorable::NotKept => item
                    .irreversible
                    .unwrap_or(Irreversible::PreviousContentNotKept),
            };
            IrreversibleEntry {
                reason,
                path: Some(target_text(&item.path)),
                raw_path: target_raw(&item.path),
                count: None,
                detail: Some(format!("operation {}", item.op.0)),
            }
        })
        .collect()
}

/// `effect` record of the preview of an undo: the scope, the entries, the
/// differences from the log, the entries of other sessions that stay
/// alone, the items that cannot be restored and the entries that expired.
pub(super) fn preview_record(kind: &str, preview: &UndoPreview) -> Record {
    let mut after = Fields::new();
    after.insert(
        "scope".to_owned(),
        Value::Enum(preview.scope.as_str().to_owned()),
    );
    after.insert("sources".to_owned(), op_list(&preview.sources));
    after.insert(
        "conflicts".to_owned(),
        Value::List(preview.conflicts.iter().map(difference).collect()),
    );
    after.insert(
        "unavailable".to_owned(),
        Value::List(
            preview
                .unrestorable
                .iter()
                .map(|item| {
                    let mut fields = Fields::new();
                    fields.insert("op".to_owned(), number(item.op.0));
                    fields.insert("path".to_owned(), Value::Path(target_text(&item.path)));
                    let reason = match item.reason {
                        Unrestorable::ReleasedForSpace => "released_for_space",
                        Unrestorable::NotKept => "not_kept",
                    };
                    fields.insert("reason".to_owned(), Value::Enum(reason.to_owned()));
                    Value::Map(fields)
                })
                .collect(),
        ),
    );
    after.insert(
        "skipped".to_owned(),
        Value::List(preview.skipped.iter().map(skipped).collect()),
    );
    after.insert("expired".to_owned(), op_list(&preview.expired));
    after.insert(
        "warnings".to_owned(),
        Value::List(preview.warnings.iter().cloned().map(Value::Text).collect()),
    );
    let summary = [
        ("operations", preview.sources.len()),
        ("items_restored", preview.items.len()),
        ("items_unavailable", preview.unrestorable.len()),
        ("conflicts", preview.conflicts.len()),
        ("skipped_operations", preview.skipped.len()),
        ("expired_operations", preview.expired.len()),
    ]
    .into_iter()
    .map(|(name, len)| (name.to_owned(), count(len)))
    .collect();
    Record::from(Effect {
        targets: Some(count(preview.items.len())),
        summary: Some(summary),
        after: Some(Value::Map(after)),
        ..effect(kind, EffectStatus::Planned)
    })
}

/// `effect` record of a log command.
pub(super) fn effect(kind: &str, status: EffectStatus) -> Effect {
    Effect {
        status,
        kind: kind.to_owned(),
        ..Effect::default()
    }
}

/// `effect` record shown by a preview that has no file targets.
pub(super) fn planned(kind: &str) -> Record {
    Record::from(effect(kind, EffectStatus::Planned))
}

/// Irreversible marker for the given entries; `None` when there are none.
pub(super) fn marker(reason: Irreversible, ops: &[OpId]) -> Option<IrreversibleEntry> {
    (!ops.is_empty()).then(|| IrreversibleEntry {
        reason,
        path: None,
        raw_path: None,
        count: Some(count(ops.len())),
        detail: None,
    })
}

/// Outcome of an effect stage whose output is one `effect` record.
pub(super) fn outcome<'a>(
    mut effect: Effect,
    changes: Vec<Change>,
    irreversible: Vec<IrreversibleEntry>,
) -> EffectOutcome<'a> {
    if !changes.is_empty() {
        effect.changes = Some(changes.clone());
    }
    if !irreversible.is_empty() {
        effect.irreversible = Some(irreversible.clone());
    }
    let mut result = EffectOutcome::new(StageOutput::records(RecordStream::once(Record::from(
        effect,
    ))));
    result.changes = changes;
    result.irreversible = irreversible;
    result
}

/// Outcome of an effect stage whose output is one `effect` record followed by
/// rows that describe what the call did; the executor leaves the `effect`
/// record out of the records of the report and lists the rows.
pub(super) fn outcome_with_rows<'a>(
    mut effect: Effect,
    irreversible: Vec<IrreversibleEntry>,
    rows: Vec<Record>,
) -> EffectOutcome<'a> {
    if !irreversible.is_empty() {
        effect.irreversible = Some(irreversible.clone());
    }
    let mut listed = vec![Record::from(effect)];
    listed.extend(rows);
    let mut result = EffectOutcome::new(StageOutput::records(RecordStream::from_records(listed)));
    result.irreversible = irreversible;
    result
}

/// Converts the skipped entry into a value.
fn skipped(entry: &SkippedEntry) -> Value {
    let mut fields = Fields::new();
    fields.insert("op".to_owned(), number(entry.op.0));
    if let Some(session) = &entry.session {
        fields.insert("session".to_owned(), Value::Text(session.0.clone()));
    }
    Value::Map(fields)
}

/// Difference found by the undo check and overridden by `force`.
fn difference(conflict: &Conflict) -> Value {
    let kind = serde_json::to_value(&conflict.kind).unwrap_or_default();
    let mut fields = Fields::new();
    fields.insert("op".to_owned(), number(conflict.op.0));
    fields.insert("path".to_owned(), Value::Path(target_text(&conflict.path)));
    if let Some(raw) = target_raw(&conflict.path) {
        fields.insert("raw_path".to_owned(), Value::Bytes(raw));
    }
    let name = kind
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    fields.insert("difference".to_owned(), Value::Enum(name.to_owned()));
    if let Some(later) = kind.get("op").and_then(serde_json::Value::as_u64) {
        fields.insert("later".to_owned(), number(later));
    }
    if let Some(hash) = &conflict.expected {
        fields.insert("expected".to_owned(), Value::Text(hash.to_string()));
    }
    if let Some(hash) = &conflict.actual {
        fields.insert("actual".to_owned(), Value::Text(hash.to_string()));
    }
    Value::Map(fields)
}

/// Action of a change that an undo or a redo made: a file that was absent and
/// is there again is `create`, a file that is gone is `delete`, whatever the
/// action recorded for the target says; other actions stay as they are.
fn restored_action(outcome: &TargetOutcome, recorded: ChangeAction) -> ChangeAction {
    if recorded != ChangeAction::Modify {
        return recorded;
    }
    let exists_after = outcome.after.as_ref().map(|after| after.exists);
    match (outcome.before.exists, exists_after) {
        (false, Some(true)) => ChangeAction::Create,
        (true, Some(false)) => ChangeAction::Delete,
        _ => recorded,
    }
}

/// Adds to the changes of an undo or a redo the difference of the content that
/// the new entry `op` replaced: the hunks and the numbers of lines of a text
/// file, and the flags of a file that is binary or too large to compare.
///
/// A store that cannot give the content leaves the changes as they are: the
/// hashes and sizes still describe them.
fn describe_content(store: &dyn LogStore, op: OpId, changes: &mut [Change]) {
    let Ok(found) = store.entry_changes(op, true) else {
        return;
    };
    for file in &found.files {
        let view = super::view::analyse(file, true);
        let path = Path::from(file.path.to_language_string());
        let Some(change) = changes.iter_mut().find(|change| change.path == path) else {
            continue;
        };
        if let Some((added, removed)) = view.counts {
            change.added = Some(added);
            change.removed = Some(removed);
        }
        let mut flags = change.flags.take().unwrap_or_default();
        for (present, flag) in [(view.binary, FLAG_BINARY), (view.too_large, FLAG_TOO_LARGE)] {
            if present && !flags.iter().any(|known| known == flag) {
                flags.push(flag.to_owned());
            }
        }
        change.flags = (!flags.is_empty()).then_some(flags);
        if !view.hunks.is_empty() {
            change.diff = Some(view.hunks);
        }
    }
}

/// The restored items as changes of the report.
///
/// A created directory reports the files and directories below it only when
/// it stands for them: the restoring of a removed tree is one item. When the
/// entry lists what lies below the directory item by item, as the `redo` of a
/// copied tree does, the directory is one of the items, without a size (the
/// size of a directory entry depends on the file system) and without the
/// counts of its content, so that the report counts every file and directory
/// once.
fn restored_changes(restored: &[TargetOutcome], fs: Option<&dyn Fs>) -> Vec<Change> {
    let listed: std::collections::BTreeSet<&std::path::Path> = restored
        .iter()
        .filter_map(|outcome| match &outcome.path {
            TargetPath::Fs(path) => Some(path.as_path()),
            _ => None,
        })
        .collect();
    restored
        .iter()
        .map(|outcome| {
            // The paths below a directory follow it directly in the order of
            // paths, so the next listed path tells whether one lies below.
            let itemised = match &outcome.path {
                TargetPath::Fs(directory) => listed
                    .range::<std::path::Path, _>((
                        std::ops::Bound::Excluded(directory.as_path()),
                        std::ops::Bound::Unbounded,
                    ))
                    .next()
                    .is_some_and(|next| next.starts_with(directory.as_path())),
                _ => false,
            };
            let mut item = change(outcome, fs.filter(|_| !itemised));
            item.action = restored_action(outcome, item.action);
            item
        })
        .collect()
}

/// Outcome of `undo` or `redo`: the `effect` record of the new entry and the
/// restored items as changes of the report.
pub(super) fn undo_outcome<'a>(
    kind: &str,
    result: UndoOutcome,
    fs: Option<&dyn Fs>,
    store: Option<&dyn LogStore>,
) -> EffectOutcome<'a> {
    let mut changes = restored_changes(&result.restored, fs);
    if let Some(store) = store {
        describe_content(store, result.entry, &mut changes);
    }
    let mut after = Fields::new();
    after.insert(
        "scope".to_owned(),
        Value::Enum(result.scope.as_str().to_owned()),
    );
    after.insert("sources".to_owned(), op_list(&result.sources));
    after.insert(
        "unavailable".to_owned(),
        Value::List(
            result
                .unavailable
                .iter()
                .map(|path| Value::Path(target_text(path)))
                .collect(),
        ),
    );
    after.insert(
        "skipped".to_owned(),
        Value::List(result.skipped.iter().map(skipped).collect()),
    );
    after.insert(
        "forced".to_owned(),
        Value::List(result.forced.iter().map(difference).collect()),
    );
    let mut summary: Vec<(String, u64)> = [
        ("operations", result.sources.len()),
        ("items_restored", result.restored.len()),
        ("items_unavailable", result.unavailable.len()),
    ]
    .into_iter()
    .map(|(name, len)| (name.to_owned(), count(len)))
    .collect();
    if !result.merged.is_empty() {
        after.insert("merged".to_owned(), merged_list(&result.merged));
        summary.extend(
            merge_counts(&result.merged)
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value)),
        );
    }
    let summary = summary.into_iter().collect();
    let record = Effect {
        op: Some(result.entry.0),
        targets: Some(count(result.restored.len())),
        summary: Some(summary),
        after: Some(Value::Map(after)),
        ..effect(kind, EffectStatus::Ok)
    };
    outcome(record, changes, result.irreversible)
}

#[cfg(test)]
mod tests {
    use nurt_contracts::fs::{AbsPath, ContentHash};
    use nurt_contracts::log::{ConflictKind, OperationRecord, PreserveMode, SessionId, UndoScope};

    use super::*;

    /// Builds the target path for the test from the text.
    fn path(text: &str) -> TargetPath {
        TargetPath::Fs(AbsPath::for_test(text))
    }

    /// Builds the item detail for the target and the action.
    fn detail(target: &str, action: TargetAction) -> ItemDetail {
        ItemDetail {
            path: path(target),
            action,
            mode: PreserveMode::Moved,
            before_hash: Some(ContentHash([1; 32])),
            after_hash: Some(ContentHash([2; 32])),
            undone: false,
            released: false,
        }
    }

    /// Builds the outcome of a restored target of the given `action` and `kind`, which was moved and now exists.
    fn restored(target: &str, action: TargetAction, kind: FileKind) -> TargetOutcome {
        TargetOutcome {
            index: nurt_contracts::log::TargetIndex(0),
            path: path(target),
            action,
            mode: PreserveMode::Moved,
            bytes_held: 0,
            before: nurt_contracts::log::BeforeState::default(),
            after: Some(nurt_contracts::log::AfterState {
                exists: true,
                kind: Some(kind),
                size: Some(4096),
                ..nurt_contracts::log::AfterState::default()
            }),
            irreversible: None,
            notable: Vec::new(),
        }
    }

    /// Builds the in-memory file system for the tests.
    fn tree_fs() -> nurt_fs::mem::MemFs {
        let fs = nurt_fs::mem::MemFs::builder()
            .volume(nurt_fs::mem::VolumeSpec::posix(AbsPath::for_test("/")))
            .build()
            .unwrap();
        for dir in ["/d/tree/sub/deep", "/d/tree/empty"] {
            fs.seed_dir(&AbsPath::for_test(dir)).unwrap();
        }
        fs.seed_file(&AbsPath::for_test("/d/tree/a.bin"), b"1234")
            .unwrap();
        fs.seed_file(&AbsPath::for_test("/d/tree/sub/b.bin"), b"56")
            .unwrap();
        fs.seed_file(&AbsPath::for_test("/d/tree/sub/deep/c.bin"), b"7")
            .unwrap();
        fs
    }

    /// Covers the case: restored tree reports its kind content and size.
    #[test]
    fn restored_tree_reports_its_kind_content_and_size() {
        let fs = tree_fs();
        let outcome = restored("/d/tree", TargetAction::Delete, FileKind::Directory);
        let item = change(&outcome, Some(&fs));
        assert_eq!(item.action, ChangeAction::Delete);
        assert_eq!(item.flags, Some(vec![FLAG_DIRECTORY.to_owned()]));
        let create = restored("/d/tree", TargetAction::Create, FileKind::Directory);
        let item = change(&create, Some(&fs));
        assert_eq!(item.action, ChangeAction::Create);
        let flags = item.flags.clone().unwrap();
        assert_eq!(nurt_contracts::report::tree_counts(&flags), Some((3, 3)));
        assert!(flags.iter().any(|flag| flag == FLAG_DIRECTORY));
        assert_eq!(item.size_after, Some(Size::from_bytes(7)));
    }

    /// Covers the case: a created directory whose content the entry lists item
    /// by item is one item, and the same directory alone stands for its tree.
    #[test]
    fn a_directory_listed_with_its_content_does_not_count_the_content_again() {
        let fs = tree_fs();
        let items = [
            restored("/d/tree", TargetAction::Create, FileKind::Directory),
            restored("/d/tree/sub", TargetAction::Create, FileKind::Directory),
            restored("/d/tree/a.bin", TargetAction::Create, FileKind::File),
        ];
        let changes = restored_changes(&items, Some(&fs));
        assert_eq!(changes[0].flags, Some(vec![FLAG_DIRECTORY.to_owned()]));
        // The size of a directory depends on the file system of the host.
        assert_eq!(changes[0].size_after, None);
        // No item lies below `sub`, so it still stands for its content.
        let below = changes[1].flags.clone().unwrap();
        assert!(nurt_contracts::report::tree_counts(&below).is_some());
        assert_eq!(changes[2].flags, None);
        let alone = restored_changes(&items[..1], Some(&fs));
        let flags = alone[0].flags.clone().unwrap();
        assert_eq!(nurt_contracts::report::tree_counts(&flags), Some((3, 3)));
    }

    /// Covers the case: restored directory without a file system is still marked as a directory.
    #[test]
    fn restored_directory_without_a_file_system_is_still_marked_as_a_directory() {
        let create = restored("/d/tree", TargetAction::Create, FileKind::Directory);
        let item = change(&create, None);
        assert_eq!(item.flags, Some(vec![FLAG_DIRECTORY.to_owned()]));
        assert_eq!(item.size_after, None);
    }

    /// Covers the case: restored file has no directory notes.
    #[test]
    fn restored_file_has_no_directory_notes() {
        let fs = tree_fs();
        let create = restored("/d/tree/a.bin", TargetAction::Create, FileKind::File);
        assert_eq!(change(&create, Some(&fs)).flags, None);
    }

    /// Covers the case: tree count gives up when a directory is missing.
    #[test]
    fn tree_count_gives_up_when_a_directory_is_missing() {
        let fs = tree_fs();
        assert_eq!(count_tree(&fs, &AbsPath::for_test("/d/none")), None);
        let content = count_tree(&fs, &AbsPath::for_test("/d/tree/empty")).unwrap();
        assert_eq!(
            (content.files, content.directories, content.bytes),
            (0, 0, 0)
        );
    }

    /// Covers the case: reversals swap the states and reverse the actions.
    #[test]
    fn reversals_swap_the_states_and_reverse_the_actions() {
        let mut released = detail("/d/c.txt", TargetAction::Modify);
        released.released = true;
        let details = OperationDetails {
            record: OperationRecord::default(),
            items: vec![
                detail("/d/a.txt", TargetAction::Delete),
                detail(
                    "/d/b.txt",
                    TargetAction::Rename {
                        to: AbsPath::for_test("/d/e.txt"),
                        replace: false,
                    },
                ),
                released,
            ],
        };
        let changes = reversals(&details, None);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].action, ChangeAction::Create);
        assert_eq!(
            changes[0].hash_after,
            Some(ContentHash([1; 32]).to_string())
        );
        assert_eq!(
            changes[1].path,
            Path::from(nurt_testkit::paths::abs("/d/b.txt").as_str())
        );
        assert_eq!(
            changes[1].to,
            Some(Path::from(nurt_testkit::paths::abs("/d/b.txt").as_str()))
        );
        assert_eq!(
            changes[1].from,
            Some(Path::from(nurt_testkit::paths::abs("/d/e.txt").as_str()))
        );
        let only = [path("/d/b.txt")];
        assert_eq!(reversals(&details, Some(&only)).len(), 1);
    }

    /// Covers the case: undo outcome lists sources skipped and forced entries.
    #[test]
    fn undo_outcome_lists_sources_skipped_and_forced_entries() {
        let result = UndoOutcome {
            entry: OpId(9),
            scope: UndoScope::To,
            sources: vec![OpId(8), OpId(7)],
            restored: Vec::new(),
            unavailable: vec![path("/d/a.txt")],
            skipped: vec![SkippedEntry {
                op: OpId(6),
                session: Some(SessionId("other".to_owned())),
            }],
            forced: vec![Conflict {
                op: OpId(7),
                path: path("/d/b.txt"),
                kind: ConflictKind::LaterEntry { op: OpId(8) },
                expected: None,
                actual: None,
            }],
            merged: Vec::new(),
            irreversible: Vec::new(),
        };
        let outcome = undo_outcome("undo", result, None, None);
        assert!(outcome.changes.is_empty());
        let nurt_contracts::stage::StageData::Records(stream) = outcome.output.data else {
            panic!("the outcome has no records");
        };
        let records: Vec<Record> = stream.map(Result::unwrap).collect();
        let after = records[0].get("after").unwrap();
        assert_eq!(after.get("scope"), Some(&Value::Enum("to".to_owned())));
        assert_eq!(after.get("sources"), Some(&op_list(&[OpId(8), OpId(7)])));
        let forced = after.get("forced").and_then(Value::as_list).unwrap();
        assert_eq!(
            forced[0].get("difference"),
            Some(&Value::Enum("later_entry".to_owned()))
        );
        assert_eq!(forced[0].get("later"), Some(&Value::Int(8)));
        let skipped = after.get("skipped").and_then(Value::as_list).unwrap();
        assert_eq!(skipped[0].get("op"), Some(&Value::Int(6)));
        assert_eq!(records[0].get("op"), Some(&Value::Int(9)));
    }

    /// Covers the case: markers count entries and are absent for none.
    #[test]
    fn markers_count_entries_and_are_absent_for_none() {
        assert_eq!(marker(Irreversible::Purged, &[]), None);
        let entry = marker(Irreversible::Purged, &[OpId(1), OpId(2)]).unwrap();
        assert_eq!(entry.count, Some(2));
    }

    use nurt_contracts::log::{AfterState, BeforeState, TargetIndex};

    /// Builds the target outcome for the target and the action.
    fn outcome_of(target: &str, action: TargetAction) -> TargetOutcome {
        TargetOutcome {
            index: TargetIndex(0),
            path: path(target),
            action,
            mode: PreserveMode::Moved,
            bytes_held: 0,
            before: BeforeState {
                exists: true,
                size: Some(6),
                hash: Some(ContentHash([1; 32])),
                ..BeforeState::default()
            },
            after: Some(AfterState {
                exists: true,
                size: Some(5),
                hash: Some(ContentHash([2; 32])),
                ..AfterState::default()
            }),
            irreversible: None,
            notable: Vec::new(),
        }
    }

    /// Covers the case: numbers and counts saturate instead of wrapping.
    #[test]
    fn numbers_and_counts_saturate_instead_of_wrapping() {
        assert_eq!(number(0), Value::Int(0));
        assert_eq!(number(u64::MAX), Value::Int(i64::MAX));
        assert_eq!(
            number(u64::try_from(i64::MAX).unwrap()),
            Value::Int(i64::MAX)
        );
        assert_eq!(count(0), 0);
        assert_eq!(
            count(usize::MAX),
            u64::try_from(usize::MAX).unwrap_or(u64::MAX)
        );
        assert_eq!(op_list(&[]), Value::List(Vec::new()));
        assert_eq!(
            op_list(&[OpId(u64::MAX)]),
            Value::List(vec![Value::Int(i64::MAX)])
        );
    }

    /// Covers the case: restored items are reported with their actions sizes and hashes.
    #[test]
    #[allow(clippy::cognitive_complexity)] // one scenario with many checks
    fn restored_items_are_reported_with_their_actions_sizes_and_hashes() {
        let modified = change(&outcome_of("/d/a.txt", TargetAction::Append), None);
        assert_eq!(modified.action, ChangeAction::Modify);
        assert_eq!(modified.size_before, Some(Size::from_bytes(6)));
        assert_eq!(modified.size_after, Some(Size::from_bytes(5)));
        assert_eq!(modified.hash_before, Some(ContentHash([1; 32]).to_string()));
        assert_eq!(modified.hash_after, Some(ContentHash([2; 32]).to_string()));
        assert_eq!(modified.to, None);
    }

    /// Covers the case: restored items are reported with the paths of a creation a rename and a delete.
    #[test]
    fn restored_items_are_reported_with_the_paths_of_a_creation_a_rename_and_a_delete() {
        let created = change(&outcome_of("/d/ñüé", TargetAction::CreateTree), None);
        assert_eq!(created.action, ChangeAction::Create);
        assert_eq!(
            created.path,
            Path::from(nurt_testkit::paths::abs("/d/ñüé").as_str())
        );

        let moved = change(
            &outcome_of(
                "/d/a.txt",
                TargetAction::Rename {
                    to: AbsPath::for_test("/d/b.txt"),
                    replace: true,
                },
            ),
            None,
        );
        assert_eq!(moved.action, ChangeAction::Rename);
        assert_eq!(
            moved.path,
            Path::from(nurt_testkit::paths::abs("/d/b.txt").as_str())
        );
        assert_eq!(
            moved.to,
            Some(Path::from(nurt_testkit::paths::abs("/d/b.txt").as_str()))
        );
        assert_eq!(
            moved.from,
            Some(Path::from(nurt_testkit::paths::abs("/d/a.txt").as_str()))
        );

        let mut unchanged = outcome_of("/d/a.txt", TargetAction::Delete);
        unchanged.after = None;
        let removed = change(&unchanged, None);
        assert_eq!(removed.action, ChangeAction::Delete);
        assert_eq!(removed.size_after, None);
        assert_eq!(removed.hash_after, None);
    }

    /// Covers the case: reversing an entry reverses each action.
    #[test]
    fn reversing_an_entry_reverses_each_action() {
        let expected = [
            (TargetAction::Create, ChangeAction::Delete),
            (TargetAction::CreateTree, ChangeAction::Delete),
            (TargetAction::Link, ChangeAction::Delete),
            (TargetAction::Delete, ChangeAction::Create),
            (TargetAction::Append, ChangeAction::Truncate),
            (TargetAction::Attributes, ChangeAction::Attributes),
            (TargetAction::Modify, ChangeAction::Modify),
            (TargetAction::Replace, ChangeAction::Modify),
        ];
        for (action, reversed) in expected {
            let details = OperationDetails {
                record: OperationRecord::default(),
                items: vec![detail("/d/a.txt", action.clone())],
            };
            let changes = reversals(&details, None);
            assert_eq!(changes.len(), 1, "{action:?}");
            assert_eq!(changes[0].action, reversed, "{action:?}");
            assert_eq!(
                changes[0].path,
                Path::from(nurt_testkit::paths::abs("/d/a.txt").as_str())
            );
        }
    }

    /// Covers the case: items already undone or not selected are not reversed.
    #[test]
    fn items_already_undone_or_not_selected_are_not_reversed() {
        let mut undone = detail("/d/a.txt", TargetAction::Modify);
        undone.undone = true;
        let details = OperationDetails {
            record: OperationRecord::default(),
            items: vec![undone, detail("/d/b.txt", TargetAction::Modify)],
        };
        assert_eq!(reversals(&details, None).len(), 1);
        let nothing: [TargetPath; 0] = [];
        assert!(reversals(&details, Some(&nothing)).is_empty());
        let other = [path("/d/c.txt")];
        assert!(reversals(&details, Some(&other)).is_empty());
        let empty = OperationDetails {
            record: OperationRecord::default(),
            items: Vec::new(),
        };
        assert!(reversals(&empty, None).is_empty());
    }

    /// Covers the case: effect outcomes carry changes and markers only when there are some.
    #[test]
    fn effect_outcomes_carry_changes_and_markers_only_when_there_are_some() {
        let bare = outcome(
            effect("trash.pin", EffectStatus::Ok),
            Vec::new(),
            Vec::new(),
        );
        assert!(bare.changes.is_empty());
        assert!(bare.irreversible.is_empty());
        let marker = marker(Irreversible::Purged, &[OpId(1)]).unwrap();
        let full = outcome(
            effect("trash.purge", EffectStatus::Ok),
            vec![Change::new(
                nurt_testkit::paths::abs("/d/a.txt"),
                ChangeAction::Delete,
            )],
            vec![marker],
        );
        assert_eq!(full.changes.len(), 1);
        assert_eq!(full.irreversible.len(), 1);
    }

    /// Covers the case: every kind of difference is named for the language.
    #[test]
    fn every_kind_of_difference_is_named_for_the_language() {
        let named = |kind: ConflictKind| {
            let conflict = Conflict {
                op: OpId(3),
                path: path("/d/ñüé.txt"),
                kind,
                expected: Some(ContentHash([1; 32])),
                actual: None,
            };
            difference(&conflict)
        };
        for (kind, name) in [
            (ConflictKind::Modified, "modified"),
            (ConflictKind::Deleted, "deleted"),
            (ConflictKind::Created, "created"),
            (ConflictKind::TypeChanged, "type_changed"),
            (ConflictKind::BlobModified, "blob_modified"),
        ] {
            let value = named(kind);
            assert_eq!(value.get("difference"), Some(&Value::Enum(name.to_owned())));
            assert_eq!(value.get("later"), None);
            assert_eq!(value.get("op"), Some(&Value::Int(3)));
            assert_eq!(
                value.get("path"),
                Some(&Value::Path(nurt_testkit::paths::abs("/d/ñüé.txt")))
            );
            assert_eq!(
                value.get("expected"),
                Some(&Value::Text(ContentHash([1; 32]).to_string()))
            );
            assert_eq!(value.get("actual"), None);
        }
    }

    /// Covers the case: undoing an append truncates and undoing a truncate modifies.
    #[test]
    fn undoing_an_append_truncates_and_undoing_a_truncate_modifies() {
        assert_eq!(
            reverse_action(&TargetAction::Append),
            ChangeAction::Truncate
        );
        assert_eq!(
            reverse_action(&TargetAction::Truncate),
            ChangeAction::Modify
        );
        assert_eq!(reverse_action(&TargetAction::Create), ChangeAction::Delete);
        assert_eq!(reverse_action(&TargetAction::Delete), ChangeAction::Create);
    }

    /// Covers the case: provider targets are shown as keys.
    #[test]
    fn provider_targets_are_shown_as_keys() {
        use nurt_contracts::fs::{ProviderKey, ProviderScheme};

        let key = TargetPath::Provider(ProviderKey {
            scheme: ProviderScheme("env".to_owned()),
            segments: Vec::new(),
            value: Some("PATH".to_owned()),
        });
        assert_eq!(target_text(&key), "env:@PATH");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
