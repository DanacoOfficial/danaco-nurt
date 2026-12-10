// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::walk::filter
// Responsibility:   Directories excluded by the `vcs` preset.
// Dependencies:     globset, ignore, nurt_contracts, unicode_normalization
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::borrow::Cow;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use globset::{Candidate, GlobBuilder, GlobSet, GlobSetBuilder};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{FileKind, FileMeta};
use nurt_contracts::services::ExcludePreset;
use unicode_normalization::{UnicodeNormalization, is_nfc};

use super::KindFilter;

/// Directories excluded by the `vcs` preset. A `.git` file, which links a
/// worktree or a submodule to its repository, is excluded as well.
pub const VCS_DIRS: &[&str] = &[".git", ".hg", ".svn"];

/// Directories excluded by the `deps` preset.
pub const DEPS_DIRS: &[&str] = &["node_modules", "vendor", ".venv", "venv"];

/// Directories excluded by the `build` preset.
pub const BUILD_DIRS: &[&str] = &["target", "dist", "build", "out"];

/// Directories excluded by the `cache` preset.
pub const CACHE_DIRS: &[&str] = &[".cache", "__pycache__", ".pytest_cache"];

/// Name of the git metadata entry.
pub(super) const GIT_DIR: &str = ".git";

/// `FILE_ATTRIBUTE_HIDDEN` of the Windows file attributes.
const WINDOWS_HIDDEN_ATTRIBUTE: u32 = 0x2;

/// Directory names excluded by a preset.
///
/// ```
/// use nurt_contracts::services::ExcludePreset;
/// use nurt_files::walk::preset_names;
///
/// assert!(preset_names(ExcludePreset::Deps).contains(&"node_modules"));
/// ```
/// The example shows the use of `preset_names`.
#[must_use]
pub fn preset_names(preset: ExcludePreset) -> &'static [&'static str] {
    match preset {
        ExcludePreset::Vcs => VCS_DIRS,
        ExcludePreset::Deps => DEPS_DIRS,
        ExcludePreset::Build => BUILD_DIRS,
        ExcludePreset::Cache => CACHE_DIRS,
        _ => &[],
    }
}

/// Returns the names of the presets.
pub(super) fn preset_list(presets: &[ExcludePreset]) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = presets
        .iter()
        .flat_map(|preset| preset_names(*preset).iter().copied())
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Whether a preset excludes the entry. Presets name directories; the only
/// file they exclude is a `.git` file under the `vcs` preset.
pub(super) fn excluded_by_preset(presets: &[&str], name: &OsStr, is_dir: bool) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    if !presets.contains(&name) {
        return false;
    }
    is_dir || name == GIT_DIR
}

/// Whether an entry is hidden: its name starts with `.`, or, on Windows, it
/// carries the hidden attribute.
pub(super) fn is_hidden(name: &OsStr, meta: Option<&FileMeta>) -> bool {
    if name.as_encoded_bytes().first() == Some(&b'.') {
        return true;
    }
    cfg!(windows)
        && meta.is_some_and(|meta| meta.windows_attributes & WINDOWS_HIDDEN_ATTRIBUTE != 0)
}

/// Whether reading metadata is needed to decide [`is_hidden`].
pub(super) fn hidden_needs_metadata(hidden: bool) -> bool {
    !hidden && cfg!(windows)
}

/// Reports whether the kind matches the filter.
pub(super) fn kind_matches(filter: KindFilter, kind: FileKind, target: Option<FileKind>) -> bool {
    let is_link = matches!(kind, FileKind::Symlink | FileKind::Junction);
    let effective = target.unwrap_or(kind);
    match filter {
        KindFilter::File => effective == FileKind::File,
        KindFilter::Directory => effective == FileKind::Directory,
        KindFilter::Link => is_link && target.is_none(),
        KindFilter::Any => true,
    }
}

/// Compiles glob patterns into one set: `*` and `?` do not match `/`, `\`
/// escapes, letter case as `case_sensitive`. Patterns are compiled in NFC,
/// the form [`glob_matches`] gives the paths.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` for a pattern that is not valid; `found`
/// holds the pattern as given.
pub(crate) fn compile_globs(patterns: &[String], case_sensitive: bool) -> Result<Option<GlobSet>> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let composed = nfc_text(pattern);
        let glob = GlobBuilder::new(&composed)
            .literal_separator(true)
            .backslash_escape(true)
            .case_insensitive(!case_sensitive)
            .build()
            .map_err(|error| invalid_pattern("glob", pattern, &error.kind().to_string()))?;
        builder.add(glob);
    }
    builder
        .build()
        .map(Some)
        .map_err(|error| invalid_pattern("glob", &patterns.join(", "), &error.to_string()))
}

/// Compiles exclusion patterns into one matcher rooted at the empty path, so
/// that it matches paths relative to any root. Patterns are compiled in NFC,
/// the form [`excluded_by_patterns`] gives the paths.
pub(super) fn compile_exclude(
    patterns: &[String],
    case_sensitive: bool,
) -> Result<Option<Gitignore>> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GitignoreBuilder::new("");
    builder
        .case_insensitive(!case_sensitive)
        .map_err(|error| invalid_pattern("exclude pattern", "", &error.to_string()))?;
    for pattern in patterns {
        builder
            .add_line(None, &nfc_text(pattern))
            .map_err(|error| invalid_pattern("exclude pattern", pattern, &error.to_string()))?;
    }
    builder.build().map(Some).map_err(|error| {
        invalid_pattern("exclude pattern", &patterns.join(", "), &error.to_string())
    })
}

/// Whether an exclusion pattern excludes the relative path, compared in NFC.
pub(super) fn excluded_by_patterns(
    exclude: Option<&Gitignore>,
    relative: &Path,
    is_dir: bool,
) -> bool {
    exclude.is_some_and(|matcher| matcher.matched(&*nfc_path(relative), is_dir).is_ignore())
}

/// Whether the relative path matches one of the globs, compared in NFC;
/// `None` matches every path.
pub(crate) fn glob_matches(globs: Option<&GlobSet>, relative: &Path) -> bool {
    globs.is_none_or(|set| {
        let composed = nfc_path(relative);
        set.is_match_candidate(&Candidate::new(&*composed))
    })
}

/// Text in Unicode normalization form C; borrowed when already composed.
pub(super) fn nfc_text(text: &str) -> Cow<'_, str> {
    if is_nfc(text) {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(text.nfc().collect())
    }
}

/// Path in Unicode normalization form C, so that names stored decomposed,
/// as on macOS volumes, match patterns written composed. A path that is not
/// valid Unicode is returned unchanged.
pub(super) fn nfc_path(path: &Path) -> Cow<'_, Path> {
    match path.to_str() {
        Some(text) if !is_nfc(text) => Cow::Owned(PathBuf::from(text.nfc().collect::<String>())),
        _ => Cow::Borrowed(path),
    }
}

/// Builds the error of an invalid pattern.
fn invalid_pattern(what: &str, pattern: &str, reason: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("{what} `{pattern}` is not valid: {reason}"),
    )
    .with_found(pattern)
}

#[cfg(test)]
#[path = "tests/filter.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
