// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::test::affected
// Responsibility:   Choice of the Cargo packages that the changed files of a repository affect.
// Dependencies:     serde_json
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Choice of the Cargo packages that the changed files of a repository
//! affect.
//!
//! The choice reads the output of `cargo metadata --no-deps`: the packages of
//! the workspace with the directory of each manifest and the names of the
//! packages each one depends on. A changed file belongs to the package whose
//! directory is the longest that holds it. The affected packages are the
//! packages that own changed files and every package that depends on them,
//! directly or not, through any kind of dependency. A changed file outside
//! every package (`Cargo.lock`, the manifest of the workspace, `catalog/`,
//! `docs/`) can be read by any test, so it selects the whole workspace. Files
//! of documentation (`*.md`) elsewhere and `LICENSE*` are not read by tests
//! and are left out; a `*.md` file under `docs/`, `spec/` or `website/` is
//! read by the tests of the documentation, so it counts as any other file
//! outside every package.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Extension of the files of documentation that no test reads.
const DOCUMENT_EXTENSION: &str = "md";

/// Prefix of the names of the files of a licence.
const LICENSE_PREFIX: &str = "LICENSE";

/// Directories whose `*.md` files the tests of the documentation read.
const TESTED_DOCUMENT_DIRECTORIES: [&str; 3] = ["docs/", "spec/", "website/"];

/// Why all the tests run instead of those of the affected packages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reason {
    /// The framework of the run is not Cargo, or the command was replaced.
    FrameworkUnsupported,
    /// The project is not in a repository, so the changed files are unknown.
    NotARepository,
    /// A changed file belongs to no package.
    OutsidePackage(String),
    /// `cargo metadata` failed or its output could not be read.
    MetadataFailed,
    /// No changed file that a test can read.
    NoChanges,
}

impl Reason {
    /// Text of the reason as the field `selection.reason` shows it.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::FrameworkUnsupported => "framework_unsupported".to_owned(),
            Self::NotARepository => "not_a_repository".to_owned(),
            Self::OutsidePackage(path) => format!("outside_package:{path}"),
            Self::MetadataFailed => "metadata_failed".to_owned(),
            Self::NoChanges => "no_changes".to_owned(),
        }
    }
}

/// Outcome of the choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Selection {
    /// The tests of these packages run; `skipped` packages do not.
    Packages {
        /// Names of the affected packages, sorted.
        run: Vec<String>,
        /// Number of packages of the workspace that are not affected.
        skipped: usize,
    },
    /// All the tests run.
    All(Reason),
}

/// Package of the workspace.
struct Member {
    name: String,
    dir: PathBuf,
    dependencies: Vec<String>,
}

/// Chooses the packages that the `changed` files affect; `changed` holds
/// paths relative to `root`, the root of the repository.
pub(crate) fn select(metadata: &Value, changed: &[String], root: &Path) -> Selection {
    let members = members(metadata);
    if members.is_empty() {
        return Selection::All(Reason::MetadataFailed);
    }
    let mut touched = BTreeSet::new();
    let mut relevant = false;
    for file in changed.iter().filter(|file| !is_documentation(file)) {
        relevant = true;
        match owner(&members, &root.join(file)) {
            Some(member) => {
                touched.insert(member.name.clone());
            }
            None => return Selection::All(Reason::OutsidePackage(file.clone())),
        }
    }
    if !relevant {
        return Selection::All(Reason::NoChanges);
    }
    let run = with_dependents(&members, touched);
    let skipped = members.len().saturating_sub(run.len());
    Selection::Packages { run, skipped }
}

/// Whether no test reads the file: documentation and licences, except the
/// `*.md` files under the directories that the tests of the documentation read.
fn is_documentation(file: &str) -> bool {
    let name = file.rsplit('/').next().unwrap_or(file);
    if TESTED_DOCUMENT_DIRECTORIES
        .iter()
        .any(|directory| file.starts_with(directory))
    {
        return false;
    }
    name.starts_with(LICENSE_PREFIX)
        || Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(DOCUMENT_EXTENSION))
}

/// Packages of the workspace with their directories and dependencies.
fn members(metadata: &Value) -> Vec<Member> {
    let Some(packages) = metadata.get("packages").and_then(Value::as_array) else {
        return Vec::new();
    };
    packages
        .iter()
        .filter_map(|package| {
            let name = package.get("name")?.as_str()?.to_owned();
            let manifest = package.get("manifest_path")?.as_str()?;
            let dir = Path::new(manifest).parent()?.to_path_buf();
            let dependencies = package
                .get("dependencies")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(|dependency| dependency.get("name")?.as_str())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            Some(Member {
                name,
                dir,
                dependencies,
            })
        })
        .collect()
}

/// Package whose directory is the longest that holds the file.
fn owner<'a>(members: &'a [Member], file: &Path) -> Option<&'a Member> {
    members
        .iter()
        .filter(|member| file.starts_with(&member.dir))
        .max_by_key(|member| member.dir.components().count())
}

/// The given packages and every package that depends on them, sorted.
fn with_dependents(members: &[Member], touched: BTreeSet<String>) -> Vec<String> {
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for member in members {
        for dependency in &member.dependencies {
            dependents
                .entry(dependency.as_str())
                .or_default()
                .push(member.name.as_str());
        }
    }
    let mut affected = touched;
    let mut queue: VecDeque<String> = affected.iter().cloned().collect();
    while let Some(name) = queue.pop_front() {
        for dependent in dependents.get(name.as_str()).into_iter().flatten() {
            if affected.insert((*dependent).to_owned()) {
                queue.push_back((*dependent).to_owned());
            }
        }
    }
    affected.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Metadata of a workspace: `mid` depends on `base`, `leaf` depends on
    /// `mid`, and `alone` depends on no package of the workspace.
    fn workspace() -> Value {
        let package = |name: &str, dependencies: &[&str]| {
            json!({
                "name": name,
                "manifest_path": format!("/repo/crates/{name}/Cargo.toml"),
                "dependencies": dependencies
                    .iter()
                    .map(|dependency| json!({"name": dependency, "kind": null}))
                    .collect::<Vec<_>>(),
            })
        };
        json!({"packages": [
            package("base", &[]),
            package("mid", &["base", "serde"]),
            package("leaf", &["mid"]),
            package("alone", &[]),
        ]})
    }

    /// Changed files as the repository lists them.
    fn changed(files: &[&str]) -> Vec<String> {
        files.iter().map(|file| (*file).to_owned()).collect()
    }

    /// Packages of a selection of packages; the test fails for another one.
    fn run_of(selection: &Selection) -> Vec<&str> {
        match selection {
            Selection::Packages { run, .. } => run.iter().map(String::as_str).collect(),
            Selection::All(reason) => panic!("all tests run: {}", reason.text()),
        }
    }

    /// A change in a package that nothing depends on selects that package.
    #[test]
    fn a_change_in_a_leaf_selects_the_leaf_only() {
        let found = select(
            &workspace(),
            &changed(&["crates/leaf/src/lib.rs"]),
            Path::new("/repo"),
        );
        assert_eq!(run_of(&found), ["leaf"]);
        assert!(matches!(found, Selection::Packages { skipped: 3, .. }));
    }

    /// A change in a base package selects the packages that depend on it, also
    /// through other packages.
    #[test]
    fn a_change_in_a_base_package_selects_its_dependents_transitively() {
        let found = select(
            &workspace(),
            &changed(&["crates/base/src/a.rs", "crates/base/tests/b.rs"]),
            Path::new("/repo"),
        );
        assert_eq!(run_of(&found), ["base", "leaf", "mid"]);
    }

    /// A file outside every package selects the whole workspace.
    #[test]
    fn a_file_outside_every_package_runs_all_tests() {
        let found = select(
            &workspace(),
            &changed(&["crates/base/src/a.rs", "Cargo.lock"]),
            Path::new("/repo"),
        );
        assert_eq!(
            found,
            Selection::All(Reason::OutsidePackage("Cargo.lock".to_owned()))
        );
        assert_eq!(
            Reason::OutsidePackage("Cargo.lock".to_owned()).text(),
            "outside_package:Cargo.lock"
        );
    }

    /// Documentation and licences are left out; without other files nothing
    /// is chosen.
    #[test]
    fn documentation_is_left_out_and_without_changes_all_tests_run() {
        let docs = changed(&["README.md", "notes/guide.MD", "LICENSE-MIT"]);
        assert_eq!(
            select(&workspace(), &docs, Path::new("/repo")),
            Selection::All(Reason::NoChanges)
        );
        assert_eq!(
            select(&workspace(), &[], Path::new("/repo")),
            Selection::All(Reason::NoChanges)
        );
        let mixed = changed(&["README.md", "crates/alone/src/lib.rs"]);
        assert_eq!(
            run_of(&select(&workspace(), &mixed, Path::new("/repo"))),
            ["alone"]
        );
    }

    /// A `*.md` file that the tests of the documentation read selects the
    /// whole workspace, also together with a change in a package.
    #[test]
    fn a_tested_document_runs_all_tests_also_in_a_mixed_change() {
        let mixed = changed(&["docs/commands/summarize.md", "crates/alone/src/lib.rs"]);
        assert_eq!(
            select(&workspace(), &mixed, Path::new("/repo")),
            Selection::All(Reason::OutsidePackage(
                "docs/commands/summarize.md".to_owned()
            ))
        );
        for file in ["spec/format.md", "website/translations/pl/docs/a.md"] {
            assert!(
                matches!(
                    select(&workspace(), &changed(&[file]), Path::new("/repo")),
                    Selection::All(Reason::OutsidePackage(_))
                ),
                "{file}"
            );
        }
        let untested = changed(&["crates/alone/README.md", "crates/alone/src/lib.rs"]);
        assert_eq!(
            run_of(&select(&workspace(), &untested, Path::new("/repo"))),
            ["alone"]
        );
    }

    /// Metadata without packages cannot guide the choice.
    #[test]
    fn unreadable_metadata_runs_all_tests() {
        assert_eq!(
            select(&json!({}), &changed(&["a.rs"]), Path::new("/repo")),
            Selection::All(Reason::MetadataFailed)
        );
    }

    /// The package with the longest directory owns a file of a nested package.
    #[test]
    fn a_nested_package_owns_its_files() {
        let metadata = json!({"packages": [
            {"name": "outer", "manifest_path": "/repo/Cargo.toml", "dependencies": []},
            {"name": "inner", "manifest_path": "/repo/tools/inner/Cargo.toml", "dependencies": []},
        ]});
        let found = select(
            &metadata,
            &changed(&["tools/inner/src/main.rs"]),
            Path::new("/repo"),
        );
        assert_eq!(run_of(&found), ["inner"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
