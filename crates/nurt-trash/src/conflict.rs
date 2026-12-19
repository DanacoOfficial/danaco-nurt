// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::conflict
// Responsibility:   Undo check: comparison of the current state of items with the log.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Undo check: comparison of the current state of items with the log.
//!
//! Before an undo or redo writes anything, every item of the plan is compared
//! with the state the log recorded after the change: the target must have
//! the recorded hash, kind, size and permission bits, a deleted target must
//! still be absent, and the preserved content of an overwritten or deleted
//! file must still have the hash it had before the change. The module also
//! builds the language errors of `undo` and `redo`.

use std::collections::{BTreeMap, HashMap};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, ContentHash, FileKind, Follow, Fs, FsErrorKind, PathKey, ProviderKey,
};
use nurt_contracts::log::{
    AfterState, BeforeState, Conflict, ConflictKind, EntryState, Expect, ExpiryReason, OpId,
    OpState, PreserveMode, TargetAction, TargetIndex, TargetOutcome, TargetPath,
};
use nurt_contracts::value::Bytes;
use serde_json::Value;

use crate::history;
use crate::manifest::TargetRole;
use crate::store::LogCtx;

/// Identity of an item address: the volume path key of a file system entry,
/// or the provider key. Spellings that denote the same entry have equal keys.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ItemKey {
    /// File system entry.
    Fs(PathKey),
    /// Provider key or value.
    Provider(ProviderKey),
}

/// Current state of an address.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Observed {
    /// The entry exists.
    pub(crate) exists: bool,
    /// Kind of the entry.
    pub(crate) kind: Option<FileKind>,
    /// Size of a regular file, or the length of the target of a link.
    pub(crate) size: Option<u64>,
    /// Permission bits.
    pub(crate) mode: Option<u32>,
    /// Content hash, computed only when requested.
    pub(crate) hash: Option<ContentHash>,
}

/// Read access to the current state of items and to preserved content.
pub(crate) trait TargetProbe {
    /// Current state of an address; the content hash is computed only when
    /// `with_hash` is true and the address is a regular file or a value.
    fn observe(&self, path: &TargetPath, with_hash: bool) -> Result<Observed>;

    /// Identity key of an address.
    fn item_key(&self, path: &TargetPath) -> Result<ItemKey>;

    /// Addresses of the entries inside the directory at `path`; empty when
    /// the address is no directory or the probe reads no file system.
    fn children(&self, _path: &TargetPath) -> Result<Vec<TargetPath>> {
        Ok(Vec::new())
    }

    /// Hashes of the content preserved for the items `indexes` of entry
    /// `op`, read from the entry once for all of them; an item for which the
    /// entry keeps no preserved content is absent from the map.
    fn blob_hashes(
        &self,
        op: OpId,
        indexes: &[TargetIndex],
    ) -> Result<HashMap<TargetIndex, ContentHash>>;

    /// Contents that the merge of an undo needs for the item `target` of
    /// entry `op`. Without a store of contents there is nothing to merge.
    fn merge_source(&self, _op: OpId, _target: &TargetOutcome) -> Result<MergeSource> {
        Ok(MergeSource::NotApplicable)
    }
}

/// Contents of a file for the merge that undoes the changes of one operation
/// inside the current content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MergeSource {
    /// The item is no change of the content of a file that exists now, so
    /// there is nothing to merge.
    NotApplicable,
    /// The content after the operation was not kept (large or binary content,
    /// or an entry written before the log kept it).
    NotKept,
    /// The content before and after the operation and the content now.
    Texts {
        /// Content before the operation.
        before: Vec<u8>,
        /// Content after the operation, the common ancestor.
        after: Vec<u8>,
        /// Content now.
        current: Vec<u8>,
    },
}

/// Largest file that the merge reads, in bytes.
const MERGE_READ_LIMIT: u64 = 8 * 1024 * 1024;

/// Why the merge of `on_conflict: force` cannot undo an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Later changes touch the changes of the operation: the lines of the
    /// current content, first and last, counted from 1.
    Overlap(Vec<(usize, usize)>),
    /// The content is binary, not UTF-8 or too large.
    NotText,
    /// The log kept no content after the operation.
    NotKept,
    /// Several operations of the selection changed the file.
    SeveralOperations,
    /// The difference is no change of text content (`on_conflict: merge`).
    NotContentChange(ConflictKind),
    /// A later entry did more than change the content (`on_conflict: merge`).
    LaterEntryBeyondContent(OpId),
}

/// Item that the merge of `on_conflict: force` cannot undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refused {
    /// Entry whose item cannot be merged.
    pub(crate) op: OpId,
    /// Item.
    pub(crate) path: TargetPath,
    /// Reason.
    pub(crate) reason: Refusal,
}

/// Lines as shown to the language: `4` or `4-6`.
pub(crate) fn lines_text(lines: &[(usize, usize)]) -> String {
    let parts: Vec<String> = lines
        .iter()
        .map(|&(first, last)| {
            if first == last {
                first.to_string()
            } else {
                format!("{first}-{last}")
            }
        })
        .collect();
    parts.join(", ")
}

/// `E_LOG_CONFLICT` for items that the merge of `on_conflict: force`
/// cannot undo, with the lines that overlap; nothing changed.
pub(crate) fn merge_refused_error(refused: &[Refused], fixes: &[String]) -> Error {
    let overlapping = refused
        .iter()
        .any(|found| matches!(found.reason, Refusal::Overlap(_)));
    let message = format!(
        "{} changed after the operation where the operation also changed it, or cannot be merged; nothing changed, \
         on_conflict: restore restores the whole file and removes the later changes",
        count_phrase(refused.len(), "item")
    );
    let listed: Vec<serde_json::Value> = refused
        .iter()
        .map(|found| {
            let (reason, lines) = match &found.reason {
                Refusal::Overlap(lines) => ("overlap", lines_text(lines)),
                Refusal::NotText => ("not_text", String::new()),
                Refusal::NotKept => ("content_not_kept", String::new()),
                Refusal::SeveralOperations => ("several_operations", String::new()),
                Refusal::NotContentChange(_) => ("not_content_change", String::new()),
                Refusal::LaterEntryBeyondContent(_) => {
                    ("later_entry_beyond_content", String::new())
                }
            };
            let mut listed = serde_json::Map::new();
            listed.insert("op".into(), found.op.0.into());
            listed.insert("path".into(), display_path(&found.path).into());
            listed.insert("reason".into(), reason.into());
            listed.insert("lines".into(), lines.into());
            match &found.reason {
                Refusal::NotContentChange(kind) => {
                    let difference = serde_json::to_value(kind)
                        .ok()
                        .and_then(|value| value.get("kind").cloned())
                        .unwrap_or(serde_json::Value::Null);
                    listed.insert("difference".into(), difference);
                }
                Refusal::LaterEntryBeyondContent(later) => {
                    listed.insert("later".into(), later.0.into());
                }
                _ => {}
            }
            serde_json::Value::Object(listed)
        })
        .collect();
    let overriding = refused.iter().any(|found| {
        matches!(
            found.reason,
            Refusal::NotContentChange(_) | Refusal::LaterEntryBeyondContent(_)
        )
    });
    let mut error = Error::new(ErrorCode::LogConflict, message)
        .with_problem(if overlapping {
            "overlap"
        } else {
            "not_mergeable"
        })
        .with_detail("overlaps", serde_json::Value::from(listed));
    for fix in fixes {
        error = error.with_fix(fix.replace("on_conflict: force", "on_conflict: restore"));
    }
    if overriding {
        for fix in fixes
            .iter()
            .filter(|fix| fix.contains("on_conflict: force"))
        {
            error = error.with_fix(fix.clone());
        }
    }
    error
}

/// Hashes of preserved content by entry and target index.
pub(crate) type BlobHashes = HashMap<(OpId, TargetIndex), ContentHash>;

/// State an address must have for the undo of an item to proceed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Expected {
    /// Nothing exists at the address.
    Absent,
    /// An entry exists; every known field must match.
    Present {
        /// Kind.
        kind: Option<FileKind>,
        /// Size of a regular file.
        size: Option<u64>,
        /// Permission bits.
        mode: Option<u32>,
        /// Content hash.
        hash: Option<ContentHash>,
    },
}

impl Expected {
    /// State recorded after the change.
    pub(crate) fn after(after: &AfterState) -> Self {
        if after.exists {
            Self::Present {
                kind: after.kind,
                size: after.size,
                mode: after.mode,
                hash: after.hash,
            }
        } else {
            Self::Absent
        }
    }

    /// State recorded before the change; it is the state after an older
    /// change of the same address.
    pub(crate) fn before(before: &BeforeState) -> Self {
        if before.exists {
            Self::Present {
                kind: before.kind,
                size: before.size,
                mode: before.mode,
                hash: before.hash,
            }
        } else {
            Self::Absent
        }
    }

    /// Recorded content hash.
    pub(crate) fn hash(&self) -> Option<ContentHash> {
        match self {
            Self::Absent => None,
            Self::Present { hash, .. } => *hash,
        }
    }

    /// Expected state handed to the restoring transaction, which checks it
    /// atomically with the change.
    pub(crate) fn to_expect(&self) -> Expect {
        match self {
            Self::Absent => Expect::Absent,
            Self::Present {
                hash: Some(hash), ..
            } => Expect::Hash(*hash),
            Self::Present { hash: None, .. } => Expect::Unchecked,
        }
    }

    /// Difference between the expected and the observed state.
    pub(crate) fn classify(&self, observed: &Observed) -> Option<ConflictKind> {
        let Self::Present {
            kind,
            size,
            mode,
            hash,
        } = self
        else {
            return observed.exists.then_some(ConflictKind::Created);
        };
        if !observed.exists {
            return Some(ConflictKind::Deleted);
        }
        if differs(*kind, observed.kind) {
            return Some(ConflictKind::TypeChanged);
        }
        let changed = differs(*size, observed.size)
            || differs(*mode, observed.mode)
            || differs(*hash, observed.hash);
        changed.then_some(ConflictKind::Modified)
    }

    /// Returns whether the expectation requires a hash.
    fn wants_hash(&self) -> bool {
        self.hash().is_some()
    }
}

/// Returns whether the observed value differs from the expected value.
fn differs<T: PartialEq>(expected: Option<T>, observed: Option<T>) -> bool {
    matches!((expected, observed), (Some(expected), Some(observed)) if expected != observed)
}

/// Current state of a file system entry, without following a final link.
///
/// A missing entry, or a missing directory on the way to it, is reported as
/// absent. Fails with the file system error otherwise.
pub(crate) fn observe_fs(fs: &dyn Fs, path: &AbsPath, with_hash: bool) -> Result<Observed> {
    let meta = match fs.metadata(path, Follow::NoFollow) {
        Ok(meta) => meta,
        Err(error)
            if matches!(
                error.kind,
                FsErrorKind::NotFound | FsErrorKind::NotADirectory
            ) =>
        {
            return Ok(Observed::default());
        }
        Err(error) => return Err(error.into()),
    };
    let is_file = meta.kind == FileKind::File;
    let hash = if with_hash && is_file {
        Some(fs.content_hash(path)?)
    } else {
        None
    };
    // The size of a link is the length of its target, which tells a link that
    // another program replaced by a link to another place from the original.
    let has_size = is_file || meta.kind == FileKind::Symlink;
    Ok(Observed {
        exists: true,
        kind: Some(meta.kind),
        size: has_size.then_some(meta.size),
        mode: Some(meta.mode),
        hash,
    })
}

/// Identity key of an address on the file system interface.
///
/// Fails when the volume of a file system path cannot be determined.
pub(crate) fn fs_item_key(fs: &dyn Fs, path: &TargetPath) -> Result<ItemKey> {
    match path {
        TargetPath::Fs(path) => Ok(ItemKey::Fs(fs.path_key(path)?)),
        TargetPath::Provider(key) => Ok(ItemKey::Provider(key.clone())),
    }
}

/// Destination of a rename within one volume, recorded by a single record.
/// A rename across volumes has one record per volume, each describing its
/// own address.
fn local_rename(target: &TargetOutcome, role: TargetRole) -> Option<&AbsPath> {
    match &target.action {
        TargetAction::Rename { to, .. } if role == TargetRole::Whole => Some(to),
        _ => None,
    }
}

/// Addresses changed by a recorded target: the target and, for a rename
/// within one volume, its destination.
pub(crate) fn addresses(target: &TargetOutcome, role: TargetRole) -> Vec<TargetPath> {
    match local_rename(target, role) {
        Some(to) => vec![target.path.clone(), TargetPath::Fs(to.clone())],
        None => vec![target.path.clone()],
    }
}

/// Address where the entry changed by a target is found after the change:
/// the destination of a rename within one volume, otherwise the target
/// itself.
pub(crate) fn primary(target: &TargetOutcome, role: TargetRole) -> TargetPath {
    match local_rename(target, role) {
        Some(to) => TargetPath::Fs(to.clone()),
        None => target.path.clone(),
    }
}

/// Expected current state of every address of a target: the state recorded
/// after the change. For a rename within one volume the source must be free
/// and the after-state describes the entry at the destination.
pub(crate) fn expected_after(
    target: &TargetOutcome,
    role: TargetRole,
) -> Vec<(TargetPath, Expected)> {
    let Some(after) = &target.after else {
        return Vec::new();
    };
    if target.action == TargetAction::Attributes {
        // A change of attributes records the kind and the permissions only;
        // the size and the content are not its business, and a later write
        // of the content does not make it a conflict.
        let expected = match Expected::after(after) {
            Expected::Present { kind, mode, .. } => Expected::Present {
                kind,
                size: None,
                mode,
                hash: None,
            },
            absent => absent,
        };
        return vec![(target.path.clone(), expected)];
    }
    match local_rename(target, role) {
        Some(to) => vec![
            (target.path.clone(), Expected::Absent),
            (TargetPath::Fs(to.clone()), Expected::after(after)),
        ],
        None => vec![(target.path.clone(), Expected::after(after))],
    }
}

/// Native bytes of a file system address that is not valid Unicode, which
/// [`display_path`] shows with U+FFFD; `None` for any other address.
pub(crate) fn raw_path(path: &TargetPath) -> Option<Bytes> {
    match path {
        TargetPath::Fs(path) => path.raw_bytes(),
        TargetPath::Provider(_) => None,
    }
}

/// Address in the form shown to the language: a path, or a provider key as
/// `scheme:segment/segment` with `@value` for a value.
pub(crate) fn display_path(path: &TargetPath) -> String {
    match path {
        TargetPath::Fs(path) => path.to_language_string(),
        TargetPath::Provider(key) => {
            let mut text = format!("{}:{}", key.scheme.0, key.segments.join("/"));
            if let Some(value) = &key.value {
                text.push('@');
                text.push_str(value);
            }
            text
        }
    }
}

/// Compares one address with its expected state.
///
/// The hash is read only when the expected state has one; a difference found
/// without it is reported with the hash of the file as it is now, so that
/// `actual` is not empty for a file that exists.
///
/// Fails when the address cannot be read.
pub(crate) fn check_address<P>(
    probe: &P,
    op: OpId,
    path: &TargetPath,
    expected: &Expected,
) -> Result<Option<Conflict>>
where
    P: TargetProbe + ?Sized,
{
    let mut observed = probe.observe(path, expected.wants_hash())?;
    let Some(kind) = expected.classify(&observed) else {
        return Ok(None);
    };
    if observed.hash.is_none() && observed.kind == Some(FileKind::File) {
        observed = probe.observe(path, true)?;
    }
    Ok(Some(Conflict {
        op,
        path: path.clone(),
        kind,
        expected: expected.hash(),
        actual: observed.hash,
    }))
}

/// Hash of the content that the address has now, for the conflicts that are
/// not found by comparing the address with its expected state (a later entry,
/// a foreign child); `None` for an address that is not a file or does not
/// exist.
///
/// Fails when the address cannot be read.
pub(crate) fn current_hash<P>(probe: &P, path: &TargetPath) -> Result<Option<ContentHash>>
where
    P: TargetProbe + ?Sized,
{
    Ok(probe.observe(path, true)?.hash)
}

/// Hash recorded before the change for a target whose preserved content is
/// compared with it.
///
/// Deleted and overwritten files are preserved by keeping the old file
/// itself; a process that kept it open can still write to it. Copies and
/// clones are private to the log and are not checked.
fn checked_blob(target: &TargetOutcome) -> Option<ContentHash> {
    let keeps_old_file = matches!(
        target.mode,
        PreserveMode::Moved
            | PreserveMode::Exchange
            | PreserveMode::ReplaceBackup
            | PreserveMode::Hardlink
    );
    if keeps_old_file && target.before.kind == Some(FileKind::File) {
        target.before.hash
    } else {
        None
    }
}

/// Hashes of the preserved content of every target that [`check_blob`]
/// compares, with one call of [`TargetProbe::blob_hashes`] per entry.
///
/// Fails when the preserved content of an entry cannot be read.
pub(crate) fn preserved_hashes<'t, P>(
    probe: &P,
    targets: impl IntoIterator<Item = (OpId, &'t TargetOutcome)>,
) -> Result<BlobHashes>
where
    P: TargetProbe + ?Sized,
{
    let mut wanted: BTreeMap<OpId, Vec<TargetIndex>> = BTreeMap::new();
    for (op, target) in targets {
        if checked_blob(target).is_some() {
            wanted.entry(op).or_default().push(target.index);
        }
    }
    let mut hashes = BlobHashes::new();
    for (op, indexes) in wanted {
        for (index, hash) in probe.blob_hashes(op, &indexes)? {
            hashes.insert((op, index), hash);
        }
    }
    Ok(hashes)
}

/// Compares the preserved content of an item, hashed by
/// [`preserved_hashes`], with the hash recorded before the change.
///
/// Fails with `E_TRASH_CORRUPT` when the preserved content is missing.
pub(crate) fn check_blob(
    hashes: &BlobHashes,
    op: OpId,
    target: &TargetOutcome,
) -> Result<Option<Conflict>> {
    let Some(recorded) = checked_blob(target) else {
        return Ok(None);
    };
    match hashes.get(&(op, target.index)).copied() {
        None => Err(corrupt_error(op).with_problem("missing_preserved_content")),
        Some(found) if found != recorded => Ok(Some(Conflict {
            op,
            path: target.path.clone(),
            kind: ConflictKind::BlobModified,
            expected: Some(recorded),
            actual: Some(found),
        })),
        Some(_) => Ok(None),
    }
}

/// Current state of items on the file system and the providers of the
/// log store, and the preserved content of its entries.
///
/// Provider values are compared by existence only: the log records no
/// hash of a provider value after the change.
impl TargetProbe for LogCtx {
    /// Observes the state of the path, optionally with its content hash.
    fn observe(&self, path: &TargetPath, with_hash: bool) -> Result<Observed> {
        match path {
            TargetPath::Fs(path) => observe_fs(self.fs.as_ref(), path, with_hash),
            TargetPath::Provider(key) => {
                let provider = self.provider(&key.scheme).ok_or_else(|| {
                    Error::new(
                        ErrorCode::NotFound,
                        format!(
                            "no provider serves the scheme {}; enable it to undo its values",
                            key.scheme.0
                        ),
                    )
                })?;
                Ok(Observed {
                    exists: provider.get(key)?.is_some(),
                    ..Observed::default()
                })
            }
        }
    }

    /// Returns the key that identifies the item at the path.
    fn item_key(&self, path: &TargetPath) -> Result<ItemKey> {
        fs_item_key(self.fs.as_ref(), path)
    }

    /// Returns the children of the directory at the path.
    fn children(&self, path: &TargetPath) -> Result<Vec<TargetPath>> {
        let TargetPath::Fs(dir) = path else {
            return Ok(Vec::new());
        };
        let entries = match self.fs.read_dir(dir) {
            Ok(entries) => entries,
            Err(error)
                if matches!(
                    error.kind,
                    FsErrorKind::NotFound | FsErrorKind::NotADirectory
                ) =>
            {
                return Ok(Vec::new());
            }
            Err(error) => return Err(error.into()),
        };
        let mut found = Vec::new();
        for entry in entries {
            let entry = entry?;
            found.push(TargetPath::Fs(AbsPath::new(
                dir.as_path().join(&entry.name),
            )?));
        }
        Ok(found)
    }

    /// Returns the content hashes of the blobs of the operation for the given targets.
    fn blob_hashes(
        &self,
        op: OpId,
        indexes: &[TargetIndex],
    ) -> Result<HashMap<TargetIndex, ContentHash>> {
        let mut hashes = HashMap::with_capacity(indexes.len());
        for (index, data) in history::preserved_files(self, op, indexes)? {
            let data = match data {
                history::PreservedData::File(data) => data,
                history::PreservedData::Inline(hash) => {
                    hashes.insert(index, hash);
                    continue;
                }
            };
            match self.fs.content_hash(&data) {
                Ok(hash) => {
                    hashes.insert(index, hash);
                }
                Err(error) if error.kind == FsErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(hashes)
    }

    /// Returns the source of the merge for the target of the operation.
    fn merge_source(&self, op: OpId, target: &TargetOutcome) -> Result<MergeSource> {
        let TargetPath::Fs(path) = &target.path else {
            return Ok(MergeSource::NotApplicable);
        };
        let changes_content = matches!(
            target.action,
            TargetAction::Modify | TargetAction::Append | TargetAction::Truncate
        );
        if !changes_content || !target.before.exists {
            return Ok(MergeSource::NotApplicable);
        }
        let size = match self.fs.metadata(path, Follow::NoFollow) {
            Ok(meta) if meta.kind == FileKind::File => meta.size,
            Ok(_) => return Ok(MergeSource::NotApplicable),
            Err(error) if error.kind == FsErrorKind::NotFound => {
                return Ok(MergeSource::NotApplicable);
            }
            Err(error) => return Err(error.into()),
        };
        let (parts, _) = history::stored_parts(self, op)?;
        let records = history::record_index(&parts);
        let Some((entry, record)) = records.get(&target.index).copied() else {
            return Ok(MergeSource::NotApplicable);
        };
        let Some(after) = record
            .after
            .as_ref()
            .and_then(|after| after.content.clone())
        else {
            return Ok(MergeSource::NotKept);
        };
        if size > MERGE_READ_LIMIT {
            return Ok(MergeSource::NotKept);
        }
        let before = if let Some(inline) = &record.before.inline {
            inline.clone()
        } else if record.before.store == PreserveMode::Append {
            let kept = usize::try_from(record.before.size.unwrap_or(0)).unwrap_or(usize::MAX);
            match after.get(..kept) {
                Some(prefix) => prefix.to_vec(),
                None => return Ok(MergeSource::NotKept),
            }
        } else if let Some(name) = record.before.blob.as_deref() {
            crate::manifest::read_bytes(self.fs.as_ref(), &entry.resolve(name)?)?
        } else {
            return Ok(MergeSource::NotKept);
        };
        let current = crate::manifest::read_bytes(self.fs.as_ref(), path)?;
        Ok(MergeSource::Texts {
            before,
            after,
            current,
        })
    }
}

/// `E_LOG_NOOP` for an entry that cannot be undone or redone in its
/// state, or that does not exist (`state: None`).
pub(crate) fn noop_error(op: OpId, state: Option<EntryState>) -> Error {
    let message = match state.and_then(OpState::from_entry) {
        None if state.is_some() => {
            format!(
                "operation {} is still in progress; retry after it completes",
                op.0
            )
        }
        None => format!(
            "operation {} is not in the trash; list operations with history",
            op.0
        ),
        Some(OpState::Undone) => format!(
            "operation {} is already undone; list operations with history",
            op.0
        ),
        Some(_) => format!("operation {} has nothing left to restore", op.0),
    };
    let error = Error::new(ErrorCode::LogNoop, message).with_detail("op", Value::from(op.0));
    match state {
        Some(state) => error.with_detail("state", state_value(state)),
        None => error,
    }
}

/// `E_LOG_NOOP` for paths of an operation whose changes are already undone,
/// while the operation itself is committed or partial.
pub(crate) fn paths_undone_error(op: OpId, state: EntryState) -> Error {
    Error::new(
        ErrorCode::LogNoop,
        format!(
            "the changes of these paths in operation {op} are already undone; list its items with history {op} details: true",
            op = op.0
        ),
    )
    .with_problem("already_undone")
    .with_detail("op", Value::from(op.0))
    .with_detail("state", state_value(state))
}

/// `E_LOG_NOOP` for an entry of `erase`: the command removed its targets
/// on request without keeping their content, so there is nothing to restore.
pub(crate) fn erased_error(op: OpId) -> Error {
    Error::new(
        ErrorCode::LogNoop,
        format!(
            "operation {} cannot be undone: it was an erase and its content was not kept on request; only the record of the operation remains in the log",
            op.0
        ),
    )
    .with_detail("op", Value::from(op.0))
    .with_problem("not_kept_on_request")
}

/// `E_LOG_NOOP` when the selection is empty.
pub(crate) fn nothing_error(message: &str) -> Error {
    Error::new(ErrorCode::LogNoop, message)
}

/// `E_TRASH_EXPIRED` listing the expired entries of the selection, each with
/// the reason why it expired when the log knows it. The detail `reasons`
/// maps the number of an entry to the stable name of its reason.
pub(crate) fn expired_error(entries: &[(OpId, Option<ExpiryReason>)]) -> Error {
    let numbers: Vec<u64> = entries.iter().map(|(op, _)| op.0).collect();
    let causes: Vec<String> = entries
        .iter()
        .filter_map(|(op, reason)| {
            reason.map(|reason| format!("{}: {}", op.0, expiry_cause(reason)))
        })
        .collect();
    let mut message = format!(
        "{} of the selection expired and can no longer be undone",
        count_phrase(numbers.len(), "operation")
    );
    if !causes.is_empty() {
        message.push_str(&format!(" ({})", causes.join("; ")));
    }
    message.push_str("; nothing changed, select later operations");
    let reasons: serde_json::Map<String, Value> = entries
        .iter()
        .filter_map(|(op, reason)| {
            reason.map(|reason| (op.0.to_string(), Value::from(reason.as_str())))
        })
        .collect();
    Error::new(ErrorCode::TrashExpired, message)
        .with_detail("expired", Value::from(numbers))
        .with_detail("reasons", Value::Object(reasons))
}

/// Plain statement of why the trash released an entry.
pub(crate) fn expiry_cause(reason: ExpiryReason) -> &'static str {
    match reason {
        ExpiryReason::Ops => "it fell out of the step limit of the trash (nurt-log.max_ops)",
        ExpiryReason::Time => "its time in the trash ran out (nurt-trash.max_age)",
        ExpiryReason::Size => {
            "it was released for the size budget of the trash (nurt-trash.max_size)"
        }
        ExpiryReason::Space => "it was released to give free space on the volume to other programs",
        ExpiryReason::Purge => "it was released by trash.purge",
        ExpiryReason::Irreversible => "it left nothing to restore",
        _ => "it expired",
    }
}

/// `E_TRASH_CORRUPT` for an entry that failed its integrity check.
pub(crate) fn corrupt_error(op: OpId) -> Error {
    Error::new(
        ErrorCode::TrashCorrupt,
        format!(
            "operation {} failed its integrity check; its data is kept for salvage",
            op.0
        ),
    )
    .with_detail("op", Value::from(op.0))
}

/// `E_LOG_CONFLICT` listing the differences, with ready programs that
/// resolve them.
pub(crate) fn conflict_error(conflicts: &[Conflict], fixes: &[String]) -> Error {
    let later = has_later_entry(conflicts);
    let message = format!(
        "{} changed after the operation; nothing changed, choose on_conflict: {}",
        count_phrase(conflicts.len(), "item"),
        if later {
            "force or include_later"
        } else {
            "force or restore (the change was made outside the log, so include_later has no later entry to undo)"
        }
    );
    let mut error = Error::new(ErrorCode::LogConflict, message).with_detail(
        "conflicts",
        serde_json::to_value(conflicts).unwrap_or_default(),
    );
    for fix in offered_fixes(conflicts, fixes) {
        error = error.with_fix(fix.clone());
    }
    error
}

/// Whether a later entry of the log changed an item, which
/// `on_conflict: include_later` can undo with the operation.
fn has_later_entry(conflicts: &[Conflict]) -> bool {
    conflicts
        .iter()
        .any(|found| matches!(found.kind, ConflictKind::LaterEntry { .. }))
}

/// The ready programs that can resolve the conflicts: `include_later` only
/// when a later entry of the log changed an item, since for a change made
/// outside the log it fails with the same conflict.
fn offered_fixes<'a>(conflicts: &[Conflict], fixes: &'a [String]) -> Vec<&'a String> {
    let later = has_later_entry(conflicts);
    fixes
        .iter()
        .filter(|fix| later || !fix.contains("include_later"))
        .collect()
}

/// `E_LOG_CONFLICT` for `on_conflict: partial` when items differ from the log:
/// the same differences and programs as [`conflict_error`], with a message that
/// states that `partial` decides only items released for space, not differences.
pub(crate) fn partial_conflict_error(conflicts: &[Conflict], fixes: &[String]) -> Error {
    let mut error = conflict_error(conflicts, fixes);
    error.message = format!(
        "{} changed after the operation; nothing changed, on_conflict: partial applies only to items released for space, choose on_conflict: {}",
        count_phrase(conflicts.len(), "item"),
        if has_later_entry(conflicts) {
            "force, restore or include_later"
        } else {
            "force or restore"
        }
    );
    error
}

/// `E_LOG_CONFLICT` for `on_conflict: abort`: only the fact of the abort
/// and the number of differences are reported.
pub(crate) fn aborted_error(count: usize) -> Error {
    Error::new(
        ErrorCode::LogConflict,
        format!(
            "the undo found {} and was aborted; nothing changed",
            count_phrase(count, "difference")
        ),
    )
    .with_problem("aborted")
    .with_detail("count", Value::from(count))
}

/// `E_LOG_PARTIAL` for a selection with items released for space when
/// the call asked for whole entries.
pub(crate) fn partial_error(
    ops: &[OpId],
    available: &[TargetPath],
    unavailable: &[TargetPath],
) -> Error {
    let numbers: Vec<u64> = ops.iter().map(|op| op.0).collect();
    let released = match unavailable.len() {
        1 => "1 item was".to_owned(),
        count => format!("{count} items were"),
    };
    let message = format!(
        "{released} released for space; nothing changed, use on_conflict: partial to undo the remaining items"
    );
    let error = Error::new(ErrorCode::LogPartial, message)
        .with_detail(
            "available",
            serde_json::to_value(available).unwrap_or_default(),
        )
        .with_detail(
            "unavailable",
            serde_json::to_value(unavailable).unwrap_or_default(),
        );
    match numbers.as_slice() {
        [single] => error.with_detail("op", Value::from(*single)),
        _ => error.with_detail("ops", Value::from(numbers)),
    }
}

/// `E_IO` for an undo or redo that the log cannot record: the log did
/// not start, or it assigned no entry to the restoring operation.
pub(crate) fn unrecorded_error() -> Error {
    Error::new(
        ErrorCode::Io,
        "the trash is not available, so the restoration cannot be recorded; nothing changed, run doctor for the cause",
    )
    .with_problem("log_unavailable")
}

/// `E_ROLLBACK_FAILED` listing the items that were not restored.
pub(crate) fn rollback_failed_error(failed: &[TargetPath]) -> Error {
    Error::new(
        ErrorCode::RollbackFailed,
        format!(
            "{} could not be restored; restore them from the listed paths",
            count_phrase(failed.len(), "item")
        ),
    )
    .with_detail("failed", serde_json::to_value(failed).unwrap_or_default())
}

/// Converts the state of the entry into a value.
fn state_value(state: EntryState) -> Value {
    match OpState::from_entry(state) {
        Some(listed) => Value::from(listed.as_str()),
        None => serde_json::to_value(state).unwrap_or_default(),
    }
}

/// Returns the count followed by the noun in the singular or the plural.
pub(crate) fn count_phrase(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::fs::{ContentHash, FileKind};
    use nurt_contracts::log::{
        AfterState, BeforeState, ConflictKind, EntryState, Expect, ExpiryReason, OpId, TargetPath,
    };

    use super::{
        Expected, Observed, aborted_error, noop_error, observe_fs, partial_error,
        rollback_failed_error,
    };
    use crate::undo::testkit::{TestLog, abs, hash_of};

    /// Builds the observation of an existing file with the hash.
    fn file(hash: ContentHash) -> Observed {
        Observed {
            exists: true,
            kind: Some(FileKind::File),
            size: Some(1),
            mode: Some(0o644),
            hash: Some(hash),
        }
    }

    /// Builds the expectation of a present file with the hash.
    fn present(hash: ContentHash) -> Expected {
        Expected::Present {
            kind: Some(FileKind::File),
            size: Some(1),
            mode: Some(0o644),
            hash: Some(hash),
        }
    }

    /// Covers the case: classify reports each kind of difference.
    #[test]
    fn classify_reports_each_kind_of_difference() {
        let a = hash_of(b"a");
        let b = hash_of(b"b");
        assert_eq!(present(a).classify(&file(a)), None);
        assert_eq!(present(a).classify(&file(b)), Some(ConflictKind::Modified));
        assert_eq!(
            present(a).classify(&Observed::default()),
            Some(ConflictKind::Deleted)
        );
        let directory = Observed {
            kind: Some(FileKind::Directory),
            hash: None,
            ..file(a)
        };
        assert_eq!(
            present(a).classify(&directory),
            Some(ConflictKind::TypeChanged)
        );
        let chmod = Observed {
            mode: Some(0o600),
            ..file(a)
        };
        assert_eq!(present(a).classify(&chmod), Some(ConflictKind::Modified));
        assert_eq!(
            Expected::Absent.classify(&file(a)),
            Some(ConflictKind::Created)
        );
        assert_eq!(Expected::Absent.classify(&Observed::default()), None);
    }

    /// Covers the case: unknown fields are not compared.
    #[test]
    fn unknown_fields_are_not_compared() {
        let a = hash_of(b"a");
        let loose = Expected::Present {
            kind: None,
            size: None,
            mode: None,
            hash: None,
        };
        assert_eq!(loose.classify(&file(a)), None);
        assert_eq!(loose.to_expect(), Expect::Unchecked);
        assert_eq!(present(a).to_expect(), Expect::Hash(a));
        assert_eq!(Expected::Absent.to_expect(), Expect::Absent);
    }

    /// Covers the case: expected states follow recorded existence.
    #[test]
    fn expected_states_follow_recorded_existence() {
        let gone = AfterState {
            exists: false,
            ..AfterState::default()
        };
        assert_eq!(Expected::after(&gone), Expected::Absent);
        let absent = BeforeState {
            exists: false,
            ..BeforeState::default()
        };
        assert_eq!(Expected::before(&absent), Expected::Absent);
        let kept = BeforeState {
            exists: true,
            hash: Some(hash_of(b"x")),
            ..BeforeState::default()
        };
        assert_eq!(Expected::before(&kept).hash(), Some(hash_of(b"x")));
    }

    /// Checks that observe fs reports missing entries as absent.
    #[test]
    fn observe_fs_reports_missing_entries_as_absent() {
        let log = TestLog::new();
        log.put("/home/user/a", b"abc");
        log.put_dir("/home/user/d");
        log.with_fs(|fs| {
            let found = observe_fs(fs, &abs("/home/user/a"), true).unwrap();
            assert!(found.exists);
            assert_eq!(found.size, Some(3));
            assert_eq!(found.hash, Some(hash_of(b"abc")));
            let unhashed = observe_fs(fs, &abs("/home/user/a"), false).unwrap();
            assert_eq!(unhashed.hash, None);
            let directory = observe_fs(fs, &abs("/home/user/d"), true).unwrap();
            assert_eq!(
                (directory.kind, directory.size, directory.hash),
                (Some(FileKind::Directory), None, None)
            );
            let missing = observe_fs(fs, &abs("/home/user/none"), true).unwrap();
            assert_eq!(missing, Observed::default());
            let failing = observe_fs(fs, &abs("/denied/a"), true).unwrap_err();
            assert_eq!(failing.code, ErrorCode::Permission);
        });
    }

    /// Checks that errors carry codes and details.
    #[test]
    fn errors_carry_codes_and_details() {
        let noop = noop_error(OpId(4), Some(EntryState::Undone));
        assert_eq!(noop.code, ErrorCode::LogNoop);
        assert_eq!(noop.details["state"], "undone");
        let running = noop_error(OpId(4), Some(EntryState::Prepared));
        assert_eq!(running.details["state"], "prepared");
        assert!(running.message.contains("in progress"));
        let aborted = aborted_error(2);
        assert_eq!(aborted.code, ErrorCode::LogConflict);
        assert!(!aborted.details.contains_key("conflicts"));
        let path = TargetPath::Fs(abs("/home/user/a"));
        let partial = partial_error(&[OpId(1), OpId(2)], &[], std::slice::from_ref(&path));
        assert_eq!(partial.details["ops"], serde_json::json!([1, 2]));
        let failed = rollback_failed_error(&[path]);
        assert_eq!(failed.code, ErrorCode::RollbackFailed);
        assert_eq!(failed.details["failed"].as_array().map(Vec::len), Some(1));
    }

    use std::cell::RefCell;
    use std::collections::HashMap;

    use nurt_contracts::error::Error;
    use nurt_contracts::fs::{ProviderKey, ProviderScheme};
    use nurt_contracts::log::{Conflict, PreserveMode, TargetAction, TargetIndex, TargetOutcome};

    use super::{
        BlobHashes, ItemKey, TargetProbe, addresses, check_address, check_blob, conflict_error,
        corrupt_error, display_path, expected_after, expired_error, partial_conflict_error,
        preserved_hashes, primary,
    };
    use crate::manifest::TargetRole;

    /// Probe with a fixed observation and fixed preserved hashes that records
    /// how it was called.
    struct Probe {
        observed: Observed,
        hashed: Observed,
        blobs: HashMap<TargetIndex, ContentHash>,
        hash_requests: RefCell<Vec<bool>>,
        blob_calls: RefCell<Vec<(OpId, Vec<TargetIndex>)>>,
    }

    impl Probe {
        /// Creates the test observer that returns the observation.
        fn new(observed: Observed) -> Self {
            Self {
                hashed: observed.clone(),
                observed,
                blobs: HashMap::new(),
                hash_requests: RefCell::new(Vec::new()),
                blob_calls: RefCell::new(Vec::new()),
            }
        }

        /// Probe that answers a request without the hash with `observed` and a
        /// request with the hash with `hashed`.
        fn with_hashed(observed: Observed, hashed: Observed) -> Self {
            Self {
                hashed,
                ..Self::new(observed)
            }
        }
    }

    impl TargetProbe for Probe {
        /// Returns the observation of the test observer.
        fn observe(
            &self,
            _path: &TargetPath,
            with_hash: bool,
        ) -> nurt_contracts::error::Result<Observed> {
            self.hash_requests.borrow_mut().push(with_hash);
            Ok(if with_hash {
                self.hashed.clone()
            } else {
                self.observed.clone()
            })
        }

        /// Returns an error because the test observer has no item keys.
        fn item_key(&self, _path: &TargetPath) -> nurt_contracts::error::Result<ItemKey> {
            Err(Error::new(ErrorCode::Io, "no keys"))
        }

        /// Returns the blob hashes of the test observer.
        fn blob_hashes(
            &self,
            op: OpId,
            indexes: &[TargetIndex],
        ) -> nurt_contracts::error::Result<HashMap<TargetIndex, ContentHash>> {
            self.blob_calls.borrow_mut().push((op, indexes.to_vec()));
            Ok(indexes
                .iter()
                .filter_map(|index| self.blobs.get(index).map(|hash| (*index, *hash)))
                .collect())
        }
    }

    /// Builds the target outcome for the test.
    fn outcome(index: u32, path: &str, action: TargetAction, mode: PreserveMode) -> TargetOutcome {
        TargetOutcome {
            index: TargetIndex(index),
            path: TargetPath::Fs(abs(path)),
            action,
            mode,
            bytes_held: 0,
            before: BeforeState {
                exists: true,
                kind: Some(FileKind::File),
                size: Some(6),
                hash: Some(hash_of(b"before")),
                ..BeforeState::default()
            },
            after: Some(AfterState {
                exists: true,
                kind: Some(FileKind::File),
                size: Some(5),
                hash: Some(hash_of(b"after")),
                mode: Some(0o644),
                ..AfterState::default()
            }),
            irreversible: None,
            notable: Vec::new(),
        }
    }

    /// Builds the rename outcome from the old path to the new path.
    fn rename(from: &str, to: &str) -> TargetOutcome {
        outcome(
            0,
            from,
            TargetAction::Rename {
                to: abs(to),
                replace: false,
            },
            PreserveMode::Rename,
        )
    }

    /// Covers the case: a rename within one volume changes both addresses.
    #[test]
    fn a_rename_within_one_volume_changes_both_addresses() {
        let target = rename("/home/user/a", "/home/user/b");
        let source = TargetPath::Fs(abs("/home/user/a"));
        let destination = TargetPath::Fs(abs("/home/user/b"));
        assert_eq!(
            addresses(&target, TargetRole::Whole),
            [source.clone(), destination.clone()]
        );
        assert_eq!(primary(&target, TargetRole::Whole), destination);
        let after = target.after.as_ref().unwrap();
        assert_eq!(
            expected_after(&target, TargetRole::Whole),
            [
                (source, Expected::Absent),
                (destination, Expected::after(after))
            ]
        );
    }

    /// Covers the case: the parts of a rename across volumes each describe their own address.
    #[test]
    fn the_parts_of_a_rename_across_volumes_each_describe_their_own_address() {
        let target = rename("/mnt/a/file", "/mnt/b/file");
        let own = TargetPath::Fs(abs("/mnt/a/file"));
        for role in [TargetRole::Source, TargetRole::Destination] {
            assert_eq!(addresses(&target, role), std::slice::from_ref(&own));
            assert_eq!(primary(&target, role), own);
            let expected = expected_after(&target, role);
            assert_eq!(expected.len(), 1);
            assert_eq!(expected[0].0, own);
        }
    }

    /// Covers the case: nothing is expected of a target without a state after the change.
    #[test]
    fn nothing_is_expected_of_a_target_without_a_state_after_the_change() {
        let mut target = outcome(0, "/home/user/a", TargetAction::Modify, PreserveMode::Copy);
        target.after = None;
        assert!(expected_after(&target, TargetRole::Whole).is_empty());
        assert_eq!(
            addresses(&target, TargetRole::Whole),
            [TargetPath::Fs(abs("/home/user/a"))]
        );
    }

    /// Covers the case: addresses are shown to the language as paths and provider keys.
    #[test]
    fn addresses_are_shown_to_the_language_as_paths_and_provider_keys() {
        assert_eq!(
            display_path(&TargetPath::Fs(abs("/home/użytkownik/zażółć.txt"))),
            nurt_testkit::paths::abs("/home/użytkownik/zażółć.txt")
        );
        let key = |segments: &[&str], value: Option<&str>| {
            TargetPath::Provider(ProviderKey {
                scheme: ProviderScheme("registry".to_owned()),
                segments: segments.iter().map(|part| (*part).to_owned()).collect(),
                value: value.map(str::to_owned),
            })
        };
        assert_eq!(
            display_path(&key(&["HKCU", "Software"], None)),
            "registry:HKCU/Software"
        );
        assert_eq!(
            display_path(&key(&["HKCU", "Software"], Some("Ścieżka"))),
            "registry:HKCU/Software@Ścieżka"
        );
        assert_eq!(display_path(&key(&[], None)), "registry:");
    }

    /// Covers the case: every known field of an expected state is compared.
    #[test]
    fn every_known_field_of_an_expected_state_is_compared() {
        let a = hash_of(b"a");
        let expected = present(a);
        let symlink = Observed {
            kind: Some(FileKind::Symlink),
            ..file(a)
        };
        assert_eq!(expected.classify(&symlink), Some(ConflictKind::TypeChanged));
        let resized = Observed {
            size: Some(2),
            ..file(a)
        };
        assert_eq!(expected.classify(&resized), Some(ConflictKind::Modified));
        let directory = Observed {
            exists: true,
            kind: Some(FileKind::Directory),
            ..Observed::default()
        };
        assert_eq!(
            Expected::Absent.classify(&directory),
            Some(ConflictKind::Created)
        );
        let unknown_kind = Observed {
            exists: true,
            ..Observed::default()
        };
        assert_eq!(expected.classify(&unknown_kind), None);
    }

    /// Covers the case: recorded states before and after decide the expected state.
    #[test]
    fn recorded_states_before_and_after_decide_the_expected_state() {
        let hash = hash_of(b"x");
        let before = BeforeState {
            exists: true,
            kind: Some(FileKind::File),
            size: Some(1),
            hash: Some(hash),
            mode: Some(0o600),
        };
        let expected = Expected::before(&before);
        assert_eq!(expected.hash(), Some(hash));
        assert_eq!(expected.to_expect(), Expect::Hash(hash));
        let after = AfterState {
            exists: true,
            hash: None,
            ..AfterState::default()
        };
        assert_eq!(Expected::after(&after).to_expect(), Expect::Unchecked);
        assert_eq!(Expected::Absent.hash(), None);
    }

    /// Covers the case: address check requests the hash only when one is expected.
    #[test]
    fn address_check_requests_the_hash_only_when_one_is_expected() {
        let a = hash_of(b"a");
        let b = hash_of(b"b");
        let path = TargetPath::Fs(abs("/home/user/a"));
        let probe = Probe::new(file(b));
        let conflict = check_address(&probe, OpId(4), &path, &present(a))
            .unwrap()
            .unwrap();
        assert_eq!(conflict.op, OpId(4));
        assert_eq!(conflict.kind, ConflictKind::Modified);
        assert_eq!((conflict.expected, conflict.actual), (Some(a), Some(b)));
        let loose = Expected::Present {
            kind: None,
            size: None,
            mode: None,
            hash: None,
        };
        assert!(
            check_address(&probe, OpId(4), &path, &loose)
                .unwrap()
                .is_none()
        );
        assert!(
            check_address(&probe, OpId(4), &path, &present(b))
                .unwrap()
                .is_none()
        );
        assert_eq!(*probe.hash_requests.borrow(), [true, false, true]);
    }

    /// Checks that a difference found without an expected hash still reports the
    /// hash of the existing file.
    #[test]
    fn a_difference_without_an_expected_hash_reports_the_hash_of_the_file() {
        let b = hash_of(b"b");
        let path = TargetPath::Fs(abs("/home/user/a"));
        let unhashed = Observed {
            hash: None,
            ..file(b)
        };
        let probe = Probe::with_hashed(unhashed, file(b));
        let conflict = check_address(&probe, OpId(4), &path, &Expected::Absent)
            .unwrap()
            .unwrap();
        assert_eq!(conflict.kind, ConflictKind::Created);
        assert_eq!((conflict.expected, conflict.actual), (None, Some(b)));
        assert_eq!(*probe.hash_requests.borrow(), [false, true]);
    }

    /// Checks that preserved content is checked only for kept files.
    #[test]
    fn preserved_content_is_checked_only_for_kept_files() {
        let recorded = hash_of(b"before");
        let target = outcome(3, "/home/user/a", TargetAction::Delete, PreserveMode::Moved);
        let mut hashes = BlobHashes::new();
        hashes.insert((OpId(1), TargetIndex(3)), recorded);
        assert!(check_blob(&hashes, OpId(1), &target).unwrap().is_none());

        hashes.insert((OpId(1), TargetIndex(3)), hash_of(b"changed"));
        let conflict = check_blob(&hashes, OpId(1), &target).unwrap().unwrap();
        assert_eq!(conflict.kind, ConflictKind::BlobModified);
        assert_eq!(conflict.expected, Some(recorded));
        assert_eq!(conflict.actual, Some(hash_of(b"changed")));
        assert_eq!(conflict.path, target.path);

        let missing = check_blob(&BlobHashes::new(), OpId(1), &target).unwrap_err();
        assert_eq!(missing.code(), ErrorCode::TrashCorrupt);

        for mode in [PreserveMode::Copy, PreserveMode::Clone, PreserveMode::None] {
            let private = outcome(3, "/home/user/a", TargetAction::Delete, mode);
            assert!(
                check_blob(&BlobHashes::new(), OpId(1), &private)
                    .unwrap()
                    .is_none()
            );
        }
        let mut directory = outcome(3, "/home/user/d", TargetAction::Delete, PreserveMode::Moved);
        directory.before.kind = Some(FileKind::Directory);
        assert!(
            check_blob(&BlobHashes::new(), OpId(1), &directory)
                .unwrap()
                .is_none()
        );
        let mut unhashed = outcome(3, "/home/user/a", TargetAction::Delete, PreserveMode::Moved);
        unhashed.before.hash = None;
        assert!(
            check_blob(&BlobHashes::new(), OpId(1), &unhashed)
                .unwrap()
                .is_none()
        );
    }

    /// Covers the case: preserved hashes are read once per entry for checked targets only.
    #[test]
    fn preserved_hashes_are_read_once_per_entry_for_checked_targets_only() {
        let first = outcome(0, "/home/user/a", TargetAction::Delete, PreserveMode::Moved);
        let copied = outcome(1, "/home/user/b", TargetAction::Modify, PreserveMode::Copy);
        let second = outcome(
            5,
            "/home/user/c",
            TargetAction::Modify,
            PreserveMode::Exchange,
        );
        let mut probe = Probe::new(Observed::default());
        probe.blobs.insert(TargetIndex(0), hash_of(b"zero"));
        probe.blobs.insert(TargetIndex(1), hash_of(b"one"));
        probe.blobs.insert(TargetIndex(5), hash_of(b"five"));
        let hashes = preserved_hashes(
            &probe,
            [(OpId(2), &second), (OpId(1), &first), (OpId(1), &copied)],
        )
        .unwrap();
        assert_eq!(hashes.len(), 2);
        assert_eq!(hashes[&(OpId(1), TargetIndex(0))], hash_of(b"zero"));
        assert_eq!(hashes[&(OpId(2), TargetIndex(5))], hash_of(b"five"));
        assert_eq!(
            *probe.blob_calls.borrow(),
            [
                (OpId(1), vec![TargetIndex(0)]),
                (OpId(2), vec![TargetIndex(5)])
            ]
        );
        let none = Probe::new(Observed::default());
        assert!(
            preserved_hashes(&none, [(OpId(1), &copied)])
                .unwrap()
                .is_empty()
        );
        assert!(none.blob_calls.borrow().is_empty());
    }

    /// Checks that errors name the expired entries and count the items.
    #[test]
    fn errors_name_the_expired_entries_and_count_the_items() {
        let expired = expired_error(&[(OpId(3), None), (OpId(4), None)]);
        assert_eq!(expired.code, ErrorCode::TrashExpired);
        assert_eq!(expired.details["expired"], serde_json::json!([3, 4]));
        assert_eq!(expired.details["reasons"], serde_json::json!({}));
        assert!(expired.message.starts_with("2 operations of the selection"));
        assert!(
            expired_error(&[(OpId(3), None)])
                .message
                .starts_with("1 operation of")
        );

        let named = expired_error(&[
            (OpId(3), Some(ExpiryReason::Time)),
            (OpId(4), Some(ExpiryReason::Space)),
        ]);
        assert_eq!(
            named.details["reasons"],
            serde_json::json!({"3": "time", "4": "space"})
        );
        assert!(
            named.message.contains("3: its time in the trash ran out"),
            "{}",
            named.message
        );
        assert!(
            named
                .message
                .contains("4: it was released to give free space"),
            "{}",
            named.message
        );
    }

    /// Checks that the corrupt error names the entry.
    #[test]
    fn the_corrupt_error_names_the_entry() {
        let corrupt = corrupt_error(OpId(8));
        assert_eq!(corrupt.code, ErrorCode::TrashCorrupt);
        assert_eq!(corrupt.details["op"], 8);
    }

    /// Checks that conflict errors count the items.
    #[test]
    fn conflict_errors_count_the_items() {
        let conflict = |op: u64| Conflict {
            op: OpId(op),
            path: TargetPath::Fs(abs("/home/user/a")),
            kind: ConflictKind::Modified,
            expected: None,
            actual: None,
        };
        let one = conflict_error(&[conflict(1)], &[]);
        assert_eq!(one.code, ErrorCode::LogConflict);
        assert!(one.message.starts_with("1 item changed"));
        let two = conflict_error(&[conflict(1), conflict(2)], &["undo".to_owned()]);
        assert!(two.message.starts_with("2 items changed"));
        assert_eq!(two.details["conflicts"].as_array().map(Vec::len), Some(2));
    }

    /// Checks that the conflict error of `on_conflict: partial` says what `partial` decides.
    #[test]
    fn the_partial_conflict_error_names_what_partial_decides() {
        let conflict = Conflict {
            op: OpId(1),
            path: TargetPath::Fs(abs("/home/user/a")),
            kind: ConflictKind::Modified,
            expected: None,
            actual: None,
        };
        let error = partial_conflict_error(&[conflict], &["undo 1 on_conflict: force".to_owned()]);
        assert_eq!(error.code, ErrorCode::LogConflict);
        assert!(error.message.starts_with("1 item changed"));
        assert!(
            error
                .message
                .contains("on_conflict: partial applies only to items released for space")
        );
        assert!(
            error
                .message
                .contains("choose on_conflict: force or restore")
        );
        assert!(!error.message.contains("include_later"));
        assert_eq!(error.details["conflicts"].as_array().map(Vec::len), Some(1));
    }

    /// Checks that `include_later` is offered only for a change of a later
    /// entry of the log: for a change made outside the log it fails with the
    /// same conflict.
    #[test]
    fn include_later_is_offered_only_for_a_later_entry_of_the_log() {
        let fixes = [
            "undo 1 on_conflict: include_later".to_owned(),
            "undo 1 on_conflict: force".to_owned(),
        ];
        let conflict = |kind| Conflict {
            op: OpId(1),
            path: TargetPath::Fs(abs("/home/user/a")),
            kind,
            expected: None,
            actual: None,
        };
        let outside = conflict_error(&[conflict(ConflictKind::Modified)], &fixes);
        assert!(
            !outside
                .message
                .contains("choose on_conflict: force or include_later")
        );
        assert_eq!(outside.fix, vec!["undo 1 on_conflict: force".to_owned()]);
        let later = conflict_error(
            &[conflict(ConflictKind::LaterEntry { op: OpId(2) })],
            &fixes,
        );
        assert!(
            later
                .message
                .contains("choose on_conflict: force or include_later")
        );
        assert_eq!(later.fix, fixes.to_vec());
    }

    /// Covers the case: the noop error names the state of the entry.
    #[test]
    fn the_noop_error_names_the_state_of_the_entry() {
        let unknown = noop_error(OpId(5), None);
        assert!(unknown.message.contains("is not in the trash"));
        assert!(!unknown.details.contains_key("state"));
        let partial = noop_error(OpId(5), Some(EntryState::Partial));
        assert!(partial.message.contains("nothing left to restore"));
        assert_eq!(partial.details["state"], "partial");
    }

    /// Checks that an entry below a file is observed as absent.
    #[test]
    fn an_entry_below_a_file_is_observed_as_absent() {
        let log = TestLog::new();
        log.put("/home/user/a", b"abc");
        log.with_fs(|fs| {
            let below = observe_fs(fs, &abs("/home/user/a/b/c"), true).unwrap();
            assert_eq!(below, Observed::default());
        });
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
