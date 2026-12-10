// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js-test262
// Responsibility:   Runner of test262 on nurt-js: selection of the tests, the baseline and the summary.
// Dependencies:     nurt-js, serde, serde_json, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The runner of test262.
//!
//! The scope of the conformance target T1 is the directories `test/language`,
//! `test/built-ins`, `test/annexB` and `test/harness` of a checkout of
//! `tc39/test262`; files whose names contain `_FIXTURE` are modules imported
//! by other tests and are not tests. The baseline file
//! (`tests/js/test262-baseline.toml`) lists the tests that are skipped with
//! their reasons and the count of passed tests that a change must not lower.

pub mod metadata;
pub mod runner;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The directories of the scope, relative to the checkout.
pub const SCOPE: [&str; 4] = [
    "test/language",
    "test/built-ins",
    "test/annexB",
    "test/harness",
];

/// A skipped test of the baseline.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skipped {
    /// The path relative to the checkout.
    pub path: String,
    /// Why the test is skipped.
    pub reason: String,
}

/// The baseline file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Baseline {
    /// `nurt-test262-baseline/1`.
    pub format: String,
    /// The commit of test262.
    pub commit: String,
    /// The count of passed tests.
    pub passed: u64,
    /// The skipped tests.
    #[serde(default)]
    pub skip: Vec<Skipped>,
}

impl Baseline {
    /// Reads a baseline file.
    ///
    /// # Errors
    ///
    /// The message of a missing or invalid file.
    pub fn read(path: &Path) -> Result<Baseline, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Writes the baseline file.
    ///
    /// # Errors
    ///
    /// The message of the file system.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|error| error.to_string())?;
        std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Whether the test at `relative` is skipped.
    #[must_use]
    pub fn skips(&self, relative: &str) -> bool {
        self.skip.iter().any(|entry| entry.path == relative)
    }
}

/// Collects the test files of the folder recursively.
fn collect(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "js")
            && !path.to_string_lossy().contains("_FIXTURE")
        {
            out.push(path);
        }
    }
}

/// The tests of the scope under the checkout `root` whose relative paths
/// contain one of `filters` (all tests when `filters` is empty).
#[must_use]
pub fn select(root: &Path, filters: &[String]) -> Vec<PathBuf> {
    let mut tests = Vec::new();
    for folder in SCOPE {
        collect(&root.join(folder), &mut tests);
    }
    tests.retain(|path| {
        let relative = relative_path(root, path);
        filters.is_empty()
            || filters
                .iter()
                .any(|filter| relative.contains(filter.as_str()))
    });
    tests
}

/// The path of `path` relative to `root` with `/` separators.
#[must_use]
pub fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the scope leaves fixtures and other folders out.
    #[test]
    fn the_scope_leaves_fixtures_and_other_folders_out() {
        let root = tempfile::tempdir().unwrap();
        for file in [
            "test/language/a.js",
            "test/language/b_FIXTURE.js",
            "test/built-ins/Array/c.js",
            "test/intl402/d.js",
            "test/staging/e.js",
        ] {
            let path = root.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let all: Vec<String> = select(root.path(), &[])
            .iter()
            .map(|path| relative_path(root.path(), path))
            .collect();
        assert_eq!(all, ["test/language/a.js", "test/built-ins/Array/c.js"]);
        let filtered = select(root.path(), &["Array".to_owned()]);
        assert_eq!(filtered.len(), 1);
    }

    /// Covers the case: the baseline round trips.
    #[test]
    fn the_baseline_round_trips() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("baseline.toml");
        let baseline = Baseline {
            format: "nurt-test262-baseline/1".to_owned(),
            commit: "b0d6185d13764bb1aef168218a1a034d646a70a3".to_owned(),
            passed: 10,
            skip: vec![Skipped {
                path: "test/language/x.js".to_owned(),
                reason: "crash".to_owned(),
            }],
        };
        baseline.write(&path).unwrap();
        let again = Baseline::read(&path).unwrap();
        assert_eq!(again, baseline);
        assert!(again.skips("test/language/x.js"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
