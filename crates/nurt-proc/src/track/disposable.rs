// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::disposable
// Responsibility:   Recognition of changed paths whose lost content the report does not announce.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Recognition of changed paths whose lost content the report does not
//! announce.
//!
//! A program rewrites caches on every run: the byte-code below
//! `__pycache__`, the state below `.pytest_cache`. The previous content of
//! such a path is not kept and nobody wants it back, so the report does not
//! mark the change irreversible. Only the explicit list counts: the known
//! caches and the names of `run.preimage_exclude`. A path that a `.gitignore`
//! file lists is not disposable, since such files also hold local
//! configuration, data and secrets (`.env`, `*.db`); its change or removal
//! without a copy is irreversible.

use std::path::Path;

use super::scan::has_name;

/// Names of directories that hold caches that a tool rebuilds, in addition to
/// the names of `run.preimage_exclude`.
const CACHE_NAMES: &[&str] = &[
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".tox",
    ".hypothesis",
];

/// Rules that tell which changed paths are disposable.
#[derive(Debug)]
pub(super) struct Disposable<'a> {
    /// Names of `run.preimage_exclude`.
    names: &'a [String],
}

impl<'a> Disposable<'a> {
    /// Creates the rules for the names of `run.preimage_exclude`.
    pub(super) fn new(names: &'a [String]) -> Self {
        Self { names }
    }

    /// Whether `path` is disposable: a component of its path below `root`
    /// has a name of `run.preimage_exclude` or of a known cache.
    pub(super) fn covers(&self, root: Option<&Path>, path: &Path) -> bool {
        root.and_then(|root| path.strip_prefix(root).ok())
            .is_some_and(|relative| {
                has_name(relative, self.names)
                    || relative.components().any(|component| {
                        CACHE_NAMES
                            .iter()
                            .any(|name| component.as_os_str() == *name)
                    })
            })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Returns the names of the disposable directories.
    fn names() -> Vec<String> {
        vec!["node_modules".to_owned()]
    }

    /// Covers the case: names and caches below the root are disposable.
    #[test]
    fn names_and_caches_below_the_root_are_disposable() {
        let names = names();
        let rules = Disposable::new(&names);
        let root = Path::new("/srv/app");
        assert!(rules.covers(Some(root), Path::new("/srv/app/node_modules/a.js")));
        assert!(rules.covers(Some(root), Path::new("/srv/app/pkg/__pycache__/a.pyc")));
        assert!(rules.covers(Some(root), Path::new("/srv/app/.pytest_cache/v/cache")));
        assert!(!rules.covers(Some(root), Path::new("/srv/app/src/main.rs")));
    }

    /// Covers the case: a name above the root does not count.
    #[test]
    fn a_name_above_the_root_does_not_count() {
        let names = vec!["build".to_owned()];
        let rules = Disposable::new(&names);
        assert!(!rules.covers(
            Some(Path::new("/srv/build/app")),
            Path::new("/srv/build/app/main.rs")
        ));
    }

    /// Covers the case: a path that a gitignore file lists is not disposable.
    #[test]
    fn a_path_listed_by_a_gitignore_file_is_not_disposable() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("out/deep")).unwrap();
        fs::write(repo.join(".gitignore"), "out/\n*.log\n.env\n").unwrap();
        let names = names();
        let rules = Disposable::new(&names);
        assert!(!rules.covers(Some(repo), &repo.join("out/deep/a.bin")));
        assert!(!rules.covers(Some(repo), &repo.join("run.log")));
        assert!(!rules.covers(Some(repo), &repo.join(".env")));
        assert!(rules.covers(Some(repo), &repo.join("node_modules/a.js")));
    }

    /// Covers the case: without a root nothing is disposable.
    #[test]
    fn without_a_root_nothing_is_disposable() {
        let names = names();
        let rules = Disposable::new(&names);
        assert!(!rules.covers(None, Path::new("/srv/app/__pycache__/a.pyc")));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
