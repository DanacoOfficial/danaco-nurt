// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::staging
// Responsibility:   Reopening of the staged file of a write, also when its permission bits refuse writing.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reopening of the staged file of a write, also when its permission bits
//! refuse writing.
//!
//! A write puts the new content into a staged file next to the target and
//! switches it in. The staged file of content with a read-only mode
//! (`file_mode: "0444"`) or of the copy of a read-only file (a git object) is
//! opened for writing again by the commit, which its bits refuse; the owner
//! gets the write bit for the time the handle is open and the original bits are
//! set on the handle just before the file is switched in.

use nurt_contracts::fs::{
    AbsPath, Follow, FsError, FsErrorKind, FsResult, FsWrite, MetaChange, TxScope, WriteHandle,
};
use nurt_contracts::log::CloneMode;

/// Write permission of the owner.
const OWNER_WRITE: u32 = 0o200;

/// Creates the staged file `staged` as a copy of `source`: a block clone, or a
/// byte copy when the file system cannot clone the pair of files and `clone`
/// does not demand a clone. A copy by `copy_file` keeps the holes of a sparse
/// file and does not pass the data through the process.
///
/// Fails with `Unsupported` when `clone` is `Always` and the clone is not
/// possible, and with the error of the clone or of the copy otherwise.
pub(crate) fn copy_into_staged(
    fs: &dyn FsWrite,
    scope: &TxScope,
    source: &AbsPath,
    staged: &AbsPath,
    clone: CloneMode,
) -> FsResult<()> {
    let shared = if clone == CloneMode::Never {
        Err(FsError::new(FsErrorKind::Unsupported, "clone_file", None))
    } else {
        fs.clone_file(scope, source, staged)
    };
    match shared {
        Err(error)
            if matches!(
                error.kind,
                FsErrorKind::Unsupported | FsErrorKind::CrossDevice
            ) && clone != CloneMode::Always =>
        {
            fs.copy_file(scope, source, staged).map(|_| ())
        }
        other => other,
    }
}

/// Opens the staged file `path` of a write for writing. A staged file whose
/// permission bits refuse writing (the copy of a read-only source, or content
/// staged with a mode such as `0444`) gets the write bit of its owner while the
/// handle is open. The original bits are returned in that case, so that the
/// caller sets them on the handle as its last change, before the file is
/// switched in.
///
/// Fails with the error of the open, and with the error of reading or changing
/// the permission bits.
pub(crate) fn open_staged(
    fs: &dyn FsWrite,
    scope: &TxScope,
    path: &AbsPath,
) -> FsResult<(Box<dyn WriteHandle>, Option<u32>)> {
    match fs.open_in_place(scope, path) {
        Err(error) if error.kind == FsErrorKind::PermissionDenied => {
            let mode = fs.metadata(path, Follow::NoFollow)?.mode;
            let change = MetaChange {
                mode: Some(mode | OWNER_WRITE),
                ..MetaChange::default()
            };
            fs.set_meta(scope, path, &change)?;
            Ok((fs.open_in_place(scope, path)?, Some(mode)))
        }
        other => other.map(|handle| (handle, None)),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
