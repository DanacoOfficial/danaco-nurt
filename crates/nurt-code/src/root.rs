// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::root
// Responsibility:   Detection of the project root of a source file.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Detection of the project root of a source file.
//!
//! The root decides which files a language server is told about and which
//! files a rename searches: a reference in a directory outside the root is
//! neither found by the server nor changed. [`detect`] looks for the nearest
//! directory above the file that holds a project marker ([`MARKERS`]); a
//! Python package without a marker has the directory above its outermost
//! package as root; without either, the base directory of the request holds
//! the file or the directory of the file itself is the root, which the caller
//! reports because references outside it are not reached.

use std::path::{Path, PathBuf};

/// Files and directories that mark the root of a project.
///
/// Build files that also appear in subdirectories of one project
/// (`CMakeLists.txt`, `Makefile`) are not markers: they would cut a project
/// at its `src` directory.
pub const MARKERS: &[&str] = &[
    ".git",
    "pyproject.toml",
    "setup.py",
    "setup.cfg",
    "pyrightconfig.json",
    "Pipfile",
    "package.json",
    "tsconfig.json",
    "jsconfig.json",
    "deno.json",
    "go.work",
    "go.mod",
    "Cargo.toml",
    "compile_commands.json",
    "compile_flags.txt",
    ".clangd",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "composer.json",
    "Gemfile",
    "Package.swift",
];

/// Name of the file that makes a directory a Python package.
const PACKAGE_FILE: &str = "__init__.py";

/// How the root was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// The root holds the marker.
    Marker(&'static str),
    /// The root is the directory above the outermost Python package of the
    /// file.
    PythonPackage,
    /// The root is the base directory of the request.
    Base,
    /// No marker and no base: the root is the directory of the file, and
    /// files in other directories are not part of the project.
    FileDirectory,
}

/// Project root of a file and how it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRoot {
    /// Directory of the root.
    pub path: PathBuf,
    /// How it was found.
    pub basis: Basis,
}

/// Project root of `file`.
///
/// `base` is the base directory of the request, used when no marker is found
/// and the file lies under it; `exists` tells whether a path exists.
///
/// ```
/// use std::path::{Path, PathBuf};
/// use nurt_code::root::{Basis, detect};
///
/// let exists = |path: &Path| path == Path::new("/home/user/app/pyproject.toml");
/// let found = detect(Path::new("/home/user/app/pkg/mod.py"), None, &exists);
/// assert_eq!(found.path, PathBuf::from("/home/user/app"));
/// assert_eq!(found.basis, Basis::Marker("pyproject.toml"));
/// ```
/// The example shows the use of `detect`.
#[must_use]
pub fn detect(file: &Path, base: Option<&Path>, exists: &dyn Fn(&Path) -> bool) -> ProjectRoot {
    let start = file
        .parent()
        .map_or_else(|| file.to_path_buf(), Path::to_path_buf);
    for directory in start.ancestors() {
        if let Some(marker) = MARKERS
            .iter()
            .copied()
            .find(|marker| exists(&directory.join(marker)))
        {
            return ProjectRoot {
                path: directory.to_path_buf(),
                basis: Basis::Marker(marker),
            };
        }
    }
    if is_python(file)
        && exists(&start.join(PACKAGE_FILE))
        && let Some(top) = start
            .ancestors()
            .take_while(|directory| exists(&directory.join(PACKAGE_FILE)))
            .last()
        && let Some(parent) = top.parent()
    {
        return ProjectRoot {
            path: parent.to_path_buf(),
            basis: Basis::PythonPackage,
        };
    }
    if let Some(base) = base
        && start.starts_with(base)
    {
        return ProjectRoot {
            path: base.to_path_buf(),
            basis: Basis::Base,
        };
    }
    ProjectRoot {
        path: start,
        basis: Basis::FileDirectory,
    }
}

/// Returns whether the file is a Python file.
fn is_python(file: &Path) -> bool {
    file.extension()
        .is_some_and(|extension| extension == "py" || extension == "pyi")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(files: &'static [&'static str]) -> impl Fn(&Path) -> bool {
        move |path: &Path| files.iter().any(|file| path == Path::new(file))
    }

    /// Covers the case: the nearest marker wins.
    #[test]
    fn the_nearest_marker_wins() {
        let exists = with(&["/p/.git", "/p/web/package.json"]);
        let found = detect(Path::new("/p/web/src/a.ts"), None, &exists);
        assert_eq!(found.path, Path::new("/p/web"));
        assert_eq!(found.basis, Basis::Marker("package.json"));
    }

    /// Covers the case: a c project is rooted by its flags file not by src.
    #[test]
    fn a_c_project_is_rooted_by_its_flags_file_not_by_src() {
        let exists = with(&["/p/compile_flags.txt"]);
        let found = detect(Path::new("/p/src/lib.c"), None, &exists);
        assert_eq!(found.path, Path::new("/p"));
        assert_eq!(found.basis, Basis::Marker("compile_flags.txt"));
    }

    /// Covers the case: a python package without a marker is rooted above its top package.
    #[test]
    fn a_python_package_without_a_marker_is_rooted_above_its_top_package() {
        let exists = with(&["/p/pkg/__init__.py", "/p/pkg/sub/__init__.py"]);
        let found = detect(Path::new("/p/pkg/sub/mod.py"), None, &exists);
        assert_eq!(found.path, Path::new("/p"));
        assert_eq!(found.basis, Basis::PythonPackage);
    }

    /// Covers the case: the base directory holds a file without a marker.
    #[test]
    fn the_base_directory_holds_a_file_without_a_marker() {
        let found = detect(Path::new("/p/a/b.go"), Some(Path::new("/p")), &with(&[]));
        assert_eq!(found.path, Path::new("/p"));
        assert_eq!(found.basis, Basis::Base);
    }

    /// Covers the case: a file outside the base is rooted at its directory.
    #[test]
    fn a_file_outside_the_base_is_rooted_at_its_directory() {
        let found = detect(Path::new("/q/a/b.go"), Some(Path::new("/p")), &with(&[]));
        assert_eq!(found.path, Path::new("/q/a"));
        assert_eq!(found.basis, Basis::FileDirectory);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
