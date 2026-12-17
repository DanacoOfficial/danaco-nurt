// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::session
// Responsibility:   Marks of a session and the net changes of its files, computed from the log entries.
// Dependencies:     nurt_contracts, serde, serde_json, sha2
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Marks of a session and the net changes of its files.
//!
//! A mark names a point of the log of a session: the newest operation
//! number at the time the mark was set. The operations with a greater number
//! form the task that the mark opens. Marks are kept in one small file per
//! session in the state directory (`session-marks/<hash>.json`); they take no
//! operation number and are never part of an entry. A mark file untouched for
//! `session.ttl` is removed when another mark is set.
//!
//! The net changes of a session are computed from its entries alone. For each
//! file the first state is the one recorded before the oldest entry that
//! touched it, and the last state is the one found on the file system now;
//! what happened in between does not matter, so a file that was changed and
//! changed back is not listed. A file that was moved is listed once, with its
//! source. A file whose current state differs from the one the last entry of
//! the session left was changed outside the log and is marked `external`.

use std::collections::{BTreeMap, BTreeSet};

use nurt_contracts::env::WallTime;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, ContentHash, FileKind, FsErrorKind};
use nurt_contracts::log::{
    AfterState, BeforeState, EntryState, MarkOutcome, MarkRequest, OpId, OpState, PreserveMode,
    SessionChange, SessionChangeKind, SessionChanges, SessionChangesQuery, SessionId, SessionMark,
    SessionReason, SessionReasonKind, TargetAction, TargetIndex, TargetPath,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::conflict::{Observed, observe_fs};
use crate::history::{EntrySource, LogEntry, record_index, stored_parts};
use crate::manifest::{self, TargetRole};
use crate::retention::ctx::CtxStore;
use crate::retention::expiry::resolve_config;
use crate::retention::port::{Area, RetentionStore};
use crate::store::LogCtx;

/// Directory of the mark files in the state directory.
const MARKS_DIR: &str = "session-marks";

/// Suffix of the mark files.
const MARKS_SUFFIX: &str = ".json";

/// Version of the format of a mark file.
const MARKS_VERSION: u32 = 1;

/// Most marks of one session.
pub(crate) const MAX_MARKS: usize = 64;

/// Longest name of a mark, in characters.
pub(crate) const MAX_NAME_CHARS: usize = 64;

/// Largest file whose content is read for line counts and differences.
pub(crate) const MAX_CONTENT_BYTES: u64 = 4 * 1024 * 1024;

/// Marks of one session as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct MarksFile {
    v: u32,
    session: SessionId,
    /// Time of the last change of the marks.
    touched: WallTime,
    marks: Vec<SessionMark>,
}

/// Relative name of the mark file of a session: the identifier is hashed, so
/// any identifier gives a valid file name.
fn marks_file(session: &SessionId) -> String {
    let digest = Sha256::digest(session.0.as_bytes());
    format!("{MARKS_DIR}/{}{MARKS_SUFFIX}", hex::encode(digest))
}

/// Reads the marks file of the session when it exists.
fn read_marks(store: &dyn RetentionStore, session: &SessionId) -> Result<Option<MarksFile>> {
    let Some(content) = store.read_file(Area::State, &marks_file(session))? else {
        return Ok(None);
    };
    Ok(serde_json::from_slice::<MarksFile>(&content)
        .ok()
        .filter(|file| file.v == MARKS_VERSION && &file.session == session))
}

/// Writes the marks file, removing it when it holds no marks.
fn write_marks(store: &dyn RetentionStore, file: &MarksFile) -> Result<()> {
    if file.marks.is_empty() {
        return store.remove_file(Area::State, &marks_file(&file.session));
    }
    let content = serde_json::to_vec(file).map_err(|error| {
        Error::new(
            ErrorCode::Internal,
            format!(
                "cannot serialize the marks of session {}: {error}",
                file.session.0
            ),
        )
    })?;
    store.write_file(Area::State, &marks_file(&file.session), &content)
}

/// Marks of a session, ordered by name.
///
/// Fails with `E_IO` when the mark file cannot be read.
pub(crate) fn session_marks(ctx: &LogCtx, session: &SessionId) -> Result<Vec<SessionMark>> {
    let store = CtxStore(ctx);
    let mut marks = read_marks(&store, session)?
        .map(|file| file.marks)
        .unwrap_or_default();
    marks.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(marks)
}

/// Builds the error that reports an invalid name.
fn invalid_name(reason: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("the name of a mark {reason}; give a short name such as `build`"),
    )
}

/// Checks the name of a mark.
fn check_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(invalid_name("is empty"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(invalid_name(&format!(
            "has more than {MAX_NAME_CHARS} characters"
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(invalid_name("has control characters"));
    }
    if name.trim().parse::<u64>().is_ok() {
        return Err(invalid_name(
            "is a number, which `since` reads as an operation number",
        ));
    }
    Ok(())
}

/// Number of the newest entry of the account; 0 when there is none.
fn newest_op(ctx: &LogCtx) -> Result<OpId> {
    Ok(ctx.entry_ids()?.into_iter().max().unwrap_or(OpId(0)))
}

/// Sets, moves or removes a mark of a session.
///
/// Fails with `E_INVALID_VALUE` for a name that cannot be a mark and for a
/// session that already has [`MAX_MARKS`] marks, with `E_NOT_FOUND` when a
/// mark to remove does not exist and with `E_IO` when the marks cannot be
/// read or written.
pub(crate) fn mark_session(ctx: &LogCtx, request: &MarkRequest) -> Result<MarkOutcome> {
    check_name(&request.name)?;
    let store = CtxStore(ctx);
    let now = ctx.clock.stamp().wall;
    let mut file = read_marks(&store, &request.session)?.unwrap_or_else(|| MarksFile {
        v: MARKS_VERSION,
        session: request.session.clone(),
        touched: now,
        marks: Vec::new(),
    });
    let position = file.marks.iter().position(|mark| mark.name == request.name);
    let previous = position.map(|position| file.marks.remove(position));
    if request.remove {
        if previous.is_none() {
            return Err(Error::new(
                ErrorCode::NotFound,
                format!(
                    "this session has no mark named `{}`; list the marks with session.mark",
                    request.name
                ),
            ));
        }
        file.touched = now;
        write_marks(&store, &file)?;
        return Ok(MarkOutcome {
            mark: None,
            previous,
        });
    }
    if file.marks.len() >= MAX_MARKS {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!(
                "this session already has {MAX_MARKS} marks; remove one with session.mark remove: true"
            ),
        ));
    }
    let mark = SessionMark {
        name: request.name.clone(),
        op: newest_op(ctx)?,
        time: now,
    };
    file.marks.push(mark.clone());
    file.touched = now;
    write_marks(&store, &file)?;
    // Removing the marks of ended sessions is housekeeping; a failure of it
    // never fails the mark written before it.
    prune(&store, now).ok();
    Ok(MarkOutcome {
        mark: Some(mark),
        previous,
    })
}

/// Removes the mark files untouched for `session.ttl`.
fn prune(store: &CtxStore<'_>, now: WallTime) -> Result<()> {
    let ttl = resolve_config(store)?.config.session.ttl.as_std();
    for name in store.list_dir(Area::State, MARKS_DIR)? {
        if !name.ends_with(MARKS_SUFFIX) {
            continue;
        }
        let path = format!("{MARKS_DIR}/{name}");
        let live = store
            .read_file(Area::State, &path)?
            .and_then(|content| serde_json::from_slice::<MarksFile>(&content).ok())
            .is_some_and(|file| file.touched.saturating_add(ttl) > now);
        if !live {
            store.remove_file(Area::State, &path)?;
        }
    }
    Ok(())
}

/// First recorded state of a path in the range and what is needed to read
/// its content.
#[derive(Debug, Clone)]
struct First {
    before: BeforeState,
    op: OpId,
    index: TargetIndex,
    mode: PreserveMode,
}

/// Everything the entries of the range say about one path.
#[derive(Debug, Clone)]
struct Track {
    first: First,
    ops: BTreeSet<OpId>,
    /// State the newest event left.
    last: AfterState,
}

/// Content of a file as the log can give it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Content {
    /// The file did not exist.
    Absent,
    /// The bytes.
    Bytes(Vec<u8>),
    /// Kept, but larger than [`MAX_CONTENT_BYTES`].
    TooLarge,
    /// Not kept, or kept in a form that cannot be read back.
    Unknown,
}

impl Content {
    /// Returns the bytes held by the content when it has bytes.
    fn bytes(self) -> Option<Vec<u8>> {
        match self {
            Self::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }
}

/// Net change of one path before the merge of moves.
#[derive(Debug, Clone)]
struct Net {
    kind: SessionChangeKind,
    from: Option<AbsPath>,
    ops: BTreeSet<OpId>,
    directory: bool,
    size_before: Option<u64>,
    size_after: Option<u64>,
    hash_before: Option<ContentHash>,
    hash_after: Option<ContentHash>,
    kept: bool,
    content_before: Content,
    external: bool,
}

/// Returns the state after the change for an absent file.
fn absent_after() -> AfterState {
    AfterState::default()
}

/// Records the event of the path in the tracks.
fn record_event(
    tracks: &mut BTreeMap<AbsPath, Track>,
    path: &AbsPath,
    first: impl FnOnce() -> First,
    op: OpId,
    after: AfterState,
) {
    let track = tracks.entry(path.clone()).or_insert_with(|| Track {
        first: first(),
        ops: BTreeSet::new(),
        last: absent_after(),
    });
    track.ops.insert(op);
    track.last = after;
}

/// Entries of the session newer than `after`, oldest first, and the entries
/// of the range that no longer hold their data.
fn session_entries(
    ctx: &LogCtx,
    session: &SessionId,
    after: Option<OpId>,
) -> Result<(Vec<LogEntry>, Vec<OpId>)> {
    let mut ids = ctx.entry_ids()?;
    ids.sort_unstable();
    ids.dedup();
    // The account index records the session of every entry, so an entry that
    // the index gives to another session is not read: loading one reads its
    // whole manifest, and a log of thousands of entries would be read for the
    // few of the session. An entry without a row, or an index that cannot be
    // read, still takes the full check below.
    let others: BTreeSet<OpId> = ctx
        .state
        .index()
        .ok()
        .and_then(|path| manifest::read_index(ctx.fs.as_ref(), &path).ok())
        .map(|rows| {
            rows.into_iter()
                .filter(|row| row.session.as_ref() != Some(session))
                .map(|row| row.op)
                .collect()
        })
        .unwrap_or_default();
    let mut entries = Vec::new();
    let mut expired = Vec::new();
    for op in ids.into_iter().rev() {
        if after.is_some_and(|after| op <= after) {
            break;
        }
        if others.contains(&op) {
            continue;
        }
        let Some(entry) = ctx.load(op)? else {
            continue;
        };
        if !entry.in_session(Some(session)) || OpState::from_entry(entry.state).is_none() {
            continue;
        }
        if entry.is_expired() || entry.state == EntryState::Corrupt {
            expired.push(op);
        } else {
            entries.push(entry);
        }
    }
    entries.reverse();
    expired.reverse();
    Ok((entries, expired))
}

/// Tracks of the file system paths the entries touched, built from their
/// events oldest first, and the source of each move by destination.
fn track_entries(entries: &[LogEntry]) -> (BTreeMap<AbsPath, Track>, BTreeMap<AbsPath, AbsPath>) {
    let mut tracks = BTreeMap::new();
    let mut moves = BTreeMap::new();
    for entry in entries {
        for item in &entry.items {
            let target = &item.target;
            let TargetPath::Fs(path) = &target.path else {
                continue;
            };
            let first = || First {
                before: target.before.clone(),
                op: entry.op,
                index: target.index,
                mode: target.mode,
            };
            let after = target.after.clone().unwrap_or_else(absent_after);
            match (&target.action, item.role) {
                (TargetAction::Rename { to, .. }, TargetRole::Whole | TargetRole::Source) => {
                    record_event(&mut tracks, path, first, entry.op, absent_after());
                    moves.insert(to.clone(), path.clone());
                    if item.role == TargetRole::Whole {
                        record_event(
                            &mut tracks,
                            to,
                            || First {
                                before: BeforeState::default(),
                                op: entry.op,
                                index: target.index,
                                mode: PreserveMode::Created,
                            },
                            entry.op,
                            after,
                        );
                    }
                }
                _ => record_event(&mut tracks, path, first, entry.op, after),
            }
        }
    }
    (tracks, moves)
}

/// Returns whether the kind is a regular file.
fn is_file(kind: Option<FileKind>) -> bool {
    kind == Some(FileKind::File)
}

/// Content preserved for the first event of a path.
fn preserved_content(ctx: &LogCtx, first: &First) -> Result<Content> {
    let (parts, _) = stored_parts(ctx, first.op)?;
    let records = record_index(&parts);
    let Some((entry, record)) = records.get(&first.index) else {
        return Ok(Content::Unknown);
    };
    if let Some(bytes) = &record.before.inline {
        return Ok(Content::Bytes(bytes.clone()));
    }
    let Some(name) = &record.before.blob else {
        return Ok(Content::Unknown);
    };
    let path = entry.resolve(name)?;
    let meta = match ctx.fs.metadata(&path, nurt_contracts::fs::Follow::NoFollow) {
        Ok(meta) => meta,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(Content::Unknown),
        Err(error) => return Err(error.into()),
    };
    if meta.kind != FileKind::File {
        return Ok(Content::Unknown);
    }
    if meta.size > MAX_CONTENT_BYTES {
        return Ok(Content::TooLarge);
    }
    Ok(Content::Bytes(manifest::read_bytes(
        ctx.fs.as_ref(),
        &path,
    )?))
}

/// Current content of a file.
fn current_content(ctx: &LogCtx, path: &AbsPath, current: &Observed) -> Result<Content> {
    if !current.exists {
        return Ok(Content::Absent);
    }
    if !is_file(current.kind) {
        return Ok(Content::Unknown);
    }
    if current.size.is_some_and(|size| size > MAX_CONTENT_BYTES) {
        return Ok(Content::TooLarge);
    }
    match manifest::read_bytes(ctx.fs.as_ref(), path) {
        Ok(bytes) => Ok(Content::Bytes(bytes)),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(Content::Absent),
        Err(error) => Err(error.into()),
    }
}

/// Content of a file before the first event of the range.
///
/// An append keeps only the length and the hash of the previous content; the
/// previous content is the prefix of the current one when the file was not
/// changed since.
fn first_content(ctx: &LogCtx, track: &Track, current: &Content) -> Result<Content> {
    let before = &track.first.before;
    if !before.exists {
        return Ok(Content::Absent);
    }
    if !is_file(before.kind) {
        return Ok(Content::Unknown);
    }
    match track.first.mode {
        PreserveMode::Moved
        | PreserveMode::Exchange
        | PreserveMode::ReplaceBackup
        | PreserveMode::Hardlink
        | PreserveMode::Clone
        | PreserveMode::Copy => preserved_content(ctx, &track.first),
        PreserveMode::Append => {
            let (Content::Bytes(bytes), Some(size), Some(hash)) =
                (current, before.size, before.hash)
            else {
                return Ok(Content::Unknown);
            };
            let prefix = usize::try_from(size)
                .ok()
                .and_then(|size| bytes.get(..size));
            Ok(match prefix {
                Some(prefix) if ContentHash(Sha256::digest(prefix).into()) == hash => {
                    Content::Bytes(prefix.to_vec())
                }
                _ => Content::Unknown,
            })
        }
        _ => Ok(Content::Unknown),
    }
}

/// Returns the content hash of the bytes.
fn hash_of(bytes: &[u8]) -> ContentHash {
    ContentHash(Sha256::digest(bytes).into())
}

/// Whether the file now is in the state the last event of the session left.
fn left_by_session(last: &AfterState, now: &Observed) -> bool {
    if last.exists != now.exists {
        return false;
    }
    if !now.exists || now.kind == Some(FileKind::Directory) {
        return true;
    }
    match (last.hash, now.hash) {
        (Some(left), Some(found)) => left == found,
        _ => last.size.is_none_or(|size| Some(size) == now.size),
    }
}

/// Whether the log keeps the previous content of a file in a form that
/// can be read back for the given mode of preservation.
fn mode_keeps_content(mode: PreserveMode) -> bool {
    matches!(
        mode,
        PreserveMode::Moved
            | PreserveMode::Exchange
            | PreserveMode::ReplaceBackup
            | PreserveMode::Hardlink
            | PreserveMode::Clone
            | PreserveMode::Copy
            | PreserveMode::Append
    )
}

/// The content that a path had before the session, as far as it is known.
fn content_before(
    ctx: &LogCtx,
    track: &Track,
    with_content: bool,
    current_bytes: &Content,
) -> Result<Content> {
    let before = &track.first.before;
    if !before.exists {
        Ok(Content::Absent)
    } else if !is_file(before.kind) {
        Ok(Content::Unknown)
    } else if with_content || before.hash.is_none() {
        first_content(ctx, track, current_bytes)
    } else {
        Ok(Content::Unknown)
    }
}

/// The kind of the net change of a path, `None` when the path is the same as
/// before: it does not exist in either state, or its kind, content and mode
/// are unchanged.
fn change_kind(
    before: &BeforeState,
    current: &Observed,
    same_content: bool,
) -> Option<SessionChangeKind> {
    match (before.exists, current.exists) {
        (false, false) => None,
        (false, true) => Some(SessionChangeKind::Create),
        (true, false) => Some(SessionChangeKind::Delete),
        (true, true) => {
            let same_kind = before.kind == current.kind;
            let same_mode =
                before.mode.is_none() || current.mode.is_none() || before.mode == current.mode;
            if same_kind && same_content && same_mode {
                None
            } else {
                Some(SessionChangeKind::Modify)
            }
        }
    }
}

/// Net change of one path and its current content; `None` when the path is
/// the same as before.
fn net_of(
    ctx: &LogCtx,
    path: &AbsPath,
    track: &Track,
    with_content: bool,
) -> Result<Option<(Net, Content)>> {
    let current = observe_fs(ctx.fs.as_ref(), path, true)?;
    let before = &track.first.before;
    let needs_current = with_content || track.first.mode == PreserveMode::Append;
    let current_bytes = if needs_current {
        current_content(ctx, path, &current)?
    } else {
        Content::Unknown
    };
    let before_content = content_before(ctx, track, with_content, &current_bytes)?;
    let kept = if with_content {
        before_content != Content::Unknown
    } else {
        !before.exists || mode_keeps_content(track.first.mode)
    };
    let hash_before = before.hash.or(match &before_content {
        Content::Bytes(bytes) => Some(hash_of(bytes)),
        _ => None,
    });
    let directory =
        current.kind == Some(FileKind::Directory) || before.kind == Some(FileKind::Directory);
    let same_content = directory || (hash_before.is_some() && hash_before == current.hash);
    let Some(kind) = change_kind(before, &current, same_content) else {
        return Ok(None);
    };
    let net = Net {
        kind,
        from: None,
        ops: track.ops.clone(),
        directory,
        size_before: before.size,
        size_after: current.size,
        hash_before,
        hash_after: current.hash,
        kept,
        content_before: before_content,
        external: !left_by_session(&track.last, &current),
    };
    Ok(Some((net, current_bytes)))
}

/// Returns the bytes of the content when the content is requested.
fn limit_content(content: Content, with_content: bool) -> Option<Vec<u8>> {
    if with_content { content.bytes() } else { None }
}

/// Text of the argument `name` of a bound stage that the program wrote, from
/// the JSON form of the stage; `None` for a default, a missing argument and a
/// value that is not text.
fn written_text<'a>(args: &'a [serde_json::Value], name: &str) -> Option<&'a str> {
    args.iter()
        .find(|arg| arg.get("name").and_then(serde_json::Value::as_str) == Some(name))
        .filter(|arg| arg.get("default").and_then(serde_json::Value::as_bool) != Some(true))
        .and_then(|arg| arg.get("value")?.get("v")?.as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// Collects the reasons that the stages of a bound program state. A stage is
/// a JSON object with the string `name` and the array `args`; `run` states a
/// `label` and a `description`, `git.commit` a `message`.
fn collect_reasons(node: &serde_json::Value, op: OpId, found: &mut Vec<SessionReason>) {
    match node {
        serde_json::Value::Object(map) => {
            if let (Some(serde_json::Value::String(name)), Some(serde_json::Value::Array(args))) =
                (map.get("name"), map.get("args"))
            {
                let wanted: &[(&str, SessionReasonKind)] = match name.as_str() {
                    "run" => &[
                        ("label", SessionReasonKind::Label),
                        ("description", SessionReasonKind::Description),
                    ],
                    "git.commit" => &[("message", SessionReasonKind::CommitMessage)],
                    _ => &[],
                };
                for (parameter, kind) in wanted {
                    if let Some(text) = written_text(args, parameter) {
                        let reason = SessionReason {
                            op,
                            kind: *kind,
                            text: text.to_owned(),
                        };
                        if !found.contains(&reason) {
                            found.push(reason);
                        }
                    }
                }
            }
            for child in map.values() {
                collect_reasons(child, op, found);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_reasons(item, op, found);
            }
        }
        _ => {}
    }
}

/// Reasons that the recorded programs of the operations of a session state,
/// oldest operation first, in the order the program states them.
///
/// Fails with `E_IO` when an entry cannot be read.
pub(crate) fn session_reasons(
    ctx: &LogCtx,
    session: &SessionId,
    after: Option<OpId>,
) -> Result<Vec<SessionReason>> {
    let (entries, _) = session_entries(ctx, session, after)?;
    let mut found = Vec::new();
    for entry in &entries {
        let (parts, _) = stored_parts(ctx, entry.op)?;
        if let Some(part) = parts.first() {
            collect_reasons(&part.manifest.ast, entry.op, &mut found);
        }
    }
    Ok(found)
}

/// Net changes of the files of a session.
///
/// Fails with `E_IO` when an entry, a preserved content or a file cannot be
/// read.
pub(crate) fn session_changes(
    ctx: &LogCtx,
    query: &SessionChangesQuery,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<SessionChanges> {
    let (entries, expired) = session_entries(ctx, &query.session, query.after)?;
    summarize(
        ctx,
        entries,
        expired,
        query.path.as_ref(),
        query.with_content,
        check,
    )
}

/// Net changes of the files of one entry, wherever its session: the content
/// before the entry and the content now.
///
/// An entry that is not available any more gives no files and lists itself
/// in `expired`.
///
/// Fails with `E_IO` when the entry, a preserved content or a file cannot be
/// read.
pub(crate) fn entry_changes(ctx: &LogCtx, op: OpId, with_content: bool) -> Result<SessionChanges> {
    let mut entries = Vec::new();
    let mut expired = Vec::new();
    if let Some(entry) = ctx.load(op)? {
        if entry.is_expired() || entry.state == EntryState::Corrupt {
            expired.push(op);
        } else {
            entries.push(entry);
        }
    }
    summarize(ctx, entries, expired, None, with_content, &mut || Ok(()))
}

/// Joins a delete and a create of the same content into a rename: for every
/// move whose destination was created and whose source was deleted, the source
/// is removed from `nets` and the destination becomes a rename that carries the
/// operations and the content before of the source.
fn join_moves(nets: &mut BTreeMap<AbsPath, (Net, Content)>, moves: &BTreeMap<AbsPath, AbsPath>) {
    for (destination, source) in moves {
        let created = nets
            .get(destination)
            .is_some_and(|(net, _)| net.kind == SessionChangeKind::Create);
        let deleted = nets
            .get(source)
            .is_some_and(|(net, _)| net.kind == SessionChangeKind::Delete);
        if !(created && deleted) {
            continue;
        }
        let Some((moved, _)) = nets.remove(source) else {
            continue;
        };
        if let Some((net, current)) = nets.get_mut(destination) {
            // A move keeps the content in place, so the log holds no copy
            // of it; when nothing touched the file after the move, its
            // content now is its content before.
            let moved_only = net.ops.len() == 1 && !net.external;
            net.kind = SessionChangeKind::Rename;
            net.from = Some(source.clone());
            net.ops.extend(moved.ops);
            net.size_before = moved.size_before;
            net.hash_before = moved.hash_before.or(net.hash_after.filter(|_| moved_only));
            net.kept = moved.kept;
            net.content_before = moved.content_before;
            let same_hash = moved.hash_before.is_some() && moved.hash_before == net.hash_after;
            let copy_missing = matches!(net.content_before, Content::Unknown);
            if (same_hash || (moved_only && copy_missing))
                && let Content::Bytes(bytes) = current
            {
                net.content_before = Content::Bytes(bytes.clone());
                net.kept = true;
            }
        }
    }
}

/// Summarizes the net changes of the session `entries` into files: combines the changes of each path, joins a delete and a create of the same content into a rename, keeps only the paths in `scope` when one is given, and returns them sorted by path with the operations and the expired entries.
///
/// # Errors
///
/// Returns the error of reading the content of a changed path.
fn summarize(
    ctx: &LogCtx,
    entries: Vec<LogEntry>,
    expired: Vec<OpId>,
    scope: Option<&AbsPath>,
    with_content: bool,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<SessionChanges> {
    let (tracks, moves) = track_entries(&entries);
    let mut nets: BTreeMap<AbsPath, (Net, Content)> = BTreeMap::new();
    for (path, track) in &tracks {
        check()?;
        if let Some(net) = net_of(ctx, path, track, with_content)? {
            nets.insert(path.clone(), net);
        }
    }
    join_moves(&mut nets, &moves);
    let mut files = Vec::with_capacity(nets.len());
    for (path, (net, current_bytes)) in nets {
        let in_scope = scope.is_none_or(|wanted| {
            path.starts_with(wanted)
                || net
                    .from
                    .as_ref()
                    .is_some_and(|from| from.starts_with(wanted))
        });
        if !in_scope {
            continue;
        }
        files.push(SessionChange {
            path,
            kind: net.kind,
            from: net.from,
            ops: net.ops.into_iter().collect(),
            directory: net.directory,
            size_before: net.size_before,
            size_after: net.size_after,
            hash_before: net.hash_before,
            hash_after: net.hash_after,
            kept: net.kept,
            external: net.external,
            content_before: limit_content(net.content_before, with_content),
            content_after: limit_content(current_bytes, with_content),
        });
    }
    files.sort_by_key(|file| file.path.to_language_string());
    Ok(SessionChanges {
        operations: entries.iter().map(|entry| entry.op).collect(),
        expired,
        files,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Builds the JSON value of the stage with the name and the arguments.
    fn stage(name: &str, args: &[(&str, &str, bool)]) -> serde_json::Value {
        let args: Vec<serde_json::Value> = args
            .iter()
            .map(|(parameter, text, default)| {
                json!({
                    "name": parameter,
                    "value": {"t": "text", "v": text},
                    "default": default,
                })
            })
            .collect();
        json!({"t": "stage", "name": name, "args": args})
    }

    /// Covers the case: reads the label the description and the commit message of a program.
    #[test]
    fn reads_the_label_the_description_and_the_commit_message_of_a_program() {
        let program = json!({
            "program": {"statements": [
                {"t": "pipeline", "head": stage("run", &[
                    ("label", "build step", false),
                    ("description", "  compile the crates  ", false),
                    ("program", "make", false),
                ]), "stages": []},
                {"t": "pipeline", "head": stage("git.commit", &[
                    ("message", "feat(core): add the parser", false),
                ]), "stages": []},
            ]}
        });
        let mut found = Vec::new();
        collect_reasons(&program, OpId(7), &mut found);
        let seen: Vec<(SessionReasonKind, &str)> = found
            .iter()
            .map(|reason| (reason.kind, reason.text.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (SessionReasonKind::Label, "build step"),
                (SessionReasonKind::Description, "compile the crates"),
                (
                    SessionReasonKind::CommitMessage,
                    "feat(core): add the parser"
                ),
            ]
        );
        assert!(found.iter().all(|reason| reason.op == OpId(7)));
    }

    /// Covers the case: a default an empty text and other commands state no reason.
    #[test]
    fn a_default_an_empty_text_and_other_commands_state_no_reason() {
        let program = json!([
            stage("run", &[("label", "from the catalog", true), ("description", " ", false)]),
            stage("write", &[("label", "not a reason of write", false)]),
            {"t": "stage", "name": "run", "args": [{"name": "label", "value": {"t": "null"}}]},
        ]);
        let mut found = Vec::new();
        collect_reasons(&program, OpId(1), &mut found);
        assert!(found.is_empty(), "{found:?}");
    }

    /// Covers the case: a reason stated twice in one program is listed once.
    #[test]
    fn a_reason_stated_twice_in_one_program_is_listed_once() {
        let program = json!([
            stage("run", &[("label", "same", false)]),
            stage("run", &[("label", "same", false)]),
        ]);
        let mut found = Vec::new();
        collect_reasons(&program, OpId(1), &mut found);
        assert_eq!(found.len(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
