// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::rescue
// Responsibility:   Cascade of preservation paths and the alert of content that could not be kept.
// Dependencies:     nurt_contracts, nurt_fs, hex, uuid
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Cascade of preservation paths and the alert of content that could not be
//! kept.
//!
//! The log of the volume of a target keeps the previous content by clone,
//! copy, move or, for small files of large operations, in the manifest. When
//! that fails for a lack of space or because the log cannot be used, the
//! operation is still carried out; before it changes the target the previous
//! content is kept at the first of these places that accepts it:
//!
//! 1. another place on the volume of the target (`.nurt-rescue` next to the
//!    trash directory of the volume; never next to the target, which lies
//!    in a place of the user);
//! 2. the state directory of the account (`<state>/.nurt-rescue`);
//! 3. another volume that is available to the account;
//! 4. the result of the operation, as content carried in the notable effect
//!    (small files);
//! 5. a file next to the result, in the directory set with
//!    [`LogBuilder::rescue_result_dir`](crate::LogBuilder::rescue_result_dir);
//! 6. the memory of the process, read back with
//!    [`Log::rescued_in_memory`](crate::Log::rescued_in_memory).
//!
//! A place on the volume of the target is skipped when the cause is a lack of
//! space on that volume: a copy there would only consume the reserve of the
//! volume. Content kept in a file is named by the manifest of the entry with
//! the recorded name `rescue:<absolute path>`, so that `undo` and the recovery
//! after a crash find it like any other preserved content. Content kept in
//! the result or in memory cannot be named by a manifest; the target keeps
//! its irreversible marker and its alert states where the content is.
//!
//! When no place accepts the content, the operation is carried out without
//! preservation. The target then carries the irreversible marker and an alert
//! with a complete message: that the operation cannot be undone, why, and
//! which paths were tried.

use std::io::Read as _;
use std::sync::{Mutex, MutexGuard, PoisonError};

use nurt_contracts::fs::{
    AbsPath, FileKind, Follow, FsErrorKind, FsResult, FsWrite, RenameMode, ScopePurpose, TxScope,
    VolumeId, VolumeInfo,
};
use nurt_contracts::log::{OpId, RescueSite, TargetIndex};
use nurt_contracts::report::Irreversible;

use crate::blob;
use crate::manifest;
use crate::store::{self, LogCtx, TrashLocation};

/// Name of the directory that holds rescued content.
pub const RESCUE_DIR: &str = ".nurt-rescue";

/// Prefix of a recorded blob name that points outside the entry.
const EXTERNAL_PREFIX: &str = "rescue:";

/// Permission bits of the directories of rescued content.
const DIR_MODE: u32 = 0o700;

/// Largest file carried in the notable effect of the result.
pub const RESULT_INLINE_MAX: u64 = 64 * 1024;

/// Largest file held in the memory of the process.
const MEMORY_ITEM_MAX: u64 = 64 * 1024 * 1024;

/// Largest total held in the memory of the process.
const MEMORY_TOTAL_MAX: u64 = 256 * 1024 * 1024;

/// Name of the directory of temporary files inside a rescue directory.
const TEMP_DIR: &str = "tmp";

/// Recorded name of content kept in the file `file`.
pub(crate) fn external_name(file: &AbsPath) -> String {
    format!("{EXTERNAL_PREFIX}{}", file.to_language_string())
}

/// File named by a recorded external name; `None` when `recorded` is not an
/// external name or does not point into a rescue directory.
pub(crate) fn external_path(recorded: &str) -> Option<AbsPath> {
    let text = recorded.strip_prefix(EXTERNAL_PREFIX)?;
    let path = AbsPath::new(text).ok()?;
    let name = path.file_name()?.to_str()?;
    let directory = path.parent()?;
    let in_rescue_dir = directory.file_name().and_then(|name| name.to_str()) == Some(RESCUE_DIR);
    (in_rescue_dir && name.ends_with(".blob")).then_some(path)
}

/// Why a path of the cascade did not accept the content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    /// A file system call failed.
    Fs(FsErrorKind),
    /// The place lies on the volume that is out of space.
    SameDisk,
    /// The place is not available (no result directory).
    Unavailable,
    /// The content is too large for the place.
    TooLarge,
    /// The kind of the entry cannot be kept at the place.
    Unsupported,
}

/// One path of the cascade that did not accept the content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attempt {
    /// The path of the cascade.
    pub(crate) site: RescueSite,
    /// Why it did not accept the content.
    pub(crate) cause: Cause,
}

/// Content kept by one path of the cascade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    /// The path of the cascade.
    pub(crate) site: RescueSite,
    /// File that holds the content (sites other than the result and memory).
    pub(crate) file: Option<AbsPath>,
    /// Identifier of the content held in memory.
    pub(crate) memory: Option<u64>,
    /// Content carried in the result, as lower-case hex.
    pub(crate) content_hex: Option<String>,
    /// Logical size.
    pub(crate) size: u64,
}

impl Kept {
    /// Where the content is held, for notes and alerts.
    pub(crate) fn location(&self) -> Option<String> {
        match (&self.file, self.memory) {
            (Some(file), _) => Some(file.to_language_string()),
            (None, Some(id)) => Some(format!("memory:{id}")),
            (None, None) => None,
        }
    }

    /// Whether a manifest can name the content, so that `undo` brings it back.
    pub(crate) fn nameable(&self) -> bool {
        self.site.is_durable_file() && self.file.is_some()
    }
}

/// What is to be kept.
pub(crate) struct Subject<'a> {
    /// Operation number.
    pub(crate) op: OpId,
    /// Index of the target.
    pub(crate) index: TargetIndex,
    /// Entry whose content is to be kept.
    pub(crate) path: &'a AbsPath,
    /// Volume of the entry, when it could be determined.
    pub(crate) volume: Option<&'a VolumeInfo>,
    /// The cause is a lack of space on the volume of the entry.
    pub(crate) space_short: bool,
}

/// State of the cascade of one log.
pub(crate) struct Rescue {
    memory: Mutex<Memory>,
    /// Directory of the files next to the result.
    pub(crate) result_dir: Option<AbsPath>,
    /// Largest file carried in the notable effect of the result.
    inline_max: u64,
    /// Largest file held in memory.
    item_max: u64,
    /// Largest total held in memory.
    total_max: u64,
}

impl Default for Rescue {
    /// Returns the default rescue limits.
    fn default() -> Self {
        Self::with_limits(RESULT_INLINE_MAX, MEMORY_ITEM_MAX, MEMORY_TOTAL_MAX)
    }
}

#[derive(Default)]
struct Memory {
    next: u64,
    total: u64,
    items: Vec<RescuedItem>,
}

/// Content of a target held in the memory of the process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RescuedItem {
    /// Identifier, the number in `memory:<id>` of the note of the result.
    pub id: u64,
    /// Operation that changed the target.
    pub op: Option<OpId>,
    /// Target whose previous content this is, in the form of the report.
    pub path: String,
    /// The previous content.
    pub bytes: Vec<u8>,
}

impl Rescue {
    /// Cascade whose result carries files up to `inline_max` bytes and whose
    /// memory holds files up to `item_max` bytes and `total_max` bytes
    /// together.
    pub(crate) fn with_limits(inline_max: u64, item_max: u64, total_max: u64) -> Self {
        Self {
            memory: Mutex::new(Memory::default()),
            result_dir: None,
            inline_max,
            item_max,
            total_max,
        }
    }

    /// Returns the guard of the memory store.
    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Holds the bytes of the path in memory and returns their size when they fit.
    fn hold(&self, op: OpId, path: String, bytes: Vec<u8>) -> Option<u64> {
        let size = bytes.len() as u64;
        let mut memory = self.memory();
        if size > self.item_max || memory.total.saturating_add(size) > self.total_max {
            return None;
        }
        memory.next += 1;
        let id = memory.next;
        memory.total += size;
        memory.items.push(RescuedItem {
            id,
            op: Some(op),
            path,
            bytes,
        });
        Some(id)
    }

    /// Content held in memory, oldest first.
    pub(crate) fn held(&self) -> Vec<RescuedItem> {
        self.memory().items.clone()
    }

    /// Takes the content `id` out of the memory.
    pub(crate) fn take(&self, id: u64) -> Option<RescuedItem> {
        let mut memory = self.memory();
        let position = memory.items.iter().position(|item| item.id == id)?;
        let item = memory.items.remove(position);
        memory.total = memory.total.saturating_sub(item.bytes.len() as u64);
        Some(item)
    }
}

/// A directory of the cascade and the volume it lies on.
struct Place {
    site: RescueSite,
    dir: AbsPath,
    volume: Option<VolumeId>,
}

/// Adds the place of the site below the base path.
fn push_place(places: &mut Vec<Place>, fs: &dyn FsWrite, site: RescueSite, base: &AbsPath) {
    let Ok(dir) = base.join_name(RESCUE_DIR) else {
        return;
    };
    if places.iter().any(|place| place.dir == dir) {
        return;
    }
    let volume = fs.volume(base).ok().map(|volume| volume.id);
    places.push(Place { site, dir, volume });
}

/// Directories of the cascade in the order in which they are tried.
fn places(ctx: &LogCtx, subject: &Subject<'_>) -> Vec<Place> {
    let fs = ctx.fs.as_ref();
    let mut places = Vec::new();
    // Only the directory that holds the log of the volume is a place on
    // the volume of the target: it is known to be writable and it belongs to
    // the product. The directory of the target is not used, because the
    // target lies in a place of the user (a repository, a watched tree) and
    // a rescue directory there would be found by scans, by `git status` and
    // by the next run.
    if let Some(volume) = subject.volume
        && let TrashLocation::Active(dir) = ctx.logs.locate(volume)
        && let Some(anchor) = dir.parent()
        && fs.volume(&anchor).is_ok_and(|found| found.id == volume.id)
    {
        push_place(&mut places, fs, RescueSite::SameVolume, &anchor);
    }
    push_place(&mut places, fs, RescueSite::StateDir, ctx.state.root());
    for log in ctx.logs.active() {
        let Some(base) = log.parent() else {
            continue;
        };
        if fs
            .volume(&base)
            .is_ok_and(|volume| subject.volume.is_none_or(|own| volume.id != own.id))
        {
            push_place(&mut places, fs, RescueSite::OtherVolume, &base);
        }
    }
    places
}

/// Unique file stem of the rescued content of one target.
fn stem(subject: &Subject<'_>) -> String {
    let unique = uuid::Uuid::new_v4().simple().to_string();
    format!(
        "{:016x}-{:08x}-{}",
        subject.op.0,
        subject.index.0,
        unique.get(..12).unwrap_or(&unique)
    )
}

/// Keeps the entry of `subject` as the file `<dir>/<stem>.blob`.
fn store_file(
    ctx: &LogCtx,
    subject: &Subject<'_>,
    dir: &AbsPath,
    stem: &str,
    kind: FileKind,
) -> FsResult<AbsPath> {
    let fs = ctx.fs.as_ref();
    let scope = store::scope(subject.op, ScopePurpose::Maintenance);
    let tmp = dir.join_name(TEMP_DIR)?;
    for directory in [dir, &tmp] {
        match fs.create_dir(&scope, directory, DIR_MODE) {
            Ok(()) => {}
            Err(error) if error.kind == FsErrorKind::Exists => {}
            Err(error) => return Err(error),
        }
    }
    let target = dir.join_name(&format!("{stem}.blob"))?;
    let staged = tmp.join_name(&format!("{stem}.blob"))?;
    let kept = if kind == FileKind::File {
        blob::preserve_copy(fs, &scope, subject.path, &tmp, &target, false).map(|_| ())
    } else {
        blob::copy_entry(fs, &scope, subject.path, &staged)
            .and_then(|_| blob::sync_tree(fs, &scope, &staged))
            .and_then(|()| fs.rename(&scope, &staged, &target, RenameMode::NoReplace))
            .and_then(|()| blob::sync_parents(fs, &scope, &[&staged, &target]))
    };
    if let Err(error) = kept {
        blob::remove_entry(fs, &scope, &target).ok();
        blob::remove_entry(fs, &scope, &staged).ok();
        prune(fs, &scope, dir);
        return Err(error);
    }
    describe(ctx, subject, dir, stem, &target);
    Ok(target)
}

/// Writes the description next to the content, so that content that no entry
/// names can still be traced to its target. A failure is ignored: the content
/// itself is already kept.
fn describe(ctx: &LogCtx, subject: &Subject<'_>, dir: &AbsPath, stem: &str, target: &AbsPath) {
    let fs = ctx.fs.as_ref();
    let scope = store::scope(subject.op, ScopePurpose::Maintenance);
    let (Ok(description), Ok(tmp)) = (
        dir.join_name(&format!("{stem}.json")),
        dir.join_name(TEMP_DIR),
    ) else {
        return;
    };
    let body = serde_json::json!({
        "op": subject.op.0,
        "index": subject.index.0,
        "path": subject.path.to_language_string(),
        "content": target.to_language_string(),
    });
    if let Ok(bytes) = serde_json::to_vec_pretty(&body) {
        manifest::write_atomic(fs, &scope, &tmp, &description, &bytes).ok();
    }
}

/// Removes the rescue directory `dir` and its directory of temporary files
/// when nothing is left in them. A directory that still holds content is kept:
/// the removal of a directory fails when it is not empty, and the failure is
/// ignored.
fn prune(fs: &dyn FsWrite, scope: &TxScope, dir: &AbsPath) {
    if let Ok(tmp) = dir.join_name(TEMP_DIR) {
        fs.remove_dir(scope, &tmp).ok();
    }
    fs.remove_dir(scope, dir).ok();
}

/// Reads at most `limit` bytes of the file `path`; `None` when the file is
/// larger or cannot be read.
fn read_limited(fs: &dyn FsWrite, path: &AbsPath, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    fs.open_read(path)
        .ok()?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// Returns the cause that explains why the item does not fit.
fn unfit(file: bool) -> Cause {
    if file {
        Cause::TooLarge
    } else {
        Cause::Unsupported
    }
}

/// Keeps the current content of the entry of `subject` at the first path of
/// the cascade that accepts it. On failure returns every path that was tried
/// with its cause.
pub(crate) fn keep(ctx: &LogCtx, subject: &Subject<'_>) -> Result<Kept, Vec<Attempt>> {
    let fs = ctx.fs.as_ref();
    let mut attempts = Vec::new();
    let meta = match fs.metadata(subject.path, Follow::NoFollow) {
        Ok(meta) => meta,
        Err(error) => {
            attempts.push(Attempt {
                site: RescueSite::SameVolume,
                cause: Cause::Fs(error.kind),
            });
            return Err(attempts);
        }
    };
    if meta.kind == FileKind::Special {
        attempts.push(Attempt {
            site: RescueSite::SameVolume,
            cause: Cause::Unsupported,
        });
        return Err(attempts);
    }
    let stem = stem(subject);
    let stored = Stored {
        stem: &stem,
        kind: meta.kind,
        size: meta.size,
    };
    if let Some(kept) = keep_in_places(ctx, subject, &stored, &mut attempts) {
        return Ok(kept);
    }
    let file = meta.kind == FileKind::File;
    if let Some(kept) = keep_inline(ctx, subject, file, &mut attempts) {
        return Ok(kept);
    }
    if let Some(kept) = keep_in_result_dir(ctx, subject, &stored, &mut attempts) {
        return Ok(kept);
    }
    keep_in_memory(ctx, subject, file, attempts)
}

/// What the cascade stores for a subject: the stem of the name of the copy, and the kind and the
/// size of the entry.
struct Stored<'a> {
    stem: &'a str,
    kind: FileKind,
    size: u64,
}

/// The kept content that a copy in the file `file` of the site `site` gives.
fn kept_file(site: RescueSite, file: AbsPath, size: u64) -> Kept {
    Kept {
        site,
        file: Some(file),
        memory: None,
        content_hex: None,
        size,
    }
}

/// Tries the places of the cascade on the volume of the subject and on the volume of the state
/// in order and stores a copy at the first that accepts it; every place that does not is noted in
/// `attempts`.
fn keep_in_places(
    ctx: &LogCtx,
    subject: &Subject<'_>,
    stored: &Stored<'_>,
    attempts: &mut Vec<Attempt>,
) -> Option<Kept> {
    for place in places(ctx, subject) {
        let same_disk = subject
            .volume
            .is_some_and(|own| place.volume.as_ref() == Some(&own.id));
        if subject.space_short && same_disk {
            attempts.push(Attempt {
                site: place.site,
                cause: Cause::SameDisk,
            });
            continue;
        }
        match store_file(ctx, subject, &place.dir, stored.stem, stored.kind) {
            Ok(file) => return Some(kept_file(place.site, file, stored.size)),
            Err(error) => attempts.push(Attempt {
                site: place.site,
                cause: Cause::Fs(error.kind),
            }),
        }
    }
    None
}

/// Carries the content of a small file in the result; `attempts` gets the site when the entry is
/// no file or does not fit.
fn keep_inline(
    ctx: &LogCtx,
    subject: &Subject<'_>,
    file: bool,
    attempts: &mut Vec<Attempt>,
) -> Option<Kept> {
    let fs = ctx.fs.as_ref();
    match file
        .then(|| read_limited(fs, subject.path, ctx.rescue.inline_max))
        .flatten()
    {
        Some(bytes) => Some(Kept {
            site: RescueSite::ResultInline,
            file: None,
            memory: None,
            size: bytes.len() as u64,
            content_hex: Some(hex::encode(bytes)),
        }),
        None => {
            attempts.push(Attempt {
                site: RescueSite::ResultInline,
                cause: unfit(file),
            });
            None
        }
    }
}

/// Stores a copy next to the result when the configuration names a directory for it; `attempts`
/// gets the site when the copy fails or no directory is configured.
fn keep_in_result_dir(
    ctx: &LogCtx,
    subject: &Subject<'_>,
    stored: &Stored<'_>,
    attempts: &mut Vec<Attempt>,
) -> Option<Kept> {
    let fs = ctx.fs.as_ref();
    let mut result_places = Vec::new();
    if let Some(base) = &ctx.rescue.result_dir {
        push_place(&mut result_places, fs, RescueSite::ResultFile, base);
    }
    match result_places.first() {
        Some(place) => match store_file(ctx, subject, &place.dir, stored.stem, stored.kind) {
            Ok(file) => return Some(kept_file(RescueSite::ResultFile, file, stored.size)),
            Err(error) => attempts.push(Attempt {
                site: RescueSite::ResultFile,
                cause: Cause::Fs(error.kind),
            }),
        },
        None => attempts.push(Attempt {
            site: RescueSite::ResultFile,
            cause: Cause::Unavailable,
        }),
    }
    None
}

/// Holds the content of a file in memory, the last path of the cascade; fails with every attempt
/// when the entry is no file or the memory has no room.
fn keep_in_memory(
    ctx: &LogCtx,
    subject: &Subject<'_>,
    file: bool,
    mut attempts: Vec<Attempt>,
) -> Result<Kept, Vec<Attempt>> {
    let fs = ctx.fs.as_ref();
    let held = file
        .then(|| read_limited(fs, subject.path, ctx.rescue.item_max))
        .flatten()
        .and_then(|bytes| {
            let size = bytes.len() as u64;
            ctx.rescue
                .hold(subject.op, subject.path.to_language_string(), bytes)
                .map(|id| (id, size))
        });
    match held {
        Some((id, size)) => Ok(Kept {
            site: RescueSite::Memory,
            file: None,
            memory: Some(id),
            content_hex: None,
            size,
        }),
        None => {
            attempts.push(Attempt {
                site: RescueSite::Memory,
                cause: unfit(file),
            });
            Err(attempts)
        }
    }
}

/// Keeps `bytes`, the previous value of a target that is not a file (a key of
/// a provider), at the first path of the cascade that accepts it: the state
/// directory of the account, the result, a file next to the result, memory.
pub(crate) fn keep_bytes(
    ctx: &LogCtx,
    op: OpId,
    index: TargetIndex,
    label: &str,
    bytes: &[u8],
) -> Result<Kept, Vec<Attempt>> {
    let fs = ctx.fs.as_ref();
    let scope = store::scope(op, ScopePurpose::Maintenance);
    let mut attempts = Vec::new();
    let stem = format!(
        "{:016x}-{:08x}-{}",
        op.0,
        index.0,
        &uuid::Uuid::new_v4().simple().to_string()[..12]
    );
    let mut bases = vec![(RescueSite::StateDir, Some(ctx.state.root().clone()))];
    bases.push((RescueSite::ResultFile, ctx.rescue.result_dir.clone()));
    for (site, base) in bases {
        if site == RescueSite::ResultFile
            && attempts.len() == 1
            && bytes.len() as u64 <= ctx.rescue.inline_max
        {
            // The result carries small values before a file next to it.
            return Ok(Kept {
                site: RescueSite::ResultInline,
                file: None,
                memory: None,
                size: bytes.len() as u64,
                content_hex: Some(hex::encode(bytes)),
            });
        }
        let Some(dir) = base.and_then(|base| base.join_name(RESCUE_DIR).ok()) else {
            attempts.push(Attempt {
                site,
                cause: Cause::Unavailable,
            });
            continue;
        };
        let written = (|| -> FsResult<AbsPath> {
            let tmp = dir.join_name(TEMP_DIR)?;
            for directory in [&dir, &tmp] {
                match fs.create_dir(&scope, directory, DIR_MODE) {
                    Ok(()) => {}
                    Err(error) if error.kind == FsErrorKind::Exists => {}
                    Err(error) => return Err(error),
                }
            }
            let target = dir.join_name(&format!("{stem}.blob"))?;
            manifest::write_atomic(fs, &scope, &tmp, &target, bytes)?;
            Ok(target)
        })();
        match written {
            Ok(file) => {
                return Ok(Kept {
                    site,
                    file: Some(file),
                    memory: None,
                    content_hex: None,
                    size: bytes.len() as u64,
                });
            }
            Err(error) => {
                prune(fs, &scope, &dir);
                attempts.push(Attempt {
                    site,
                    cause: Cause::Fs(error.kind),
                });
            }
        }
    }
    match ctx.rescue.hold(op, label.to_owned(), bytes.to_vec()) {
        Some(id) => Ok(Kept {
            site: RescueSite::Memory,
            file: None,
            memory: Some(id),
            content_hex: None,
            size: bytes.len() as u64,
        }),
        None => {
            attempts.push(Attempt {
                site: RescueSite::Memory,
                cause: Cause::TooLarge,
            });
            Err(attempts)
        }
    }
}

/// Removes the rescued files that the manifest of a removed entry names.
pub(crate) fn release_entry(fs: &dyn FsWrite, scope: &TxScope, manifest: &manifest::Manifest) {
    let mut names: Vec<String> = Vec::new();
    for record in &manifest.targets {
        names.extend(record.before.blob.clone());
        names.extend(
            record
                .replaced
                .iter()
                .filter_map(|replaced| replaced.blob.clone()),
        );
    }
    release(fs, scope, &names);
}

/// Removes the rescued files named by the recorded blob names `recorded`
/// together with their descriptions; names of other kinds and failures are
/// ignored.
pub(crate) fn release(fs: &dyn FsWrite, scope: &TxScope, recorded: &[String]) {
    for name in recorded {
        let Some(file) = external_path(name) else {
            continue;
        };
        blob::remove_entry(fs, scope, &file).ok();
        let description = file
            .parent()
            .zip(file.file_name().and_then(|name| name.to_str()))
            .and_then(|(directory, name)| {
                let stem = name.strip_suffix(".blob")?;
                directory.join_name(&format!("{stem}.json")).ok()
            });
        if let Some(description) = description {
            blob::remove_entry(fs, scope, &description).ok();
        }
        if let Some(directory) = file.parent() {
            prune(fs, scope, &directory);
        }
    }
}

/// Sentence that names the cause of the failure of a path of the cascade.
fn cause_text(cause: Cause) -> &'static str {
    match cause {
        Cause::Fs(FsErrorKind::NoSpace | FsErrorKind::QuotaExceeded) => "no space left",
        Cause::Fs(FsErrorKind::PermissionDenied) => "permission denied",
        Cause::Fs(FsErrorKind::NotFound) => "not found",
        Cause::Fs(FsErrorKind::Io) => "input/output error",
        Cause::Fs(_) => "the file system refused the write",
        Cause::SameDisk => "skipped, the volume of the target is out of space",
        Cause::Unavailable => "not available",
        Cause::TooLarge => "the content is too large",
        Cause::Unsupported => "this kind of entry cannot be kept there",
    }
}

/// Returns the text that describes the rescue site.
fn site_text(site: RescueSite) -> &'static str {
    match site {
        RescueSite::SameVolume => "another place on the volume",
        RescueSite::StateDir => "the state directory",
        RescueSite::OtherVolume => "another volume",
        RescueSite::ResultInline => "the result",
        RescueSite::ResultFile => "a file next to the result",
        RescueSite::Memory => "memory",
        _ => "another place",
    }
}

/// Plain statement of why the marker of a reason arises.
pub(crate) fn reason_text(reason: Irreversible) -> &'static str {
    match reason {
        Irreversible::ExternalEffect => {
            "a program with an effect outside the local file system was run"
        }
        Irreversible::RemoteRefUpdated => "references of a remote repository were updated",
        Irreversible::RemoteRefsFetched => {
            "references of a remote repository were fetched into the local repository"
        }
        Irreversible::Network => "a network request that changes remote state was sent",
        Irreversible::Database => "a database was changed without a preserved copy",
        Irreversible::ProcessStopped => "a process or job was stopped",
        Irreversible::ServiceChanged => "the state of a system service was changed",
        Irreversible::PackageChanged => "system packages were installed, removed or upgraded",
        Irreversible::PreviousContentNotKept => {
            "a program or an external write changed the file and the previous content was not kept"
        }
        Irreversible::NoSpaceForCopy => "there was no space for a copy of the previous content",
        Irreversible::TrashInactive => "the trash is disabled or its space service is not running",
        Irreversible::NetworkVolume => "the target lies on a network volume without a log",
        Irreversible::RemovableVolume => "the target lies on a removable volume without a log",
        Irreversible::Purged => "log entries were purged",
        Irreversible::SpecialFile => {
            "the target is a special file (device, pipe, socket or pseudo file system)"
        }
        Irreversible::TooLargeForTrash => {
            "the operation is larger than the limit for a single trash entry"
        }
        Irreversible::ReleasedForSpace => {
            "preserved content of part of a bulk operation was released to free disk space"
        }
        Irreversible::JobOutputRemoved => "the kept output of a background job was removed",
        Irreversible::ProcessStateChanged => "the state of a running process was changed",
        Irreversible::TrashEntriesExpired => {
            "log entries of earlier operations expired because of this operation"
        }
        Irreversible::TrashError => "the trash failed while recording the operation",
        _ => "the trash could not keep the previous content",
    }
}

/// Whether a failure with `reason` is a failure of the log that the
/// cascade of preservation paths may overcome, as opposed to a decision of
/// the configuration, of the class of the volume or of the size limits.
pub(crate) fn cascades(reason: Irreversible) -> bool {
    matches!(
        reason,
        Irreversible::TrashError | Irreversible::NoSpaceForCopy
    )
}

/// Complete message of an operation that was carried out without the
/// possibility of undo. Never shortened.
pub(crate) fn alert_lost(path: &str, reason: Irreversible, attempts: &[Attempt]) -> String {
    let mut message = format!(
        "The operation changed {path} without any possibility of undo: the previous content was not preserved because {}.",
        reason_text(reason)
    );
    if attempts.is_empty() {
        if cascades(reason) {
            message.push_str(
                " No other path of preservation was tried: the target had already changed when the trash failed, or its previous state is not content that a copy at another place can keep.",
            );
        } else {
            message.push_str(
                " This is a decision of the configuration, of the class of the volume or of the size limits, or the effect of a program, and not a failure of the trash that another place could overcome, so no other path of preservation was tried.",
            );
        }
        return message;
    }
    message.push_str(
        " Paths of preservation tried, none of which could hold the content: the trash of the volume",
    );
    for attempt in attempts {
        message.push_str(&format!(
            "; {} ({})",
            site_text(attempt.site),
            cause_text(attempt.cause)
        ));
    }
    message.push('.');
    message
}

/// Complete message of an operation that removed a target on request without
/// keeping its content (`erase`). Never shortened.
pub(crate) fn alert_erased(path: &str) -> String {
    format!(
        "The operation erased {path} on request: its content was deliberately not kept, no copy exists in the trash or anywhere else, and `undo` cannot bring it back."
    )
}

/// Complete message of the removal of a reproducible directory (`node_modules`,
/// the output of a build) that the trash did not keep. Never shortened.
pub(crate) fn alert_reproducible(path: &str) -> String {
    format!(
        "The operation removed {path} without a copy in the trash: the directory can be recreated by the build, so its content was deliberately not kept and `undo` cannot bring it back."
    )
}

/// Complete message for content that was kept but that no log entry names,
/// so that `undo` cannot bring it back. Never shortened.
pub(crate) fn alert_kept(path: &str, reason: Irreversible, kept: &Kept) -> String {
    let place = match kept.site {
        RescueSite::ResultInline => {
            "in the notable effect of the result of the operation".to_owned()
        }
        RescueSite::Memory => format!(
            "in the memory of this process ({}); it is lost when the process ends",
            kept.location().unwrap_or_default()
        ),
        _ => format!("in the file {}", kept.location().unwrap_or_default()),
    };
    format!(
        "The operation changed {path} and `undo` cannot bring it back, because {}. The previous content ({} bytes) was kept {place}, outside any trash entry; restore it by writing it back to the target.",
        reason_text(reason),
        kept.size
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: external names round trip only inside rescue directories.
    #[test]
    fn external_names_round_trip_only_inside_rescue_directories() {
        let inside = AbsPath::for_test("/vol/.nurt-rescue/0000000000000001-00000000-abc.blob");
        let name = external_name(&inside);
        assert_eq!(external_path(&name), Some(inside));
        for refused in [
            "rescue:/vol/other/0000000000000001-00000000-abc.blob",
            "rescue:/vol/.nurt-rescue/x.json",
            "rescue:relative/.nurt-rescue/x.blob",
            "blobs/0000000000000001.blob",
        ] {
            assert_eq!(external_path(refused), None, "{refused}");
        }
    }

    /// Covers the case: every reason of the irreversible marker has its own text.
    #[test]
    fn every_reason_of_the_irreversible_marker_has_its_own_text() {
        let generic = reason_text(Irreversible::TrashError);
        for reason in Irreversible::ALL {
            let text = reason_text(*reason);
            assert!(!text.is_empty(), "{reason}");
            if *reason != Irreversible::TrashError {
                assert_ne!(text, generic, "{reason}");
            }
            assert!(
                alert_lost("/a", *reason, &[]).contains(text),
                "the alert of {reason} states the reason"
            );
        }
    }

    /// Covers the case: the alert names every path that was tried.
    #[test]
    fn the_alert_names_every_path_that_was_tried() {
        let attempts = [
            Attempt {
                site: RescueSite::SameVolume,
                cause: Cause::SameDisk,
            },
            Attempt {
                site: RescueSite::StateDir,
                cause: Cause::Fs(FsErrorKind::NoSpace),
            },
            Attempt {
                site: RescueSite::Memory,
                cause: Cause::TooLarge,
            },
        ];
        let message = alert_lost("/a/b", Irreversible::NoSpaceForCopy, &attempts);
        assert!(message.contains("without any possibility of undo"));
        assert!(message.contains("/a/b"));
        assert!(message.contains("another place on the volume"));
        assert!(message.contains("the state directory (no space left)"));
        assert!(message.contains("memory (the content is too large)"));
    }

    /// Checks that only failures of the log cascade.
    #[test]
    fn only_failures_of_the_log_cascade() {
        for reason in Irreversible::ALL {
            let expected = matches!(
                reason,
                Irreversible::TrashError | Irreversible::NoSpaceForCopy
            );
            assert_eq!(cascades(*reason), expected, "{reason}");
        }
    }

    /// Covers the case: memory holds content and gives it back once.
    #[test]
    fn memory_holds_content_and_gives_it_back_once() {
        let rescue = Rescue::default();
        let id = rescue
            .hold(OpId(1), "/a".to_owned(), b"old".to_vec())
            .unwrap();
        assert_eq!(rescue.held().len(), 1);
        assert_eq!(rescue.take(id).unwrap().bytes, b"old");
        assert!(rescue.take(id).is_none());
        assert!(rescue.held().is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
