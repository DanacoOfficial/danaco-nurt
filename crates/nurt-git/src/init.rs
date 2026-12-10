// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::init
// Responsibility:   The `git.init` command.
// Dependencies:     gix, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `git.init` command.
//!
//! A new directory is one transaction target of kind `CreateTree`: the
//! repository is written into it directly and undo removes the tree as a
//! whole. In an existing directory without a repository only `.git` is the
//! target, so undo removes the repository and leaves the files of the
//! directory. A directory that holds a repository is refused, where `git
//! init` would reinitialize it.
//!
//! The initial branch is the requested one, else `init.defaultBranch` of the
//! system and global configuration, else `master`, as `git init` names it.

mod stage;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::{Expect, Mutation, MutationTx, TargetAction, TargetPath, TargetSpec};
use nurt_contracts::stage::ExecCtx;

use crate::fetch::{abs_path, error_io};
use crate::repo::error::quote_path;

pub use stage::GitInitCommand;

/// Name of the command in the catalog.
pub const COMMAND: &str = "git.init";

/// Name of the initial branch when nothing else names it.
pub const FALLBACK_BRANCH: &str = "master";

/// Permission bits of a new directory, before the umask.
const DIR_MODE: u32 = 0o777;

/// Where to create a repository and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitRequest {
    /// Directory of the repository; for a bare one it must not exist.
    pub path: PathBuf,
    /// Name of the branch `HEAD` points to; `None` takes `init.defaultBranch`.
    pub initial_branch: Option<String>,
    /// Create a repository without a working tree.
    pub bare: bool,
}

impl InitRequest {
    /// Repository with a working tree in `path`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_git::init::InitRequest;
    ///
    /// let request = InitRequest::new("/work/app");
    /// assert!(!request.bare);
    /// assert_eq!(request.initial_branch, None);
    /// ```
    /// The example shows the use of `new`.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            initial_branch: None,
            bare: false,
        }
    }
}

/// Result of an initialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitOutcome {
    /// Directory of the repository (`.git` of a repository with a working
    /// tree).
    pub git_dir: PathBuf,
    /// Path that undo removes: the new directory, or `.git` in an existing one.
    pub created: PathBuf,
    /// Branch `HEAD` points to.
    pub branch: String,
}

/// What the destination is before the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Site {
    /// The directory does not exist and is created with the repository.
    New,
    /// The directory exists and has no repository.
    Existing,
}

/// Checked request: the kind of the destination and the initial branch.
#[derive(Debug, Clone)]
struct Checked {
    site: Site,
    branch: String,
}

/// Creates the repository `request.path`.
///
/// # Errors
///
/// * `E_EXISTS` with problem `already_repository` when the directory holds a
///   repository, `destination_exists` when a bare repository is requested in
///   an existing path, and `destination_not_directory` when the path is not
///   a directory;
/// * `E_NOT_FOUND` with problem `parent_missing` when the parent of a new
///   directory does not exist;
/// * `E_INVALID_VALUE` with problem `invalid_branch_name` when the initial
///   branch is not a valid branch name.
pub fn init(request: &InitRequest, tx: &mut dyn MutationTx, ctx: &ExecCtx) -> Result<InitOutcome> {
    let checked = check(request, ctx)?;
    let created = created_path(request, checked.site);
    let preserved = tx.preserve(&[TargetSpec {
        path: TargetPath::Fs(abs_path(&created)?),
        action: TargetAction::CreateTree,
        expect: Expect::Absent,
        size_hint: None,
    }])?;
    let index = preserved.first().map(|item| item.index).ok_or_else(|| {
        Error::new(
            ErrorCode::Internal,
            "the transaction did not declare the new directory",
        )
    })?;
    tx.apply(index, Mutation::CreateDir { mode: DIR_MODE })?;
    let git_dir = populate(request, checked.site, &checked.branch)?;
    Ok(InitOutcome {
        git_dir,
        created,
        branch: checked.branch,
    })
}

/// Checks the destination and names the initial branch, without a change.
fn check(request: &InitRequest, ctx: &ExecCtx) -> Result<Checked> {
    let site = check_destination(request)?;
    let branch = initial_branch(request, ctx)?;
    Ok(Checked { site, branch })
}

/// Path that the transaction declares as created.
fn created_path(request: &InitRequest, site: Site) -> PathBuf {
    match site {
        Site::New => request.path.clone(),
        Site::Existing => request.path.join(".git"),
    }
}

/// Kind of the destination, or the error that refuses it.
fn check_destination(request: &InitRequest) -> Result<Site> {
    let path = &request.path;
    match std::fs::symlink_metadata(path) {
        Ok(_) => existing_site(request),
        Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => {
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty());
            match parent {
                Some(parent) if parent.is_dir() => Ok(Site::New),
                _ => Err(Error::new(
                    ErrorCode::NotFound,
                    format!(
                        "the parent directory of {} does not exist; create it first",
                        quote_path(path)
                    ),
                )
                .with_problem("parent_missing")
                .with_found(path.display().to_string())),
            }
        }
        Err(failure) => Err(error_io(path, &failure.to_string())),
    }
}

/// Site of a destination that exists.
fn existing_site(request: &InitRequest) -> Result<Site> {
    let path = &request.path;
    if !path.is_dir() {
        return Err(Error::new(
            ErrorCode::Exists,
            format!("{} exists and is not a directory", quote_path(path)),
        )
        .with_problem("destination_not_directory")
        .with_found(path.display().to_string()));
    }
    if holds_repository(path) {
        return Err(Error::new(
            ErrorCode::Exists,
            format!(
                "{} already holds a repository; `git.init` does not reinitialize one",
                quote_path(path)
            ),
        )
        .with_problem("already_repository")
        .with_found(path.display().to_string()));
    }
    if request.bare {
        return Err(Error::new(
            ErrorCode::Exists,
            format!(
                "destination {} already exists; a bare repository needs a path that does not exist",
                quote_path(path)
            ),
        )
        .with_problem("destination_exists")
        .with_found(path.display().to_string()));
    }
    Ok(Site::Existing)
}

/// Whether `path` is a repository with a working tree (a `.git` entry of any
/// kind) or a bare one (`HEAD` and `objects`).
fn holds_repository(path: &Path) -> bool {
    std::fs::symlink_metadata(path.join(".git")).is_ok()
        || (path.join("HEAD").is_file() && path.join("objects").is_dir())
}

/// Name of the initial branch of the request.
fn initial_branch(request: &InitRequest, ctx: &ExecCtx) -> Result<String> {
    let name = match &request.initial_branch {
        Some(name) => name.clone(),
        None => configured_branch(ctx, &request.path).unwrap_or_else(|| FALLBACK_BRANCH.to_owned()),
    };
    verify_branch(&name)?;
    Ok(name)
}

/// `init.defaultBranch` of the system and global configuration.
fn configured_branch(ctx: &ExecCtx, path: &Path) -> Option<String> {
    let env = crate::repo::env::GitEnv::from_host(ctx.host());
    let config = crate::repo::config::load_outer_layers(&env, path, None).ok()?;
    config
        .string("init.defaultBranch")
        .map(|value| value.to_string())
        .filter(|name| !name.is_empty())
}

/// Fails when `name` is not a valid name for a branch.
fn verify_branch(name: &str) -> Result<()> {
    let full = format!("refs/heads/{name}");
    let valid = name != "HEAD"
        && !name.starts_with('-')
        && gix::refs::FullName::try_from(full.as_str()).is_ok();
    if valid {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::InvalidValue,
        format!("`{name}` is not a valid branch name; pass a name such as `main`"),
    )
    .with_problem("invalid_branch_name")
    .with_found(name.to_owned()))
}

/// Writes the repository into the directory the transaction created and
/// returns its Git directory.
fn populate(request: &InitRequest, site: Site, branch: &str) -> Result<PathBuf> {
    let options = gix::create::Options::default();
    let git_dir = match (site, request.bare) {
        (Site::New, true) => {
            create(&request.path, gix::create::Kind::Bare, options)?;
            as_git_writes(&request.path, false)?;
            request.path.clone()
        }
        (Site::New, false) => {
            create(&request.path, gix::create::Kind::WithWorktree, options)?;
            let git_dir = request.path.join(".git");
            as_git_writes(&git_dir, false)?;
            git_dir
        }
        (Site::Existing, _) => {
            // The transaction created `.git`, which `gix` refuses to
            // initialize, so the repository is made in it as a bare one and
            // then turned into one with a working tree.
            let git_dir = request.path.join(".git");
            create(&git_dir, gix::create::Kind::Bare, options)?;
            as_git_writes(&git_dir, true)?;
            git_dir
        }
    };
    let head = git_dir.join("HEAD");
    std::fs::write(&head, format!("ref: refs/heads/{branch}\n"))
        .map_err(|failure| error_io(&head, &failure.to_string()))?;
    Ok(git_dir)
}

/// Creates the repository files in `directory`.
fn create(directory: &Path, kind: gix::create::Kind, options: gix::create::Options) -> Result<()> {
    gix::create::into(directory, kind, options)
        .map(drop)
        .map_err(|failure| error_io(directory, &failure.to_string()))
}

/// Rewrites the `core` section that `gix` wrote as `git init` writes it: the
/// settings with their default value (`ignorecase = false`,
/// `precomposeunicode = false`, and `logallrefupdates = false` of a bare
/// repository) are left out.
///
/// With `worktree` the repository was created as a bare one, because `gix`
/// refuses the `.git` directory that the transaction created, and is turned
/// into one with a working tree: `bare = false` and `logallrefupdates = true`.
fn as_git_writes(git_dir: &Path, worktree: bool) -> Result<()> {
    let path = git_dir.join("config");
    let text = std::fs::read_to_string(&path)
        .map_err(|failure| error_io(&path, &failure.to_string()))?
        .replace("\r\n", "\n");
    let mut converted = String::with_capacity(text.len() + 8);
    let mut found = false;
    for line in text.split_inclusive('\n') {
        match line.trim() {
            "bare = true" if worktree => {
                found = true;
                converted.push_str(&line.replacen("true", "false", 1));
            }
            "logallrefupdates = false" if worktree => {
                converted.push_str(&line.replacen("false", "true", 1));
            }
            "ignorecase = false" | "precomposeunicode = false" | "logallrefupdates = false" => {}
            _ => converted.push_str(line),
        }
    }
    if worktree && !found {
        return Err(Error::new(
            ErrorCode::Internal,
            format!("{} has no `bare` setting to turn off", quote_path(&path)),
        ));
    }
    std::fs::write(&path, converted).map_err(|failure| error_io(&path, &failure.to_string()))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
