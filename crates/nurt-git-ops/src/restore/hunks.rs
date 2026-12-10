// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-ops::restore::hunks
// Responsibility:   Restoration of selected hunks, as `git restore --patch` does.
// Dependencies:     bstr, gix, gix_index, nurt_contracts, nurt_git
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Restoration of selected hunks, as `git restore --patch` does.
//!
//! Hunks are named by the identifiers of `git.stage` (`path#number`, with an
//! optional fingerprint and row selection). In the working tree the selected
//! hunks between the index and the file are taken back; in the index the
//! selected hunks between `HEAD` and the index are taken back. The restored
//! content of every file is written to a tree of its own, which is then
//! restored like a source revision, so the working tree and index rules of
//! [`plan_paths`] apply unchanged.

use bstr::{BStr, BString, ByteSlice};
use gix::ObjectId;
use gix::object::tree::EntryKind;
use gix_index::entry::{Flags, Stage};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_git::apply::{ApplyContext, ApplyPlan, PathSource, PathsRequest, plan_paths};
use nurt_git::diff::{
    Direction, HunkId, HunkProblem, Reader, Side, apply_selected, hunk_error, hunks_for,
};
use nurt_git::hunk_select::{self, Base, Mode};

use super::RestoreRequest;

/// Mode of a regular file in the index.
const MODE_FILE: u32 = 0o100_644;
/// Mode of an executable file in the index.
const MODE_EXECUTABLE: u32 = 0o100_755;
/// Mode of a symbolic link in the index.
const MODE_LINK: u32 = 0o120_000;
/// Pathspec prefix that matches a path byte for byte.
const LITERAL: &str = ":(literal)";

/// Side whose hunks are taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// Changes of the working tree against the index.
    Worktree,
    /// Changes of the index against `HEAD`.
    Index,
}

/// Plans the restoration of the hunks of `request`.
pub(super) fn plan_hunks(ctx: &ApplyContext<'_>, request: &RestoreRequest) -> Result<ApplyPlan> {
    let target = target_of(request)?;
    let groups = hunk_select::group_ids(&request.hunks)?;
    let repo = ctx.repo();
    let mut reader = Reader::new(repo)?;
    let mut editor = repo
        .edit_tree(ObjectId::empty_tree(repo.object_hash()))
        .map_err(|err| object_error("start a tree", err))?;
    let mut pathspec = Vec::with_capacity(groups.len());
    for (path, ids) in &groups {
        let path = path.as_bstr();
        ensure_selected(&request.paths, path)?;
        let restored = match target {
            Target::Worktree => worktree_content(ctx, &mut reader, path, ids)?,
            Target::Index => index_content(ctx, &mut reader, path, ids)?,
        };
        if let Some((content, kind)) = restored {
            let blob = repo
                .write_blob(&content)
                .map_err(|err| object_error("write the restored content", err))?
                .detach();
            editor
                .upsert(path, kind, blob)
                .map_err(|err| object_error("build the restored tree", err))?;
        }
        let mut spec = BString::from(LITERAL);
        spec.extend_from_slice(path);
        pathspec.push(spec);
    }
    let tree = editor
        .write()
        .map_err(|err| object_error("write the restored tree", err))?
        .detach();
    plan_paths(
        ctx,
        &PathsRequest {
            source: PathSource::Tree(tree),
            pathspec,
            to_index: target == Target::Index,
            to_worktree: target == Target::Worktree,
        },
    )
}

/// Returns the target of the restore request.
fn target_of(request: &RestoreRequest) -> Result<Target> {
    if request.source.is_some() {
        return Err(unsupported(
            "hunks_source",
            "hunks are taken back against the index or HEAD; remove source, or restore whole files from the revision",
        ));
    }
    match (request.staged, request.worktree) {
        (true, false) => Ok(Target::Index),
        (false, true) => Ok(Target::Worktree),
        _ => Err(unsupported(
            "hunks_both",
            "hunks restore the working tree or the index, not both; give staged: true worktree: false for staged hunks",
        )),
    }
}

/// Content of the working tree file after the hunks `ids` are taken back,
/// with the kind of the file.
fn worktree_content(
    ctx: &ApplyContext<'_>,
    reader: &mut Reader<'_>,
    path: &BStr,
    ids: &[HunkId],
) -> Result<Option<(Vec<u8>, EntryKind)>> {
    let mode = ctx
        .index()
        .entry_by_path_and_stage(path, Stage::Unconflicted)
        .filter(|entry| !entry.flags.contains(Flags::INTENT_TO_ADD))
        .map(|entry| entry.mode.bits())
        .ok_or_else(|| no_changes(ctx.repo(), path))?;
    let hunks = hunks_for(ctx.repo(), Side::Worktree, path)?;
    if hunks.is_empty() {
        return Err(no_changes(ctx.repo(), path));
    }
    let (current, current_mode) = reader
        .worktree(path, Some(mode))?
        .unwrap_or((Vec::new(), mode));
    let restored = apply_selected(&current, &hunks, ids, Direction::Reverse)?;
    let kind = kind_of(current_mode)
        .or_else(|| kind_of(mode))
        .ok_or_else(|| unsupported_mode(path))?;
    Ok(Some((restored, kind)))
}

/// Content of the index entry after the hunks `ids` are taken back, with
/// its kind; `None` when the entry leaves the index.
fn index_content(
    ctx: &ApplyContext<'_>,
    reader: &mut Reader<'_>,
    path: &BStr,
    ids: &[HunkId],
) -> Result<Option<(Vec<u8>, EntryKind)>> {
    let current = ctx
        .index()
        .entry_by_path_and_stage(path, Stage::Unconflicted)
        .map(|entry| (entry.id, entry.mode.bits()));
    let base = match current {
        Some((id, _)) => reader.blob(id)?,
        None => Vec::new(),
    };
    let restored =
        hunk_select::selected_content(ctx.repo(), path, ids, Mode::Unstage, Base::Tracked(&base))?;
    let head = head_kind(ctx.repo(), path)?;
    if head.is_none() && restored.is_empty() {
        return Ok(None);
    }
    let kind = match current {
        Some((_, mode)) => kind_of(mode).ok_or_else(|| unsupported_mode(path))?,
        None => head.unwrap_or(EntryKind::Blob),
    };
    Ok(Some((restored, kind)))
}

/// Kind of the entry of `path` in the tree of `HEAD`; `None` on an unborn
/// branch or when `HEAD` lacks the path.
fn head_kind(repo: &gix::Repository, path: &BStr) -> Result<Option<EntryKind>> {
    let Ok(head) = repo.head_id() else {
        return Ok(None);
    };
    let tree = repo
        .find_commit(head.detach())
        .map_err(|err| object_error("read HEAD", err))?
        .tree()
        .map_err(|err| object_error("read the tree of HEAD", err))?;
    let relative =
        gix::path::from_bstr(path).map_err(|err| object_error("convert the path", err))?;
    Ok(tree
        .lookup_entry_by_path(relative)
        .map_err(|err| object_error("read the tree of HEAD", err))?
        .map(|entry| entry.mode().kind())
        .filter(|kind| *kind != EntryKind::Tree))
}

/// Returns the kind of the entry of the mode.
fn kind_of(mode: u32) -> Option<EntryKind> {
    match mode {
        MODE_FILE => Some(EntryKind::Blob),
        MODE_EXECUTABLE => Some(EntryKind::BlobExecutable),
        MODE_LINK => Some(EntryKind::Link),
        _ => None,
    }
}

/// Checks that `path` lies at or below one of `paths`, compared literally.
fn ensure_selected(paths: &[BString], path: &BStr) -> Result<()> {
    let selected = paths.is_empty()
        || paths.iter().any(|spec| {
            let spec = spec.trim_end_with(|c| c == '/');
            spec.is_empty()
                || spec == b"."
                || spec == b":/"
                || spec == path.as_bytes()
                || (path.starts_with(spec) && path.get(spec.len()) == Some(&b'/'))
        });
    if selected {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::Arg,
        format!("the hunks of {path} are outside paths; add {path} to paths"),
    )
    .with_problem("hunk_outside_paths")
    .with_found(path.to_string()))
}

/// `E_NOT_FOUND` for a file without unstaged changes; the next step lists the
/// hunks of the file by its absolute path, in the repository named by its root.
fn no_changes(repo: &gix::Repository, path: &BStr) -> Error {
    hunk_error(
        HunkProblem::NotFound,
        format!("{path} has no unstaged changes; list the hunks again"),
    )
    .with_found(path.to_str_lossy().into_owned())
    .with_next_step(format!(
        "git.stage {} action: list paths: [{}]",
        nurt_git::branch::quoted_repo(repo),
        nurt_git::branch::quoted_path(repo, path)
    ))
}

/// Builds the error for the unsupported operation.
fn unsupported(problem: &str, message: &str) -> Error {
    Error::new(ErrorCode::GitUnsupported, message.to_owned()).with_problem(problem)
}

/// Builds the error for the unsupported mode of the path.
fn unsupported_mode(path: &BStr) -> Error {
    Error::new(
        ErrorCode::GitUnsupported,
        format!("{path} is a submodule; restore it as a whole path without hunks"),
    )
    .with_problem("hunks_submodule")
    .with_found(path.to_string())
}

/// Builds the error for the failed object access.
fn object_error(what: &str, err: impl std::fmt::Display) -> Error {
    Error::new(ErrorCode::Io, format!("cannot {what}: {err}"))
}

#[cfg(test)]
#[path = "tests/hunks.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
