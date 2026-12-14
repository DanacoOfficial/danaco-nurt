// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::repo::reftable_view
// Responsibility:   Opening of a repository with the reftable storage through its shadow directory.
// Dependencies:     crate::reftable
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Opening of a repository with the reftable storage.
//!
//! The repository library reads references from files only. A repository with
//! `extensions.refStorage = reftable` is therefore opened again through its
//! shadow (see [`crate::reftable::shadow`]), a directory that the library
//! reads as a repository with files storage and whose changes of references
//! are written back to the tables when the shadow is dropped.

use nurt_contracts::error::Error;

use super::error::{self, DEFAULT_COMMAND};
use super::{config, open_options};
use crate::reftable::shadow::Shadow;

/// Whether the configuration of `repo` selects the reftable storage.
fn uses_reftable(repo: &gix::Repository) -> bool {
    repo.config_snapshot()
        .string("extensions.refStorage")
        .is_some_and(|value| value.to_string().eq_ignore_ascii_case("reftable"))
}

/// A repository with the reftable storage is opened again through its shadow;
/// any other repository is returned as it is.
///
/// # Errors
///
/// `E_GIT_UNSUPPORTED` for a linked working tree of such a repository;
/// `E_IO` or `E_FORMAT` when the tables cannot be read; `E_GIT_NOT_REPOSITORY`
/// when the shadow cannot be opened.
pub(super) fn through_shadow(
    repo: gix::Repository,
) -> Result<(gix::Repository, Option<Shadow>), Error> {
    if !uses_reftable(&repo) {
        return Ok((repo, None));
    }
    if repo.git_dir() != repo.common_dir() {
        return Err(error::unsupported(
            "extensions.refStorage=reftable",
            "a linked working tree of a repository with the reftable storage is not implemented",
        ));
    }
    let shadow = Shadow::create(repo.git_dir())?;
    let mut overrides: Vec<String> = config::OPEN_OVERRIDES
        .iter()
        .map(|value| (*value).to_owned())
        .collect();
    if let Some(work_dir) = repo.workdir() {
        overrides.push(format!("core.worktree={}", work_dir.display()));
    }
    let options = open_options().config_overrides(overrides);
    let opened = gix::open_opts(shadow.dir(), options)
        .map_err(|_| error::not_repository(repo.git_dir(), &[], DEFAULT_COMMAND))?;
    Ok((opened, Some(shadow)))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
