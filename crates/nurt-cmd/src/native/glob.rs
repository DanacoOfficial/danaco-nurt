// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::glob
// Responsibility:   Windows wildcard matching and expansion of file specifications.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Windows wildcard matching and expansion of file specifications.
//!
//! `*` matches any run of characters and `?` matches one character; the case
//! is ignored. As in the Windows file system, the pattern `*.*` also matches a
//! name without a dot.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

/// Characters that separate the components of a path.
pub(crate) const SEPARATORS: &[char] = &['\\', '/'];

/// A file found by [`expand`].
pub(crate) struct Expanded {
    /// Path as it is displayed: the typed directory part and the name.
    pub(crate) display: String,
    /// Path used to open the file.
    pub(crate) path: PathBuf,
}

/// Whether `text` contains a wildcard character.
pub(crate) fn has_wildcard(text: &str) -> bool {
    text.contains(['*', '?'])
}

/// Returns the characters of the text in lower case.
fn lowered(text: &str) -> Vec<char> {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Reports whether the name matches the pattern.
fn match_chars(pattern: &[char], name: &[char]) -> bool {
    let mut pattern_index = 0;
    let mut name_index = 0;
    let mut star: Option<(usize, usize)> = None;
    while let Some(&name_char) = name.get(name_index) {
        let current = pattern.get(pattern_index).copied();
        if current == Some('*') {
            star = Some((pattern_index, name_index));
            pattern_index += 1;
        } else if current.is_some_and(|c| c == '?' || c == name_char) {
            pattern_index += 1;
            name_index += 1;
        } else if let Some((star_pattern, star_name)) = star {
            pattern_index = star_pattern + 1;
            name_index = star_name + 1;
            star = Some((star_pattern, star_name + 1));
        } else {
            return false;
        }
    }
    while pattern.get(pattern_index) == Some(&'*') {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

/// Whether `name` matches the wildcard `pattern`, ignoring case.
pub(crate) fn wildcard_match(pattern: &str, name: &str) -> bool {
    let pattern_chars = lowered(pattern);
    let name_chars = lowered(name);
    if match_chars(&pattern_chars, &name_chars) {
        return true;
    }
    if pattern.ends_with(".*") && !name.contains('.') {
        let shortened = pattern_chars
            .get(..pattern_chars.len().saturating_sub(2))
            .unwrap_or_default();
        return match_chars(shortened, &name_chars);
    }
    false
}

/// Splits `spec` at its last path separator into the directory part, which
/// keeps the separator, and the file part.
pub(crate) fn split_path(spec: &str) -> (&str, &str) {
    match spec.rfind(SEPARATORS) {
        Some(index) => (&spec[..=index], &spec[index + 1..]),
        None => ("", spec),
    }
}

/// Resolves `text` against `base`; an absolute `text` is returned as it is.
pub(crate) fn resolve(base: &Path, text: &str) -> PathBuf {
    let path = Path::new(text);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// Names of the files in `dir`, sorted without regard to case.
pub(crate) fn list_files(dir: &Path) -> Vec<String> {
    list_entries(dir, false)
}

/// Names of the directories in `dir`, sorted without regard to case.
pub(crate) fn list_dirs(dir: &Path) -> Vec<String> {
    list_entries(dir, true)
}

/// Lists the names of the entries of the directory.
fn list_entries(dir: &Path, directories: bool) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let wanted = if directories {
                path.is_dir()
            } else {
                path.is_file()
            };
            let file_name = entry.file_name();
            if let (true, Some(name)) = (wanted, file_name.to_str()) {
                names.push(name.to_owned());
            }
        }
    }
    names.sort_by_cached_key(|name| name.to_lowercase());
    names
}

/// Collects the names that match the pattern into the list.
fn collect(dir: &Path, prefix: &str, pattern: &str, recursive: bool, found: &mut Vec<Expanded>) {
    for name in list_files(dir) {
        if wildcard_match(pattern, &name) {
            found.push(Expanded {
                display: format!("{prefix}{name}"),
                path: dir.join(&name),
            });
        }
    }
    if recursive {
        for sub in list_dirs(dir) {
            let next_prefix = format!("{prefix}{sub}{MAIN_SEPARATOR}");
            collect(&dir.join(&sub), &next_prefix, pattern, true, found);
        }
    }
}

/// Expands the file specification `spec` into existing files.
///
/// The directory part of `spec` is resolved against `root` (typed form, when
/// given) or against `cwd`. With `recursive` the file part is matched in the
/// directory and in all its subdirectories. A specification without wildcard
/// and without recursion yields the file itself when it exists, displayed as
/// typed.
pub(crate) fn expand(cwd: &Path, spec: &str, recursive: bool, root: Option<&str>) -> Vec<Expanded> {
    let (dir_part, file_part) = split_path(spec);
    let mut prefix = String::new();
    let mut base = cwd.to_path_buf();
    if let Some(root_text) = root {
        prefix.push_str(root_text);
        if !root_text.ends_with(SEPARATORS) {
            prefix.push(MAIN_SEPARATOR);
        }
        base = resolve(cwd, root_text);
    }
    if !dir_part.is_empty() {
        prefix.push_str(dir_part);
        base = resolve(&base, dir_part);
    }
    let mut found = Vec::new();
    if !recursive && !has_wildcard(file_part) {
        let candidate = base.join(file_part);
        if candidate.is_file() {
            found.push(Expanded {
                display: format!("{prefix}{file_part}"),
                path: candidate,
            });
        }
        return found;
    }
    collect(&base, &prefix, file_part, recursive, &mut found);
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
    use super::*;

    /// Creates the directory tree used by the tests.
    fn tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "a").unwrap();
        std::fs::write(dir.path().join("B.TXT"), "b").unwrap();
        std::fs::write(dir.path().join("noext"), "n").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub").join("c.txt"), "c").unwrap();
        dir
    }

    /// Covers the case: star matches any run.
    #[test]
    fn star_matches_any_run() {
        assert!(wildcard_match("*.txt", "file.txt"));
        assert!(wildcard_match("f*e.t*", "file.txt"));
        assert!(!wildcard_match("*.txt", "file.doc"));
    }

    /// Covers the case: question mark matches one character.
    #[test]
    fn question_mark_matches_one_character() {
        assert!(wildcard_match("fil?.txt", "file.txt"));
        assert!(!wildcard_match("fil?.txt", "fil.txt"));
    }

    /// Covers the case: match ignores case.
    #[test]
    fn match_ignores_case() {
        assert!(wildcard_match("FILE.TXT", "file.txt"));
        assert!(wildcard_match("*.TXT", "x.txt"));
    }

    /// Covers the case: star dot star matches a name without dot.
    #[test]
    fn star_dot_star_matches_a_name_without_dot() {
        assert!(wildcard_match("*.*", "noext"));
        assert!(wildcard_match("*.*", "a.txt"));
        assert!(!wildcard_match("*.txt", "noext"));
    }

    /// Covers the case: star alone matches everything.
    #[test]
    fn star_alone_matches_everything() {
        assert!(wildcard_match("*", ""));
        assert!(wildcard_match("*", "anything"));
    }

    /// Covers the case: literal pattern needs equal names.
    #[test]
    fn literal_pattern_needs_equal_names() {
        assert!(wildcard_match("abc", "ABC"));
        assert!(!wildcard_match("abc", "abcd"));
    }

    /// Covers the case: wildcard detection.
    #[test]
    fn wildcard_detection() {
        assert!(has_wildcard("a*"));
        assert!(has_wildcard("a?"));
        assert!(!has_wildcard("abc"));
    }

    /// Covers the case: split path keeps the separator in the directory part.
    #[test]
    fn split_path_keeps_the_separator_in_the_directory_part() {
        assert_eq!(split_path("dir/file.txt"), ("dir/", "file.txt"));
        assert_eq!(split_path("a\\b\\c"), ("a\\b\\", "c"));
        assert_eq!(split_path("file"), ("", "file"));
    }

    /// Covers the case: resolve joins relative and keeps absolute.
    #[test]
    fn resolve_joins_relative_and_keeps_absolute() {
        let base = Path::new("base");
        assert_eq!(resolve(base, "x"), base.join("x"));
        let absolute = std::env::temp_dir();
        assert_eq!(resolve(base, absolute.to_str().unwrap()), absolute);
    }

    /// Covers the case: lists are sorted without regard to case.
    #[test]
    fn lists_are_sorted_without_regard_to_case() {
        let dir = tree();
        assert_eq!(list_files(dir.path()), ["a.txt", "B.TXT", "noext"]);
        assert_eq!(list_dirs(dir.path()), ["sub"]);
    }

    /// Covers the case: expand wildcard lists matching files.
    #[test]
    fn expand_wildcard_lists_matching_files() {
        let dir = tree();
        let found = expand(dir.path(), "*.txt", false, None);
        let names: Vec<&str> = found.iter().map(|item| item.display.as_str()).collect();
        assert_eq!(names, ["a.txt", "B.TXT"]);
    }

    /// Covers the case: expand exact name keeps the typed text.
    #[test]
    fn expand_exact_name_keeps_the_typed_text() {
        let dir = tree();
        let found = expand(dir.path(), "a.txt", false, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].display, "a.txt");
        assert!(expand(dir.path(), "missing.txt", false, None).is_empty());
    }

    /// Covers the case: expand recursive descends into subdirectories.
    #[test]
    fn expand_recursive_descends_into_subdirectories() {
        let dir = tree();
        let found = expand(dir.path(), "*.txt", true, None);
        let names: Vec<String> = found.into_iter().map(|item| item.display).collect();
        let nested = format!("sub{MAIN_SEPARATOR}c.txt");
        assert_eq!(names, ["a.txt".to_owned(), "B.TXT".to_owned(), nested]);
    }

    /// Covers the case: expand with directory part prefixes the display.
    #[test]
    fn expand_with_directory_part_prefixes_the_display() {
        let dir = tree();
        let found = expand(dir.path(), "sub/*.txt", false, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].display, "sub/c.txt");
    }

    /// Covers the case: expand with root resolves against the root.
    #[test]
    fn expand_with_root_resolves_against_the_root() {
        let dir = tree();
        let found = expand(dir.path(), "*.txt", false, Some("sub"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].display, format!("sub{MAIN_SEPARATOR}c.txt"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
