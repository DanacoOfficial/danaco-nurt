// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::blob
// Responsibility:   Preserved content and metadata files.
// Dependencies:     nurt_contracts, sha2
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Preserved content and metadata files.
//!
//! A clone or copy of previous content is created under a temporary name in
//! the `tmp/` directory of the entry, flushed and only then renamed to its
//! final name in `blobs/`: an existing blob is always complete. Content moved
//! or exchanged into the trash keeps its file identity, so it is recognised
//! by the identity recorded in the manifest.

use std::collections::{HashMap, HashSet};
use std::io::Read;

use nurt_contracts::fs::{
    AbsPath, Durability, ExtendedMeta, FileId, FileKind, Follow, FsError, FsErrorKind, FsResult,
    FsWrite, LinkKind, MetaChange, RenameMode, TxScope,
};
use nurt_contracts::log::PreserveMode;

use crate::manifest;

/// Size of the buffer of streamed copies.
pub(crate) const COPY_BUFFER: usize = 64 * 1024;

/// Owner read, write and search permission of a directory.
const OWNER_RWX: u32 = 0o700;

/// Write permission of the owner.
const OWNER_WRITE: u32 = 0o200;

/// Preserves the content of the file `source` as the blob `blob`: a clone
/// when `allow_clone` holds and the volume supports it, otherwise a byte
/// copy. Returns the mode used.
///
/// The copy is written under the name of the blob in `temp_dir`, flushed
/// and renamed; the blob never exists incomplete. Both directories are
/// flushed before the function returns, so the blob is durable.
pub(crate) fn preserve_copy(
    fs: &dyn FsWrite,
    scope: &TxScope,
    source: &AbsPath,
    temp_dir: &AbsPath,
    blob: &AbsPath,
    allow_clone: bool,
) -> FsResult<PreserveMode> {
    let name = blob
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| FsError::new(FsErrorKind::InvalidPath, "preserve", Some(blob.as_path())))?;
    let temp = temp_dir.join_name(name)?;
    discard(fs, scope, &temp)?;
    let mode = copy_into(fs, scope, source, &temp, allow_clone).inspect_err(|_| {
        discard(fs, scope, &temp).ok();
    })?;
    let durable = sync_copy(fs, scope, &temp)
        .and_then(|()| fs.rename(scope, &temp, blob, RenameMode::NoReplace));
    if let Err(error) = durable {
        discard(fs, scope, &temp).ok();
        return Err(error);
    }
    sync_parents(fs, scope, &[&temp, blob])?;
    Ok(mode)
}

/// Flushes the data of a newly made copy. A copy of a file whose
/// permission bits refuse writing (a pack file of a repository, a file with
/// mode `0444`) cannot be opened for writing: its owner gets the write bit
/// while the copy is flushed, and the bits of the file are restored after.
fn sync_copy(fs: &dyn FsWrite, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
    let flush = || {
        fs.open_in_place(scope, path)
            .and_then(|mut handle| handle.sync(Durability::Full))
    };
    match flush() {
        Err(error) if error.kind == FsErrorKind::PermissionDenied => {
            let mode = fs.metadata(path, Follow::NoFollow)?.mode;
            let change = |mode: u32| MetaChange {
                mode: Some(mode),
                ..MetaChange::default()
            };
            fs.set_meta(scope, path, &change(mode | OWNER_WRITE))?;
            let flushed = flush();
            let restored = fs.set_meta(scope, path, &change(mode));
            flushed.and(restored)
        }
        other => other,
    }
}

/// Flushes the directories holding `paths`, each once. A rename is durable
/// when the directories of its source and destination are flushed.
pub(crate) fn sync_parents(fs: &dyn FsWrite, scope: &TxScope, paths: &[&AbsPath]) -> FsResult<()> {
    let mut flushed: Vec<AbsPath> = Vec::with_capacity(paths.len());
    for path in paths {
        if let Some(parent) = path.parent()
            && !flushed.contains(&parent)
        {
            fs.sync_dir(scope, &parent)?;
            flushed.push(parent);
        }
    }
    Ok(())
}

/// Flushes the metadata of the entry at `path`: a file through a write
/// handle, a directory directly. A file that cannot be opened for writing
/// (read-only permission bits) and entries of other kinds are flushed
/// through their directory.
pub(crate) fn sync_entry(fs: &dyn FsWrite, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
    match fs.metadata(path, Follow::NoFollow)?.kind {
        FileKind::Directory => fs.sync_dir(scope, path),
        FileKind::File => match fs.open_in_place(scope, path) {
            Ok(mut handle) => handle.sync(Durability::Full),
            Err(error) if error.kind == FsErrorKind::PermissionDenied => {
                sync_parents(fs, scope, &[path])
            }
            Err(error) => Err(error),
        },
        _ => sync_parents(fs, scope, &[path]),
    }
}

/// Flushes a copied entry: every file and directory below `path` and the
/// directory holding `path`.
pub(crate) fn sync_tree(fs: &dyn FsWrite, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
    let mut pending = vec![path.clone()];
    while let Some(next) = pending.pop() {
        if fs.metadata(&next, Follow::NoFollow)?.kind == FileKind::Directory {
            for child in fs.read_dir(&next)? {
                let name = child?.name;
                let name = name.to_str().ok_or_else(|| {
                    FsError::new(FsErrorKind::InvalidPath, "sync_tree", Some(next.as_path()))
                })?;
                pending.push(next.join_name(name)?);
            }
        }
        sync_entry(fs, scope, &next)?;
    }
    sync_parents(fs, scope, &[path])
}

/// Copies the source into the scope of the transaction.
fn copy_into(
    fs: &dyn FsWrite,
    scope: &TxScope,
    source: &AbsPath,
    dest: &AbsPath,
    allow_clone: bool,
) -> FsResult<PreserveMode> {
    if allow_clone {
        match fs.clone_file(scope, source, dest) {
            Ok(()) => return Ok(PreserveMode::Clone),
            // A clone does not cross volumes: the trash of a volume without
            // one lies on another volume, so the bytes are copied.
            Err(error)
                if matches!(
                    error.kind,
                    FsErrorKind::Unsupported | FsErrorKind::CrossDevice
                ) => {}
            Err(error) => return Err(error),
        }
    }
    fs.copy_file(scope, source, dest)?;
    Ok(PreserveMode::Copy)
}

/// Removes a leftover file; a missing file is not an error.
pub(crate) fn discard(fs: &dyn FsWrite, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
    match fs.remove_file(scope, path) {
        Err(error) if error.kind != FsErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Removes an entry of any kind; a missing entry is not an error.
pub(crate) fn remove_entry(fs: &dyn FsWrite, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
    let kind = match fs.metadata(path, Follow::NoFollow) {
        Ok(meta) => meta.kind,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if kind == FileKind::Directory {
        fs.remove_tree(scope, path, 1).map(|_| ())
    } else {
        fs.remove_file(scope, path)
    }
}

/// Fails with `Unsupported` when `source` or an entry below it is a device,
/// a pipe or a socket, which cannot be copied. The check runs before anything
/// is written, so a refused tree leaves no partial copy behind.
fn refuse_special_entries(fs: &dyn FsWrite, source: &AbsPath) -> FsResult<()> {
    match first_special_entry(fs, source)? {
        Some(path) => Err(FsError::new(
            FsErrorKind::Unsupported,
            "copy",
            Some(path.as_path()),
        )),
        None => Ok(()),
    }
}

/// The first device, pipe or socket in `source` or below it, or none. Such an
/// entry cannot be copied, so a tree that holds one is moved as a whole.
pub(crate) fn first_special_entry(fs: &dyn FsWrite, source: &AbsPath) -> FsResult<Option<AbsPath>> {
    let mut pending = vec![source.clone()];
    while let Some(path) = pending.pop() {
        match fs.extended_metadata(&path, Follow::NoFollow)?.basic.kind {
            FileKind::Directory => {
                for child in fs.read_dir(&path)? {
                    let name = child?.name;
                    let name = name.to_str().ok_or_else(|| {
                        FsError::new(FsErrorKind::InvalidPath, "copy", Some(path.as_path()))
                    })?;
                    pending.push(path.join_name(name)?);
                }
            }
            FileKind::Special => return Ok(Some(path)),
            _ => {}
        }
    }
    Ok(None)
}

/// Copies an entry of any kind to the new path `dest`: files by
/// [`FsWrite::copy_file`], directories recursively, links as links. Used when
/// a rename crosses volumes or overlay layers. Names of one file inside the
/// tree stay hard links of one file, as a rename keeps them. Returns the
/// copied bytes.
pub(crate) fn copy_entry(
    fs: &dyn FsWrite,
    scope: &TxScope,
    source: &AbsPath,
    dest: &AbsPath,
) -> FsResult<u64> {
    copy_entries(fs, scope, vec![(source.clone(), dest.clone())])
}

/// Copies several entries, each pair from its source to its new path, as
/// [`copy_entry`] copies one. Names of one file among all the entries stay
/// hard links of one file. Returns the copied bytes.
pub(crate) fn copy_entries(
    fs: &dyn FsWrite,
    scope: &TxScope,
    pairs: Vec<(AbsPath, AbsPath)>,
) -> FsResult<u64> {
    for (source, _) in &pairs {
        refuse_special_entries(fs, source)?;
    }
    let mut copied = 0;
    let mut sealed: Vec<(AbsPath, u32)> = Vec::new();
    // The first copy of each file with more than one name, by its identity.
    let mut linked: HashMap<FileId, AbsPath> = HashMap::new();
    let mut pending = pairs;
    while let Some((from, to)) = pending.pop() {
        let meta = fs.extended_metadata(&from, Follow::NoFollow)?;
        match meta.basic.kind {
            FileKind::Directory => {
                // A directory without owner write permission could not take its
                // entries, so it is created writable and sealed after the copy.
                let working = meta.basic.mode | OWNER_RWX;
                fs.create_dir(scope, &to, working)?;
                if working != meta.basic.mode {
                    sealed.push((to.clone(), meta.basic.mode));
                }
                for child in fs.read_dir(&from)? {
                    let name = child?.name;
                    let name = name.to_str().ok_or_else(|| {
                        FsError::new(FsErrorKind::InvalidPath, "copy", Some(from.as_path()))
                    })?;
                    pending.push((from.join_name(name)?, to.join_name(name)?));
                }
            }
            FileKind::Symlink | FileKind::Junction => {
                let target = fs.read_link(&from)?;
                let kind = if meta.basic.kind == FileKind::Junction {
                    LinkKind::Junction
                } else {
                    LinkKind::SymlinkFile
                };
                fs.create_link(scope, &target, &to, kind)?;
                if meta.basic.kind == FileKind::Symlink {
                    // The copy takes the place of a rename, which keeps the
                    // time of the link; a system that cannot set the time of
                    // a link keeps the time of the creation.
                    let timed = MetaChange {
                        modified_ns: Some(meta.basic.modified_ns),
                        ..MetaChange::default()
                    };
                    fs.set_meta(scope, &to, &timed).ok();
                }
            }
            FileKind::File | FileKind::Special | _ => {
                let shared = meta.basic.links > 1;
                if shared && let Some(first) = linked.get(&meta.basic.file_id) {
                    fs.hard_link(scope, first, &to)?;
                    continue;
                }
                if shared {
                    linked.insert(meta.basic.file_id, to.clone());
                }
                copied += fs.copy_file(scope, &from, &to)?;
                // The copy takes the place of a rename, so it keeps the
                // permissions, owner and times of the entry as a rename does.
                // The copy of a file without write permission (mode 0444) is
                // not opened for writing: the metadata is restored by path.
                fs.restore_meta(scope, &to, &meta)?;
            }
        }
    }
    for (path, mode) in sealed.into_iter().rev() {
        let change = MetaChange {
            mode: Some(mode),
            ..MetaChange::default()
        };
        fs.set_meta(scope, &path, &change)?;
    }
    Ok(copied)
}

/// Writes preserved metadata atomically.
pub(crate) fn write_meta(
    fs: &dyn FsWrite,
    scope: &TxScope,
    temp_dir: &AbsPath,
    path: &AbsPath,
    meta: &ExtendedMeta,
) -> FsResult<()> {
    let bytes = serde_json::to_vec(meta)
        .map_err(|_| FsError::new(FsErrorKind::Io, "encode_meta", Some(path.as_path())))?;
    manifest::write_atomic(fs, scope, temp_dir, path, &bytes)
}

/// Copies the content of `source` into the open handle `dest` from its
/// current position, feeding every byte to `hasher`. Returns the number of
/// bytes.
pub(crate) fn stream_copy(
    fs: &dyn FsWrite,
    source: &AbsPath,
    dest: &mut dyn nurt_contracts::fs::WriteHandle,
    mut hasher: Option<&mut sha2::Sha256>,
) -> FsResult<u64> {
    use sha2::Digest;
    let mut reader = fs.open_read(source)?;
    let mut buffer = vec![0_u8; COPY_BUFFER];
    let mut total = 0_u64;
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|_| FsError::new(FsErrorKind::Io, "read", Some(source.as_path())))?;
        if read == 0 {
            return Ok(total);
        }
        let chunk = buffer.get(..read).unwrap_or_default();
        if let Some(hasher) = hasher.as_deref_mut() {
            hasher.update(chunk);
        }
        manifest::write_all(dest, chunk)?;
        total += read as u64;
    }
}

/// Accounting of logical bytes held by one operation.
///
/// Moved, exchanged, hard-linked, cloned and copied content counts with its
/// logical size; content that keeps its file identity counts once per
/// identity; content that still has names outside the trash counts zero.
#[derive(Debug, Default)]
pub(crate) struct HeldBytes {
    seen: HashSet<FileId>,
}

impl HeldBytes {
    /// Bytes held for one preserved target.
    ///
    /// `identity` is the identity of the preserved file when it keeps the
    /// identity of the previous file (moved or exchanged content); `shared`
    /// holds when the preserved file still has other names.
    pub(crate) fn count(
        &mut self,
        mode: PreserveMode,
        size: u64,
        identity: Option<FileId>,
        shared: bool,
    ) -> u64 {
        let keeps_content = matches!(
            mode,
            PreserveMode::Moved
                | PreserveMode::Exchange
                | PreserveMode::ReplaceBackup
                | PreserveMode::Hardlink
                | PreserveMode::Clone
                | PreserveMode::Copy
        );
        if !keeps_content || shared {
            return 0;
        }
        match identity {
            Some(identity) if !self.seen.insert(identity) => 0,
            _ => size,
        }
    }
}

#[cfg(test)]
#[path = "tests/blob.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
