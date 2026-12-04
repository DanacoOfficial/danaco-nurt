// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::common::protect
// Responsibility:   Refusal of the protected paths for the commands that remove, move or overwrite.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Refusal of the protected paths for the commands that remove, move or
//! overwrite.
//!
//! The list is [`nurt_contracts::protect`]; this module adds the facts of the
//! host (the operating system, the home directory and the state directory of
//! the execution context) and the check of the mount point, which needs the
//! file system. The refusal is `E_INVALID_VALUE` and holds with `approve` and
//! with `privilege: elevated`.

use nurt_contracts::error::Result;
use nurt_contracts::fs::{AbsPath, FileKind, FileMeta, Follow, Fs, FsErrorKind};
use nurt_contracts::protect::{Facts, Protection, protection};
use nurt_contracts::stage::ExecCtx;

/// Refuses `path` when it is a protected path or the root of a mount.
///
/// # Errors
///
/// `E_INVALID_VALUE` with the check in `problem` and the path in `found`.
pub(crate) fn check(ctx: &ExecCtx, path: &AbsPath) -> Result<()> {
    lexical(ctx, path)?;
    if let Some(fs) = ctx.fs() {
        mount(fs, path)?;
    }
    Ok(())
}

/// Refuses `path` as the target of a command that creates or overwrites
/// (`copy`, `write`, the destination of `move`) when it is a protected
/// directory that exists: a new file next to the system directories, such as
/// `/var/app.log`, is an ordinary write.
///
/// # Errors
///
/// `E_INVALID_VALUE` with the check in `problem` and the path in `found`.
pub(crate) fn check_target(ctx: &ExecCtx, path: &AbsPath) -> Result<()> {
    let exists = ctx.fs().is_some_and(|fs| {
        fs.metadata(path, Follow::Follow)
            .is_ok_and(|meta| meta.kind == FileKind::Directory)
    });
    if exists { check(ctx, path) } else { Ok(()) }
}

/// The refusal by the list of protected paths: the path as written, and,
/// when the entry exists, the real path with every symbolic link resolved, so
/// that a link to a protected path, or a path through such a link, is refused
/// as the protected path itself.
pub(crate) fn lexical(ctx: &ExecCtx, path: &AbsPath) -> Result<()> {
    listed(ctx, path)?;
    if let Some(fs) = ctx.fs()
        && let Ok(real) = fs.real_path(path)
        && real != *path
    {
        listed(ctx, &real)?;
    }
    Ok(())
}

/// The refusal by the list of protected paths for the path as given.
fn listed(ctx: &ExecCtx, path: &AbsPath) -> Result<()> {
    let info = ctx.host().info();
    let home = info.home.to_string_lossy().into_owned();
    let state = ctx
        .state_dir()
        .map(|dir| dir.to_string_lossy().into_owned());
    let facts = Facts {
        os: Some(info.os),
        home: Some(home.as_str()),
        state_dir: state.as_deref(),
    };
    let text = path.to_language_string();
    match protection(&facts, &text) {
        Some(found) => Err(found.error(&text)),
        None => Ok(()),
    }
}

/// Whether the entry is the root of a mount: it lies on another device than
/// its parent, or the volume reports it as its mount point.
pub(crate) fn is_mount_point(
    meta: &FileMeta,
    parent: &FileMeta,
    mount: Option<&AbsPath>,
    path: &AbsPath,
) -> bool {
    meta.kind == FileKind::Directory
        && (meta.file_id.volume != parent.file_id.volume || mount == Some(path))
}

/// Refuses a directory that is the root of a mount. A path that does not exist
/// or cannot be read is not refused here: the command reports it.
fn mount(fs: &dyn Fs, path: &AbsPath) -> Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    let Ok(meta) = fs.metadata(path, Follow::NoFollow) else {
        return Ok(());
    };
    let parent_meta = match fs.metadata(&parent, Follow::NoFollow) {
        Ok(meta) => meta,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let volume = fs.volume(path).ok().map(|volume| volume.mount);
    if is_mount_point(&meta, &parent_meta, volume.as_ref(), path) {
        return Err(Protection::MOUNT_POINT.error(&path.to_language_string()));
    }
    Ok(())
}
