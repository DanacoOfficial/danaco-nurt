// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::disposable
// Responsibility:   Recognition of changed paths whose lost content the report does not announce.
// Dependencies:     ignore
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Recognition of changed paths whose lost content the report does not
//! announce.
//!
//! A program rewrites caches and build products on every run: the byte-code
//! below `__pycache__`, the state below `.pytest_cache`, anything the
//! `.gitignore` files of the repository list. The previous content of such a
//! path is not kept and nobody wants it back, so the report does not mark
//! the change irreversible.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ignore::Match;
use ignore::gitignore::Gitignore;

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

/// Directories above a path that are searched for `.gitignore` files when no
/// repository root is found.
const MAX_ANCESTORS: usize = 64;

/// Rules that tell which changed paths are disposable.
#[derive(Debug)]
pub(super) struct Disposable<'a> {
    /// Names of `run.preimage_exclude`.
    names: &'a [String],
    /// Parsed `.gitignore` file of a directory, `None` when it has none.
    rules: RefCell<HashMap<PathBuf, Option<Gitignore>>>,
    /// Directories searched for `.gitignore` files, by the directory of the
    /// path, so that a run that changed thousands of files looks for the
    /// repository once per directory.
    chains: RefCell<HashMap<PathBuf, Vec<PathBuf>>>,
}

impl<'a> Disposable<'a> {
    /// Creates the rules for the names of `run.preimage_exclude`.
    pub(super) fn new(names: &'a [String]) -> Self {
        Self {
            names,
            rules: RefCell::new(HashMap::new()),
            chains: RefCell::new(HashMap::new()),
        }
    }

    /// Whether `path` is disposable: a component of its path below `root`
    /// has a name of `run.preimage_exclude` or of a known cache, or a
    /// `.gitignore` file of the repository that holds it ignores it.
    pub(super) fn covers(&self, root: Option<&Path>, path: &Path) -> bool {
        if let Some(relative) = root.and_then(|root| path.strip_prefix(root).ok())
            && (has_name(relative, self.names)
                || relative.components().any(|component| {
                    CACHE_NAMES
                        .iter()
                        .any(|name| component.as_os_str() == *name)
                }))
        {
            return true;
        }
        self.ignored_by_git(root, path)
    }

    /// Whether the nearest `.gitignore` file that has a rule for `path`
    /// ignores it. Files are looked up from the directory of the path up to
    /// the root of the repository, or up to `root` outside a repository.
    fn ignored_by_git(&self, root: Option<&Path>, path: &Path) -> bool {
        let Some(parent) = path.parent() else {
            return false;
        };
        let directories = self
            .chains
            .borrow_mut()
            .entry(parent.to_path_buf())
            .or_insert_with(|| ancestors(root, path))
            .clone();
        let is_dir = path.is_dir();
        for directory in directories {
            let verdict = self.with_rules(&directory, |rules| {
                rules.and_then(
                    |rules| match rules.matched_path_or_any_parents(path, is_dir) {
                        Match::Ignore(_) => Some(true),
                        Match::Whitelist(_) => Some(false),
                        Match::None => None,
                    },
                )
            });
            if let Some(ignored) = verdict {
                return ignored;
            }
        }
        false
    }

    /// Runs the function with the ignore rules of the directory.
    fn with_rules<T>(
        &self,
        directory: &Path,
        use_rules: impl FnOnce(Option<&Gitignore>) -> T,
    ) -> T {
        let mut cache = self.rules.borrow_mut();
        let rules = cache.entry(directory.to_path_buf()).or_insert_with(|| {
            let file = directory.join(".gitignore");
            file.is_file().then(|| Gitignore::new(&file).0)
        });
        use_rules(rules.as_ref())
    }
}

/// Directories whose `.gitignore` applies to `path`, the nearest first: from
/// the directory of the path up to the one that holds `.git`; when none does,
/// up to `root`.
fn ancestors(root: Option<&Path>, path: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for directory in path.ancestors().skip(1).take(MAX_ANCESTORS) {
        found.push(directory.to_path_buf());
        if directory.join(".git").exists() {
            return found;
        }
    }
    match root {
        Some(root) => found
            .into_iter()
            .take_while(|directory| directory.starts_with(root))
            .collect(),
        None => Vec::new(),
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

    /// Covers the case: gitignore files decide for paths of the repository.
    #[test]
    fn gitignore_files_decide_for_paths_of_the_repository() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("out/deep")).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join(".gitignore"), "out/\n*.log\n").unwrap();
        fs::write(repo.join("src/.gitignore"), "!keep.log\n").unwrap();
        let names = names();
        let rules = Disposable::new(&names);
        assert!(rules.covers(Some(repo), &repo.join("out/deep/a.bin")));
        assert!(rules.covers(Some(repo), &repo.join("run.log")));
        assert!(!rules.covers(Some(repo), &repo.join("src/keep.log")));
        assert!(!rules.covers(Some(repo), &repo.join("src/main.rs")));
    }

    /// Covers the case: a gitignore file outside the root of a non repository is not read.
    #[test]
    fn a_gitignore_file_outside_the_root_of_a_non_repository_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let outer = dir.path();
        let root = outer.join("work");
        fs::create_dir_all(&root).unwrap();
        fs::write(outer.join(".gitignore"), "*.txt\n").unwrap();
        let names = names();
        let rules = Disposable::new(&names);
        assert!(!rules.covers(Some(&root), &root.join("a.txt")));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
