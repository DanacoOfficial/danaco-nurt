// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-ops::hint
// Responsibility:   Ready programs of refusals that name a branch of the repository instead of a placeholder.
// Dependencies:     gix
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Ready programs of refusals that name a branch of the repository.
//!
//! The `fix` of a refusal is a program that runs as it stands, so it names a
//! branch that exists. The branch is another local branch than the current
//! one (`main`, `master` and `trunk` first); a repository with no other
//! branch gets the program that lists its branches.

use crate::state::quote;

/// Names that a hint prefers among the branches, in this order.
const PREFERRED: [&str; 3] = ["main", "master", "trunk"];

/// Name of a local branch other than the current one, or `None` when the
/// repository has none: `main`, `master` or `trunk` when it exists, else the
/// first name in alphabetical order.
pub(crate) fn other_branch(repo: &gix::Repository) -> Option<String> {
    let current = repo
        .head_name()
        .ok()
        .flatten()
        .map(|name| name.shorten().to_string());
    let references = repo.references().ok()?;
    let mut names: Vec<String> = references
        .local_branches()
        .ok()?
        .flatten()
        .map(|reference| reference.name().shorten().to_string())
        .filter(|name| current.as_deref() != Some(name.as_str()))
        .collect();
    names.sort();
    PREFERRED
        .iter()
        .find_map(|wanted| names.iter().find(|name| name == wanted).cloned())
        .or_else(|| names.into_iter().next())
}

/// Program that starts a merge of `branch` in the repository `label`; the
/// program that lists the branches when there is none.
pub(crate) fn merge_program(label: &str, branch: Option<&str>) -> String {
    match branch {
        Some(name) => format!("git.merge {} branch: {}", quote(label), quote(name)),
        None => format!("git.branch {}", quote(label)),
    }
}

/// Program that starts a rebase onto `branch` in the repository `label`; the
/// program that lists the branches when there is none.
pub(crate) fn rebase_program(label: &str, branch: Option<&str>) -> String {
    match branch {
        Some(name) => format!("git.rebase {} onto: {}", quote(label), quote(name)),
        None => format!("git.branch {}", quote(label)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The programs name the branch given, and list the branches when none is given.
    #[test]
    fn programs_name_the_branch_or_list_the_branches() {
        assert_eq!(
            merge_program("/r", Some("main")),
            "git.merge \"/r\" branch: \"main\""
        );
        assert_eq!(
            rebase_program("/r", Some("dev")),
            "git.rebase \"/r\" onto: \"dev\""
        );
        assert_eq!(merge_program("/r", None), "git.branch \"/r\"");
        assert_eq!(rebase_program("/r", None), "git.branch \"/r\"");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
