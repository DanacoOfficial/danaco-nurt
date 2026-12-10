// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::glob
// Responsibility:   Pathname expansion: matching of patterns against the file system.
// Dependencies:     pattern
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pathname expansion: matching of patterns against the file system.
//!
//! The matches of each directory are in byte order of their names, and the
//! directories are visited in that order, so the list is in the order of the C
//! locale.

use std::fs;

use crate::pattern::{Pattern, has_wildcard, unquote};

/// Options of pathname expansion.
#[derive(Debug, Clone, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each field is one independent shell option"
)]
pub(crate) struct GlobOptions {
    /// `shopt -s dotglob`: wildcards match names that begin with a dot.
    pub(crate) dotglob: bool,
    /// `shopt -s nocaseglob`: letter case is ignored.
    pub(crate) nocase: bool,
    /// `shopt -s extglob`: extended groups are wildcards.
    pub(crate) extglob: bool,
    /// `shopt -s globstar`: `**` matches any number of directories.
    pub(crate) globstar: bool,
    /// Patterns of `GLOBIGNORE`; matching paths are removed.
    pub(crate) ignore: Vec<String>,
}

/// Expands `pattern` and returns the existing paths that match, in order.
///
/// Backslashes quote the next character. The result is empty when nothing
/// matches; the caller decides what that means.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Expands the pattern into the matching paths.
pub(crate) fn expand(pattern: &str, options: &GlobOptions) -> Vec<String> {
    let segments = split_segments(pattern);
    let last = segments.len() - 1;
    let mut current: Vec<String>;
    let mut index = 0;
    if segments.len() > 1 && segments.first().is_some_and(String::is_empty) {
        current = vec!["/".to_owned()];
        index = 1;
    } else {
        current = vec![String::new()];
    }
    let mut last_is_literal = false;
    let mut used_globstar = false;
    for (i, segment) in segments.iter().enumerate().skip(index) {
        let is_last = i == last;
        let mut next = Vec::new();
        if segment.is_empty() {
            if is_last {
                for path in current {
                    if !path.is_empty() && is_directory(&path) {
                        next.push(with_trailing_slash(path));
                    }
                }
            } else {
                next = current;
            }
        } else if segment == "**" && options.globstar {
            used_globstar = true;
            for base in &current {
                if is_last {
                    if !base.is_empty() {
                        next.push(with_trailing_slash(base.clone()));
                    }
                    collect_descendants(base, options, &mut next);
                } else {
                    collect_directories(base, options, &mut next);
                }
            }
        } else if has_wildcard(segment, options.extglob) {
            let compiled = Pattern::parse(segment, options.extglob, options.nocase);
            let allow_dot = options.dotglob || compiled.starts_with_dot();
            for base in &current {
                for name in list_names(base) {
                    if name.starts_with('.') && !allow_dot {
                        continue;
                    }
                    if !compiled.matches(&name) {
                        continue;
                    }
                    let path = join(base, &name);
                    if !is_last && !is_directory(&path) {
                        continue;
                    }
                    next.push(path);
                }
            }
        } else {
            let literal = unquote(segment);
            for base in &current {
                next.push(join(base, &literal));
            }
            last_is_literal = is_last;
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    if last_is_literal {
        current.retain(|path| fs::symlink_metadata(path).is_ok());
    }
    if !options.ignore.is_empty() {
        let ignored: Vec<Pattern> = options
            .ignore
            .iter()
            .map(|source| Pattern::parse(source, options.extglob, options.nocase))
            .collect();
        current.retain(|path| !ignored.iter().any(|pattern| pattern.matches(path)));
    }
    if used_globstar {
        // Bash sorts the whole list of matches of a pattern with `**`.
        current.sort();
    }
    current
}

/// Splits the pattern into the path segments.
fn split_segments(pattern: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                current.push('\\');
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            '/' => segments.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    segments.push(current);
    segments
}

/// Joins the base path and the name.
fn join(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_owned()
    } else if base.ends_with('/') {
        format!("{base}{name}")
    } else {
        format!("{base}/{name}")
    }
}

/// Appends the trailing slash to the path.
fn with_trailing_slash(mut path: String) -> String {
    if !path.ends_with('/') {
        path.push('/');
    }
    path
}

/// Returns the directory argument for the path.
fn directory_argument(path: &str) -> &str {
    if path.is_empty() { "." } else { path }
}

/// Returns whether the path is a directory.
fn is_directory(path: &str) -> bool {
    fs::metadata(directory_argument(path)).is_ok_and(|metadata| metadata.is_dir())
}

/// Lists the names of the entries of the directory.
fn list_names(directory: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(directory_argument(directory)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Returns whether the path is a directory and not a link.
fn is_real_directory(path: &str) -> bool {
    fs::symlink_metadata(directory_argument(path)).is_ok_and(|metadata| metadata.is_dir())
}

/// Adds `base` and every directory below it, without following symbolic links.
fn collect_directories(base: &str, options: &GlobOptions, out: &mut Vec<String>) {
    out.push(base.to_owned());
    for name in list_names(base) {
        if name.starts_with('.') && !options.dotglob {
            continue;
        }
        let path = join(base, &name);
        if is_real_directory(&path) {
            collect_directories(&with_trailing_slash(path), options, out);
        }
    }
}

/// Adds every file and directory below `base`, without following symbolic links.
fn collect_descendants(base: &str, options: &GlobOptions, out: &mut Vec<String>) {
    for name in list_names(base) {
        if name.starts_with('.') && !options.dotglob {
            continue;
        }
        let path = join(base, &name);
        out.push(path.clone());
        if is_real_directory(&path) {
            collect_descendants(&with_trailing_slash(path), options, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{GlobOptions, expand};
    use crate::pattern::escape;
    use std::fs;

    /// Names that differ in more than case, so that a file system that ignores
    /// case (the default of macOS) keeps them apart; `C.txt` sorts before
    /// `a.txt` in byte order.
    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in ["a.txt", "b.txt", "C.txt", ".hidden.txt", "c.log"] {
            fs::write(dir.path().join(file), "").unwrap();
        }
        fs::create_dir_all(dir.path().join("sub/deep")).unwrap();
        fs::write(dir.path().join("sub/x.txt"), "").unwrap();
        fs::write(dir.path().join("sub/deep/y.txt"), "").unwrap();
        dir
    }

    /// Expands the pattern in the temporary directory for the tests.
    fn names(dir: &tempfile::TempDir, pattern: &str, options: &GlobOptions) -> Vec<String> {
        let root = format!("{}/", escape(&dir.path().to_string_lossy()));
        let prefix = dir.path().to_string_lossy().into_owned();
        expand(&format!("{root}{pattern}"), options)
            .into_iter()
            .map(|path| {
                path.strip_prefix(&prefix)
                    .unwrap_or(&path)
                    .trim_start_matches('/')
                    .to_owned()
            })
            .collect()
    }

    /// Covers the case: expands in byte order and skips hidden names.
    #[test]
    fn expands_in_byte_order_and_skips_hidden_names() {
        let dir = fixture();
        let options = GlobOptions::default();
        assert_eq!(names(&dir, "*.txt", &options), ["C.txt", "a.txt", "b.txt"]);
        assert_eq!(names(&dir, ".*.txt", &options), [".hidden.txt"]);
        assert_eq!(names(&dir, "?.log", &options), ["c.log"]);
        assert!(names(&dir, "*.none", &options).is_empty());
    }

    /// Covers the case: dotglob includes hidden names.
    #[test]
    fn dotglob_includes_hidden_names() {
        let dir = fixture();
        let options = GlobOptions {
            dotglob: true,
            ..GlobOptions::default()
        };
        assert_eq!(names(&dir, "*.txt", &options).len(), 4);
    }

    /// Covers the case: expands directory levels and trailing slash.
    #[test]
    fn expands_directory_levels_and_trailing_slash() {
        let dir = fixture();
        let options = GlobOptions::default();
        assert_eq!(names(&dir, "s*/*.txt", &options), ["sub/x.txt"]);
        assert_eq!(names(&dir, "*/", &options), ["sub/"]);
        assert_eq!(names(&dir, "sub/deep/y.txt", &options), ["sub/deep/y.txt"]);
        assert!(names(&dir, "sub/missing.txt", &options).is_empty());
    }

    /// Covers the case: globstar matches any depth.
    #[test]
    fn globstar_matches_any_depth() {
        let dir = fixture();
        let options = GlobOptions {
            globstar: true,
            ..GlobOptions::default()
        };
        assert_eq!(
            names(&dir, "**/*.txt", &options),
            ["C.txt", "a.txt", "b.txt", "sub/deep/y.txt", "sub/x.txt"]
        );
    }

    /// Covers the case: nocase and ignore options apply.
    #[test]
    fn nocase_and_ignore_options_apply() {
        let dir = fixture();
        let options = GlobOptions {
            nocase: true,
            ..GlobOptions::default()
        };
        // A word without a pattern names a path as written; it exists only on
        // a file system that ignores case.
        let literal = usize::from(dir.path().join("A.TXT").exists());
        assert_eq!(names(&dir, "A.TXT", &options).len(), literal);
        assert_eq!(names(&dir, "[a]*.txt", &options), ["a.txt"]);
        let ignoring = GlobOptions {
            ignore: vec!["*/a.txt".to_owned()],
            ..GlobOptions::default()
        };
        assert_eq!(names(&dir, "*.txt", &ignoring), ["C.txt", "b.txt"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
