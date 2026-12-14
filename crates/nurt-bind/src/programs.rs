// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bind::programs
// Responsibility:   Lookup of a program of the system in the search path, so that a line that starts with its name runs it.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Lookup of a program of the system in the search path, so that a line that
//! starts with its name runs it.
//!
//! The lookup follows the rules of `run`: a name is searched in the entries of
//! `PATH`; on Windows the extensions of `PATHEXT` are tried after the name as
//! written. An empty entry and a relative entry are skipped, because the
//! binder does not know the directory the program would start in.

use std::ffi::OsStr;
use std::path::Path;

/// Extensions tried on Windows when `PATHEXT` is not set.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// Whether the environment of the console has a program of that name in its
/// search path.
pub(crate) fn in_environment(name: &str) -> bool {
    let path = std::env::var_os("PATH");
    let extensions = std::env::var("PATHEXT").ok();
    exists(name, path.as_deref(), extensions.as_deref(), cfg!(windows))
}

/// Whether `path` holds a program named `name`; `windows` selects the lookup
/// with `extensions` (the value of `PATHEXT`).
pub(crate) fn exists(
    name: &str,
    path: Option<&OsStr>,
    extensions: Option<&str>,
    windows: bool,
) -> bool {
    if name.is_empty() || name.contains(['/', '\\']) {
        return false;
    }
    let Some(path) = path else {
        return false;
    };
    let suffixes = suffixes(extensions, windows);
    std::env::split_paths(path)
        .filter(|directory| directory.is_absolute())
        .any(|directory| {
            suffixes
                .iter()
                .any(|suffix| is_program(&directory.join(format!("{name}{suffix}"))))
        })
}

/// Suffixes appended to the name: none on Unix; on Windows none and then each
/// extension of `PATHEXT`.
fn suffixes(extensions: Option<&str>, windows: bool) -> Vec<String> {
    let mut suffixes = vec![String::new()];
    if windows {
        suffixes.extend(
            extensions
                .unwrap_or(DEFAULT_PATHEXT)
                .split(';')
                .map(str::trim)
                .filter(|extension| !extension.is_empty())
                .map(str::to_owned),
        );
    }
    suffixes
}

/// Whether the file can be started: a regular file that, on Unix, has an
/// execute permission.
fn is_program(candidate: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(candidate) else {
        return false;
    };
    metadata.is_file() && is_executable(&metadata, candidate)
}

/// Reports whether the file is executable.
#[cfg(unix)]
fn is_executable(metadata: &std::fs::Metadata, _: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

/// Reports that every file is executable on this platform.
#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata, _: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::PathBuf;

    use super::exists;

    /// A directory under the temporary directory that is removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        /// Creates a temporary directory with the label for the tests.
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("nurt-bind-programs-{label}-{}", std::process::id()));
            fs::create_dir_all(&path).expect("a scratch directory");
            Self(path)
        }

        /// Creates the file in the directory for the tests.
        fn file(&self, name: &str, executable: bool) {
            let path = self.0.join(name);
            fs::write(&path, b"#!/bin/sh\n").expect("a file");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = if executable { 0o755 } else { 0o644 };
                fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("permissions");
            }
            #[cfg(not(unix))]
            let _ = executable;
        }

        /// Returns the search path of the directory.
        fn search_path(&self) -> OsString {
            std::env::join_paths([&self.0]).expect("a search path")
        }
    }

    impl Drop for Scratch {
        /// Removes the temporary directory.
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    /// Covers the case: finds a program of the search path.
    #[test]
    fn finds_a_program_of_the_search_path() {
        let scratch = Scratch::new("found");
        scratch.file("tool", true);
        let path = scratch.search_path();
        assert!(exists("tool", Some(&path), None, false));
        assert!(!exists("other", Some(&path), None, false));
    }

    /// Covers the case: a file without execute permission is not a program.
    #[cfg(unix)]
    #[test]
    fn a_file_without_execute_permission_is_not_a_program() {
        let scratch = Scratch::new("plain");
        scratch.file("notes", false);
        assert!(!exists("notes", Some(&scratch.search_path()), None, false));
    }

    /// Covers the case: a name with a directory is not looked up.
    #[test]
    fn a_name_with_a_directory_is_not_looked_up() {
        let scratch = Scratch::new("directory");
        scratch.file("tool", true);
        let path = scratch.search_path();
        assert!(!exists("./tool", Some(&path), None, false));
        assert!(!exists("a/tool", Some(&path), None, false));
        assert!(!exists("", Some(&path), None, false));
    }

    /// Covers the case: a missing search path has no programs.
    #[test]
    fn a_missing_search_path_has_no_programs() {
        assert!(!exists("tool", None, None, false));
    }

    /// Covers the case: windows tries the extensions after the name.
    #[test]
    fn windows_tries_the_extensions_after_the_name() {
        let scratch = Scratch::new("extension");
        scratch.file("tool.CMD", true);
        let path = scratch.search_path();
        assert!(exists("tool", Some(&path), Some(".EXE;.CMD"), true));
        assert!(!exists("tool", Some(&path), Some(".EXE"), true));
        assert!(!exists("tool", Some(&path), Some(".CMD"), false));
    }

    /// Covers the case: relative entries of the search path are skipped.
    #[test]
    fn relative_entries_of_the_search_path_are_skipped() {
        let scratch = Scratch::new("relative");
        scratch.file("tool", true);
        assert!(!exists(
            "tool",
            Some(OsString::from("bin").as_os_str()),
            None,
            false
        ));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
