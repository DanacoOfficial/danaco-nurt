// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::stage::resolved
// Responsibility:   Staging of resolved conflicts together with the working tree files that hold them.
// Dependencies:     bstr, gix, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Staging of resolved conflicts together with the working tree files that
//! hold them.
//!
//! [`plan_resolved`] computes an index in which the conflict stages of the
//! given paths are replaced by one entry (or removed), without reading the
//! working tree: the content is given. [`StagePlan::apply_with_files`] writes
//! the working tree files and the index through one mutation transaction, so
//! that one `undo` restores both.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bstr::{BString, ByteSlice};
use gix::index::entry::Flags;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{Expect, Mutation, MutationTx, TargetAction, TargetPath, TargetSpec};

use super::{Builder, ChangeKind, StagePlan, StagedPath, head_tree};
use crate::diff::Reader;
use crate::repo::GitRepo;
use crate::repo::index::locked_write;
use crate::repo::lock::{LockedWrite, content_hash, ensure_unlocked, record_object_writes};

/// Resolution of one conflicted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Resolved {
    /// The path holds `data` with `mode` after the resolution.
    Content {
        /// Content of the file as in the working tree.
        data: Vec<u8>,
        /// Mode of the index entry.
        mode: u32,
    },
    /// The path does not exist after the resolution.
    Removed,
}

/// Change of a working tree file made together with the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileEdit {
    /// Replace or create the file.
    Write {
        /// Absolute path of the file.
        path: PathBuf,
        /// New content.
        bytes: Vec<u8>,
    },
    /// Delete the file.
    Remove {
        /// Absolute path of the file.
        path: PathBuf,
    },
}

impl FileEdit {
    /// Returns the target specification of the resolved change.
    fn target(&self) -> Result<TargetSpec> {
        match self {
            Self::Write { path, bytes } => LockedWrite::new(path.clone(), bytes.clone()).target(),
            Self::Remove { path } => {
                let expect = std::fs::read(path).map_or(Expect::Unchecked, |previous| {
                    Expect::Hash(content_hash(&previous))
                });
                Ok(TargetSpec {
                    path: TargetPath::Fs(absolute(path)?),
                    action: TargetAction::Delete,
                    expect,
                    size_hint: None,
                })
            }
        }
    }

    /// Returns the mutation of the resolved change.
    fn mutation(&self) -> Mutation {
        match self {
            Self::Write { bytes, .. } => Mutation::WriteBytes(bytes.clone()),
            Self::Remove { .. } => Mutation::Remove,
        }
    }
}

/// Converts the path into an absolute path.
fn absolute(path: &std::path::Path) -> Result<AbsPath> {
    AbsPath::new(path).map_err(|_| {
        Error::new(
            ErrorCode::Io,
            format!("repository path is not absolute: {}", path.display()),
        )
    })
}

/// Plans the index in which every path of `items` is resolved.
///
/// The content of a [`Resolved::Content`] is converted as `git add` converts
/// the file; the conflict stages of the path move into the resolve-undo data.
///
/// # Errors
///
/// `E_GIT_UNSUPPORTED` for a bare repository or a mode the index cannot
/// store, and `E_IO` when the index or an object cannot be read.
pub(crate) fn plan_resolved(repo: &GitRepo, items: &[(BString, Resolved)]) -> Result<StagePlan> {
    let Some(workdir) = repo.workdir() else {
        return Err(Error::new(
            ErrorCode::GitUnsupported,
            "a bare repository has no working tree to resolve conflicts in; run the command in a working tree",
        )
        .with_problem("bare"));
    };
    let mut builder = Builder {
        repo,
        workdir: workdir.to_path_buf(),
        index: repo.read_index()?,
        reader: Reader::new(repo.gix())?,
        head_tree: head_tree(repo)?,
        untracked: None,
        blobs: BTreeMap::new(),
        changes: Vec::new(),
        embedded: Vec::new(),
    };
    for (path, resolved) in items {
        match resolved {
            Resolved::Content { data, mode } => {
                let converted = builder.reader.to_git(path.as_bstr(), data)?;
                let id = builder.blob(converted)?;
                builder.set_entry(path.as_bstr(), id, *mode, Flags::empty())?;
                builder.record(path.as_bstr(), ChangeKind::Modified, Some(id));
            }
            Resolved::Removed => {
                builder.remove(path.as_bstr());
                builder.record(path.as_bstr(), ChangeKind::Deleted, None);
            }
        }
    }
    Ok(StagePlan {
        index: builder.index,
        blobs: builder.blobs,
        changes: builder.changes,
        excluded: 0,
        ignored: Vec::new(),
        embedded: Vec::new(),
    })
}

impl StagePlan {
    /// Writes the new blobs, the working tree files of `files` and the index
    /// through one declaration of targets, so that one undo restores them
    /// all. The index is not written when the plan has no change.
    ///
    /// # Errors
    ///
    /// `E_IO` when a blob or a file cannot be written, `E_GIT_LOCKED` when
    /// `index.lock` exists, `E_STALE` when a file changed after the plan was
    /// made, and the errors of the transaction.
    pub(crate) fn apply_with_files(
        mut self,
        repo: &GitRepo,
        tx: &mut dyn MutationTx,
        files: &[FileEdit],
    ) -> Result<Vec<StagedPath>> {
        for data in self.blobs.values() {
            repo.gix().write_blob(data).map_err(|error| {
                Error::new(
                    ErrorCode::Io,
                    format!("cannot write a blob to the object store: {error}"),
                )
            })?;
        }
        if !self.blobs.is_empty() {
            record_object_writes(tx, repo);
        }
        let write_index = !self.changes.is_empty();
        let mut specs = files
            .iter()
            .map(FileEdit::target)
            .collect::<Result<Vec<_>>>()?;
        let index_write = if write_index {
            repo.smudge_racily_clean(&mut self.index)?;
            let write = locked_write(&mut self.index)?;
            ensure_unlocked(write.file())?;
            specs.push(write.target()?);
            Some(write)
        } else {
            None
        };
        if specs.is_empty() {
            return Ok(Vec::new());
        }
        let preserved = tx.preserve(&specs)?;
        for (file, item) in files.iter().zip(&preserved) {
            tx.apply(item.index, file.mutation())?;
        }
        if let (Some(write), Some(item)) = (index_write, preserved.last()) {
            ensure_unlocked(write.file())?;
            tx.apply(item.index, Mutation::WriteBytes(write.bytes().to_vec()))?;
        }
        Ok(self.changes)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
