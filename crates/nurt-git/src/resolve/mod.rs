// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::resolve
// Responsibility:   `git.resolve`: lists the conflicts of a stopped merge or rebase and resolves them by hunk or by side.
// Dependencies:     bstr, command, gix, markers, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `git.resolve`: lists the conflicts of a stopped merge or rebase and
//! resolves them by hunk or by side.
//!
//! [`list`] reads the paths with conflict stages in the index and, for a text
//! file with conflict markers, its conflicting hunks with the content of each
//! side. [`plan`] computes the resolution of one path: the new content of its
//! working tree file and, when no hunk is left, the index in which the conflict
//! stages are replaced by one entry (`crate::stage::plan_resolved`).
//! [`ResolvePlan::apply`] writes the file and the index through one mutation
//! transaction.
//!
//! A text file with markers is resolved hunk by hunk: `take` applies a side to
//! every hunk and `hunks` or [`Choice::Content`] override single hunks; the
//! lines outside the hunks stay as the merge left them. A file without
//! markers (binary content, a path added or deleted on one side) is resolved
//! as a whole: the blob of the chosen side replaces the file, or the file is
//! removed when that side has none.

mod command;
mod markers;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::PathBuf;

use bstr::{BStr, BString, ByteSlice};
use gix::hash::ObjectId;
use gix::index::entry::Stage;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{
    GitConflict, GitConflictHunk, GitConflictKind, GitEffect, GitInProgress,
};
use nurt_contracts::value::Bytes;

pub use command::GitResolveCommand;
pub use markers::{Choice, Side};

use crate::branch::{quoted_path, quoted_repo};
use crate::repo::GitRepo;
use crate::stage::{FileEdit, Resolved, StagedPath, plan_resolved};

/// Name of the command in the catalog.
pub const COMMAND: &str = "git.resolve";

/// Mode of a submodule entry.
const MODE_GITLINK: u32 = 0o160_000;

/// Mode of a regular file.
const MODE_FILE: u32 = 0o100_644;

/// Object and mode of one conflict stage of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StageEntry {
    id: ObjectId,
    mode: u32,
}

/// A path with conflict stages in the index.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Unmerged {
    path: BString,
    base: Option<StageEntry>,
    ours: Option<StageEntry>,
    theirs: Option<StageEntry>,
}

impl Unmerged {
    /// Returns the stage entries of the unmerged path.
    fn entries(&self) -> impl Iterator<Item = StageEntry> {
        [self.base, self.ours, self.theirs].into_iter().flatten()
    }

    /// Returns the mode of the entry to use for the resolved path.
    fn entry_mode(&self) -> u32 {
        self.ours
            .or(self.theirs)
            .or(self.base)
            .map_or(MODE_FILE, |entry| entry.mode)
    }
}

/// The paths with conflict stages, in index order.
fn unmerged(state: &gix::index::State) -> Vec<Unmerged> {
    let mut found: Vec<Unmerged> = Vec::new();
    for entry in state.entries() {
        let stage = entry.stage();
        if stage == Stage::Unconflicted {
            continue;
        }
        let path = entry.path(state);
        if found.last().is_none_or(|last| last.path != path) {
            found.push(Unmerged {
                path: path.to_owned(),
                base: None,
                ours: None,
                theirs: None,
            });
        }
        let stage_entry = StageEntry {
            id: entry.id,
            mode: entry.mode.bits(),
        };
        if let Some(last) = found.last_mut() {
            match stage {
                Stage::Base => last.base = Some(stage_entry),
                Stage::Ours => last.ours = Some(stage_entry),
                _ => last.theirs = Some(stage_entry),
            }
        }
    }
    found
}

/// Returns whether the data is binary.
fn is_binary(data: &[u8]) -> bool {
    data.iter().take(8000).any(|byte| *byte == 0)
}

/// Returns the kind of the conflict of the unmerged path.
fn kind_of(item: &Unmerged, worktree: Option<&[u8]>) -> GitConflictKind {
    if item.entries().any(|entry| entry.mode == MODE_GITLINK) {
        return GitConflictKind::Submodule;
    }
    match (
        item.base.is_some(),
        item.ours.is_some(),
        item.theirs.is_some(),
    ) {
        (true, true, true) | (false, true, true) if worktree.is_some_and(is_binary) => {
            GitConflictKind::Binary
        }
        (true, true, true) => GitConflictKind::BothModified,
        (false, true, true) => GitConflictKind::BothAdded,
        (true, false, false) => GitConflictKind::BothDeleted,
        (false, true, false) => GitConflictKind::AddedByUs,
        (true, true, false) => GitConflictKind::DeletedByThem,
        (false, false, true) => GitConflictKind::AddedByThem,
        (true, false, true) => GitConflictKind::DeletedByUs,
        (false, false, false) => GitConflictKind::BothModified,
    }
}

/// Returns the path of the file of the working tree when it exists.
fn worktree_file(repo: &GitRepo, path: &BStr) -> Result<Option<PathBuf>> {
    let Some(workdir) = repo.workdir() else {
        return Ok(None);
    };
    let relative = gix::path::from_bstr(path).map_err(|_| invalid_path(path))?;
    Ok(Some(workdir.join(relative)))
}

/// Reads the file and returns its content when it exists.
fn read_file(full: &std::path::Path) -> Result<Option<Vec<u8>>> {
    match std::fs::symlink_metadata(full) {
        Ok(metadata) if metadata.is_file() => std::fs::read(full).map(Some).map_err(|error| {
            Error::new(
                ErrorCode::Io,
                format!("cannot read {}: {error}", full.display()),
            )
        }),
        _ => Ok(None),
    }
}

/// Builds the hunk record of the conflict.
fn hunk_record(conflict: &markers::Conflict) -> GitConflictHunk {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    GitConflictHunk {
        number: conflict.number,
        start: conflict.start,
        end: conflict.end,
        ours: text(&conflict.ours),
        theirs: text(&conflict.theirs),
        base: conflict.base.as_deref().map(text),
    }
}

/// Builds the conflict record of the unmerged path.
fn conflict_record(
    item: &Unmerged,
    kind: GitConflictKind,
    hunks: Option<Vec<GitConflictHunk>>,
) -> GitConflict {
    let id = |entry: Option<StageEntry>| entry.map(|entry| entry.id.to_hex().to_string());
    GitConflict {
        path: item.path.to_str_lossy().into_owned(),
        raw_path: item
            .path
            .to_str()
            .is_err()
            .then(|| Bytes::new(item.path.to_vec())),
        kind,
        markers: hunks.is_some(),
        base: id(item.base),
        ours: id(item.ours),
        theirs: id(item.theirs),
        hunks,
    }
}

/// The conflicts of the repository, one record per path with conflict
/// stages, in index order.
///
/// With `hunks` a text file with conflict markers carries its conflicting
/// hunks; `only` limits the list to one path (relative to the root of the
/// working tree).
///
/// # Errors
///
/// `E_IO` when the index or a working tree file cannot be read.
pub fn list(repo: &GitRepo, only: Option<&BStr>, hunks: bool) -> Result<Vec<GitConflict>> {
    let index = repo.read_index()?;
    let mut out = Vec::new();
    for item in unmerged(&index.state) {
        if only.is_some_and(|path| path != item.path) {
            continue;
        }
        let data = match worktree_file(repo, item.path.as_bstr())? {
            Some(full) if hunks => read_file(&full)?,
            _ => None,
        };
        let kind = kind_of(&item, data.as_deref());
        let listed = match data.as_deref() {
            Some(bytes) if hunks && !is_binary(bytes) => markers::parse(bytes)
                .ok()
                .filter(|conflicts| !conflicts.is_empty())
                .map(|conflicts| conflicts.iter().map(hunk_record).collect()),
            _ => None,
        };
        out.push(conflict_record(&item, kind, listed));
    }
    Ok(out)
}

/// What to do with one conflicted file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveRequest {
    /// Path relative to the root of the working tree.
    pub path: BString,
    /// Side to keep in every hunk, or in the whole file without markers.
    pub take: Option<Side>,
    /// Choices for single hunks by number; they override `take`.
    pub choices: BTreeMap<u64, Choice>,
}

/// Resolution of one conflicted file, planned and not yet applied.
#[derive(Debug)]
pub struct ResolvePlan {
    stage: crate::stage::StagePlan,
    resolved: Vec<(BString, Resolved)>,
    files: Vec<FileEdit>,
    path: BString,
    hunks_resolved: u64,
    hunks_left: u64,
    other_files: u64,
}

impl ResolvePlan {
    /// Path of the file, relative to the root of the working tree.
    #[must_use]
    pub fn path(&self) -> &BStr {
        self.path.as_bstr()
    }

    /// Hunks of the file replaced by this resolution; zero for a file
    /// resolved as a whole.
    #[must_use]
    pub fn hunks_resolved(&self) -> u64 {
        self.hunks_resolved
    }

    /// Hunks of the file that keep their markers after the resolution.
    #[must_use]
    pub fn hunks_left(&self) -> u64 {
        self.hunks_left
    }

    /// The file leaves the conflict state: its stages are replaced.
    #[must_use]
    pub fn resolves_file(&self) -> bool {
        self.hunks_left == 0
    }

    /// Paths other than this one that still have conflict stages.
    #[must_use]
    pub fn other_files(&self) -> u64 {
        self.other_files
    }

    /// Paths with conflict stages after the resolution.
    #[must_use]
    pub fn files_left(&self) -> u64 {
        self.other_files + u64::from(!self.resolves_file())
    }

    /// Whether the working tree file is removed.
    #[must_use]
    pub fn removes_file(&self) -> bool {
        self.files
            .iter()
            .any(|file| matches!(file, FileEdit::Remove { .. }))
    }

    /// Writes the working tree file and, when the file is resolved, the index
    /// through the transaction `tx`.
    ///
    /// # Errors
    ///
    /// `E_IO`, `E_GIT_LOCKED` and `E_STALE` as [`crate::stage::StagePlan`]
    /// reports them, and the errors of the transaction.
    pub fn apply(self, repo: &GitRepo, tx: &mut dyn MutationTx) -> Result<Vec<StagedPath>> {
        self.stage.apply_with_files(repo, tx, &self.files)
    }
}

/// Writes the working tree files of all `plans` and one index in which all
/// their resolved paths are staged. The transaction receives every target
/// in one declaration before the first change, and one undo restores them.
///
/// # Errors
///
/// Returns `E_IO`, `E_GIT_LOCKED` and `E_STALE` as the stage plan reports
/// them, and the errors of the transaction.
pub fn apply_all(
    plans: Vec<ResolvePlan>,
    repo: &GitRepo,
    tx: &mut dyn MutationTx,
) -> Result<Vec<StagedPath>> {
    let mut resolved = Vec::new();
    let mut files = Vec::new();
    for plan in plans {
        resolved.extend(plan.resolved);
        files.extend(plan.files);
    }
    plan_resolved(repo, &resolved)?.apply_with_files(repo, tx, &files)
}

/// Plans the resolution of `request`.
///
/// # Errors
///
/// * `E_NOT_FOUND` with problem `not_conflicted` for a path without conflict
///   stages;
/// * `E_MISSING_PARAM` with problem `nothing_selected` when neither a side
///   nor a hunk is chosen;
/// * `E_INVALID_VALUE` with problem `unknown_hunk` for a hunk number the file
///   does not have, `base_unavailable` for the base of a hunk whose markers
///   carry none, and `no_hunks` for hunks of a file without markers;
/// * `E_GIT_UNSUPPORTED` with problem `malformed_markers`, `both_unsupported`
///   or `unsupported_conflict` for a file the command cannot resolve;
/// * `E_IO` when the index, an object or the file cannot be read.
pub fn plan(repo: &GitRepo, request: &ResolveRequest) -> Result<ResolvePlan> {
    let index = repo.read_index()?;
    let items = unmerged(&index.state);
    let Some(item) = items.iter().find(|item| item.path == request.path) else {
        return Err(not_conflicted(repo, request.path.as_bstr(), items.len()));
    };
    let other_files = items.len() as u64 - 1;
    let Some(full) = worktree_file(repo, request.path.as_bstr())? else {
        return Err(Error::new(
            ErrorCode::GitUnsupported,
            "a bare repository has no working tree to resolve conflicts in; run the command in a working tree",
        )
        .with_problem("bare"));
    };
    if item.entries().any(|entry| entry.mode == MODE_GITLINK) || full.is_dir() {
        return Err(unsupported(
            repo,
            request.path.as_bstr(),
            "a submodule or a directory",
        ));
    }
    let data = read_file(&full)?;
    let conflicts = match data.as_deref() {
        Some(bytes) if !is_binary(bytes) => markers::parse(bytes)
            .map_err(|failure| marker_error(repo, request.path.as_bstr(), failure))?,
        _ => Vec::new(),
    };
    if conflicts.is_empty() {
        whole_file(repo, request, item, &full, other_files)
    } else {
        by_hunk(
            repo,
            request,
            item,
            &full,
            data.unwrap_or_default(),
            &conflicts,
            other_files,
        )
    }
}

/// Resolves the unmerged path hunk by hunk.
fn by_hunk(
    repo: &GitRepo,
    request: &ResolveRequest,
    item: &Unmerged,
    full: &std::path::Path,
    data: Vec<u8>,
    conflicts: &[markers::Conflict],
    other_files: u64,
) -> Result<ResolvePlan> {
    let mut choices: BTreeMap<u64, Choice> = BTreeMap::new();
    if let Some(side) = request.take {
        for conflict in conflicts {
            choices.insert(conflict.number, Choice::Side(side));
        }
    }
    choices.extend(request.choices.clone());
    if choices.is_empty() {
        return Err(nothing_selected(repo, request.path.as_bstr()));
    }
    let merged = markers::apply(&data, conflicts, &choices)
        .map_err(|failure| marker_error(repo, request.path.as_bstr(), failure))?;
    let hunks_left = markers::parse(&merged)
        .map_err(|failure| marker_error(repo, request.path.as_bstr(), failure))?
        .len() as u64;
    let hunks_resolved = conflicts.len() as u64 - hunks_left.min(conflicts.len() as u64);
    let items = if hunks_left == 0 {
        vec![(
            request.path.clone(),
            Resolved::Content {
                data: merged.clone(),
                mode: item.entry_mode(),
            },
        )]
    } else {
        Vec::new()
    };
    Ok(ResolvePlan {
        stage: plan_resolved(repo, &items)?,
        resolved: items,
        files: vec![FileEdit::Write {
            path: full.to_path_buf(),
            bytes: merged,
        }],
        path: request.path.clone(),
        hunks_resolved,
        hunks_left,
        other_files,
    })
}

/// Resolves the unmerged path as a whole file.
fn whole_file(
    repo: &GitRepo,
    request: &ResolveRequest,
    item: &Unmerged,
    full: &std::path::Path,
    other_files: u64,
) -> Result<ResolvePlan> {
    if !request.choices.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!(
                "{} has no conflict markers, so hunks cannot be chosen; choose a side for the whole file with `take`",
                request.path
            ),
        )
        .with_problem("no_hunks")
        .with_next_step(resolve_call(repo, request.path.as_bstr(), "take: ours")));
    }
    let Some(side) = request.take else {
        return Err(
            nothing_selected(repo, request.path.as_bstr()).with_next_step(format!(
                "git.stage {} action: add paths: [{}] when the file was resolved by hand, or {}",
                quoted_repo(repo.gix()),
                quoted_path(repo.gix(), request.path.as_bstr()),
                resolve_call(repo, request.path.as_bstr(), "take: ours")
            )),
        );
    };
    let entry = match side {
        Side::Ours => item.ours,
        Side::Theirs => item.theirs,
        Side::Base => item.base,
        Side::Both => {
            return Err(Error::new(
                ErrorCode::GitUnsupported,
                format!(
                    "{} has no conflict markers, so `both` has no meaning; choose `ours`, `theirs` or `base`",
                    request.path
                ),
            )
            .with_problem("both_unsupported")
            .with_next_step(resolve_call(repo, request.path.as_bstr(), "take: theirs")));
        }
    };
    let (resolved, edit) = match entry {
        Some(stage) => {
            let blob = repo
                .gix()
                .find_object(stage.id)
                .map_err(|error| {
                    Error::new(
                        ErrorCode::Io,
                        format!("cannot read the repository: {error}"),
                    )
                })?
                .detach()
                .data;
            (
                Resolved::Content {
                    data: blob.clone(),
                    mode: stage.mode,
                },
                Some(FileEdit::Write {
                    path: full.to_path_buf(),
                    bytes: blob,
                }),
            )
        }
        None => (
            Resolved::Removed,
            std::fs::symlink_metadata(full)
                .is_ok()
                .then(|| FileEdit::Remove {
                    path: full.to_path_buf(),
                }),
        ),
    };
    let items = vec![(request.path.clone(), resolved)];
    Ok(ResolvePlan {
        stage: plan_resolved(repo, &items)?,
        resolved: items,
        files: edit.into_iter().collect(),
        path: request.path.clone(),
        hunks_resolved: 0,
        hunks_left: 0,
        other_files,
    })
}

/// The operation a conflicted index belongs to.
#[must_use]
pub fn in_progress(repo: &GitRepo) -> GitInProgress {
    let dir = repo.git_dir();
    if dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists() {
        GitInProgress::Rebase
    } else if dir.join("MERGE_HEAD").exists() {
        GitInProgress::Merge
    } else if dir.join("CHERRY_PICK_HEAD").exists() {
        GitInProgress::CherryPick
    } else if dir.join("REVERT_HEAD").exists() {
        GitInProgress::Revert
    } else {
        GitInProgress::None
    }
}

/// The command that continues the work when `left` paths still have
/// conflicts.
#[must_use]
pub fn next_step(repo: &GitRepo, left: u64) -> String {
    let quoted = quoted_repo(repo.gix());
    if left > 0 {
        return format!("git.resolve {quoted} action: list");
    }
    match in_progress(repo) {
        GitInProgress::Merge => format!("git.merge {quoted} action: continue"),
        GitInProgress::Rebase => format!("git.rebase {quoted} action: continue"),
        GitInProgress::CherryPick | GitInProgress::Revert => {
            format!("git.commit {quoted} message: \"<message>\"")
        }
        _ => format!("git.status {quoted}"),
    }
}

/// Adds the state after a resolution to the `effect` record: the paths that
/// still have conflicts, their number, the operation in progress and the
/// command that continues the work.
///
/// # Errors
///
/// `E_IO` when the index cannot be read.
pub fn describe_left(repo: &GitRepo, effect: &mut GitEffect) -> Result<()> {
    let left = list(repo, None, false)?;
    let count = left.len() as u64;
    effect.in_progress = Some(in_progress(repo));
    effect.conflicts = Some(left);
    effect.conflicts_left = Some(count);
    effect.next_step = Some(next_step(repo, count));
    Ok(())
}

/// Returns the text of the resolve call for the path and the choice.
fn resolve_call(repo: &GitRepo, path: &BStr, choice: &str) -> String {
    format!(
        "git.resolve {} action: resolve path: {} {choice}",
        quoted_repo(repo.gix()),
        quoted_path(repo.gix(), path)
    )
}

/// Builds the error that reports an invalid path.
fn invalid_path(path: &BStr) -> Error {
    Error::new(
        ErrorCode::Arg,
        format!("{path} is not a path inside the working tree; use a path of a file inside it, written as an absolute path"),
    )
    .with_problem("invalid_path")
    .with_found(path.to_str_lossy().into_owned())
}

/// Builds the error that reports that the path is not conflicted.
fn not_conflicted(repo: &GitRepo, path: &BStr, left: usize) -> Error {
    let note = if left == 0 {
        "the repository has no conflicts".to_owned()
    } else {
        format!("{left} other path(s) have conflicts")
    };
    Error::new(
        ErrorCode::NotFound,
        format!("{path} has no conflict stages in the index; {note}"),
    )
    .with_problem("not_conflicted")
    .with_found(path.to_str_lossy().into_owned())
    .with_next_step(format!(
        "git.resolve {} action: list",
        quoted_repo(repo.gix())
    ))
}

/// Builds the error that reports that no choice was selected for the path.
fn nothing_selected(repo: &GitRepo, path: &BStr) -> Error {
    Error::new(
        ErrorCode::MissingParam,
        format!(
            "nothing to resolve in {path}; choose a side with `take` or hunks with `hunks`, or give `hunk` and `content`"
        ),
    )
    .with_problem("nothing_selected")
    .with_next_step(format!("git.resolve {} action: list", quoted_repo(repo.gix())))
}

/// Builds the error that reports that the path cannot be resolved because of the given reason.
fn unsupported(repo: &GitRepo, path: &BStr, what: &str) -> Error {
    Error::new(
        ErrorCode::GitUnsupported,
        format!("{path} is {what}, which `git.resolve` does not resolve; resolve it by hand and stage it"),
    )
    .with_problem("unsupported_conflict")
    .with_found(path.to_str_lossy().into_owned())
    .with_next_step(format!(
        "git.stage {} action: add paths: [{}]",
        quoted_repo(repo.gix()),
        quoted_path(repo.gix(), path)
    ))
}

/// Builds the error that reports a failure to process the conflict markers of the path.
fn marker_error(repo: &GitRepo, path: &BStr, failure: markers::MarkerError) -> Error {
    use markers::MarkerError;
    let list = format!("git.resolve {} action: list", quoted_repo(repo.gix()));
    match failure {
        MarkerError::Nested(line) => Error::new(
            ErrorCode::GitUnsupported,
            format!(
                "the conflict markers of {path} are nested at line {line}; edit the file so that every hunk is closed, then stage it"
            ),
        )
        .with_problem("malformed_markers")
        .with_next_step(format!(
            "git.stage {} action: add paths: [{}]",
            quoted_repo(repo.gix()),
            quoted_path(repo.gix(), path)
        )),
        MarkerError::Unterminated(line) => Error::new(
            ErrorCode::GitUnsupported,
            format!(
                "the hunk opened at line {line} of {path} is never closed; edit the file so that every hunk is closed, then stage it"
            ),
        )
        .with_problem("malformed_markers")
        .with_next_step(format!(
            "git.stage {} action: add paths: [{}]",
            quoted_repo(repo.gix()),
            quoted_path(repo.gix(), path)
        )),
        MarkerError::UnknownHunk(number) => Error::new(
            ErrorCode::InvalidValue,
            format!("{path} has no conflict hunk {number}; list the hunks of the file"),
        )
        .with_problem("unknown_hunk")
        .with_found(number.to_string())
        .with_next_step(list),
        MarkerError::NoBase(number) => Error::new(
            ErrorCode::InvalidValue,
            format!(
                "hunk {number} of {path} carries no base; the base is present when the markers use the `diff3` style (`merge.conflictStyle`), choose `ours`, `theirs` or `both`"
            ),
        )
        .with_problem("base_unavailable")
        .with_found(number.to_string())
        .with_next_step(resolve_call(repo, path, "take: ours")),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
