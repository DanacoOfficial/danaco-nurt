// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::analyze::scope
// Responsibility:   Files covered by an analysis or a formatting run.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Files covered by an analysis or a formatting run.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::services::WalkSpec;
use nurt_contracts::stage::ExecCtx;

/// Directories skipped when no file listing service is available.
const SKIPPED_DIRECTORIES: &[&str] = &[".git", "node_modules", "target", ".venv", "__pycache__"];

/// Files covered by a command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Scope {
    /// Files relative to the project directory, sorted, with forward slashes.
    pub(crate) files: Vec<String>,
    /// The scope is narrower than the project.
    pub(crate) scoped: bool,
    /// Remarks for the report.
    pub(crate) notes: Vec<String>,
}

impl Scope {
    /// Extensions of the files in scope, lowercase and without the period.
    pub(crate) fn extensions(&self) -> BTreeSet<String> {
        self.files
            .iter()
            .filter_map(|file| extension_of(file))
            .collect()
    }

    /// Files in scope with one of `extensions`.
    pub(crate) fn with_extensions(&self, extensions: &[&str]) -> Vec<String> {
        self.files
            .iter()
            .filter(|file| extension_of(file).is_some_and(|ext| extensions.contains(&ext.as_str())))
            .cloned()
            .collect()
    }
}

/// Lowercase extension of a file name.
pub(crate) fn extension_of(file: &str) -> Option<String> {
    let name = file.rsplit('/').next().unwrap_or(file);
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| ext.to_ascii_lowercase())
}

/// Resolves the files covered by the paths of a command.
///
/// # Errors
///
/// Fails with `E_EXTERNAL_MISSING` when `changed_only` is set and no
/// repository query service is registered.
pub(crate) fn resolve(
    ctx: &ExecCtx,
    dir: &Path,
    paths: &[String],
    changed_only: bool,
) -> Result<Scope> {
    let mut scope = Scope {
        files: list_files(ctx, dir),
        ..Scope::default()
    };
    let targets: Vec<Target> = paths.iter().map(|path| target(dir, path)).collect();
    let whole_project = targets
        .iter()
        .any(|target| matches!(target, Target::Project));
    if !targets.is_empty() && !whole_project {
        let wanted: Vec<&str> = targets
            .iter()
            .filter_map(|target| match target {
                Target::Inside(path) => Some(path.as_str()),
                _ => None,
            })
            .collect();
        scope.files.retain(|file| {
            wanted
                .iter()
                .any(|path| file == path || file.starts_with(&format!("{path}/")))
        });
        scope.scoped = true;
    }
    if changed_only {
        restrict_to_changed(ctx, dir, &mut scope)?;
    }
    Ok(scope)
}

/// Checks that every path from the root lies inside the project directory.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE`, naming the path and the directory, for the
/// first path from the root outside `dir`.
pub(crate) fn ensure_inside(dir: &Path, paths: &[String]) -> Result<()> {
    match paths
        .iter()
        .find(|path| matches!(target(dir, path), Target::Elsewhere))
    {
        Some(path) => Err(Error::new(
            ErrorCode::InvalidValue,
            format!("{path} is outside the project directory {}", dir.display()),
        )
        .with_problem("every path of the command must lie inside the project directory")
        .with_fix("give the paths of one project, or the call parameter base with the directory that holds them")),
        None => Ok(()),
    }
}

/// Restricts the scope to the files that changed.
fn restrict_to_changed(ctx: &ExecCtx, dir: &Path, scope: &mut Scope) -> Result<()> {
    let git = ctx.services().git_query().ok_or_else(|| {
        Error::new(
            ErrorCode::ExternalMissing,
            "changed files are not available",
        )
        .with_problem("no repository query service is registered")
        .with_fix("analyze.check changed_only: false")
    })?;
    let Some(root) = git.repo_root(dir)? else {
        scope.notes.push(
            "changed_only: the directory is not in a repository, the whole scope is used"
                .to_owned(),
        );
        return Ok(());
    };
    // The directory and the root of the repository may be given through
    // links, so a changed file is also tried against their canonical forms.
    let canonical = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let bases = [dir.to_owned(), canonical(dir)];
    let roots = [root.clone(), canonical(&root)];
    let changed: BTreeSet<String> = git
        .changed_files(&root, None)?
        .into_iter()
        .filter_map(|file| {
            roots.iter().find_map(|root| {
                let absolute = root.join(&file).to_string_lossy().into_owned();
                bases.iter().find_map(|base| relative(base, &absolute))
            })
        })
        .collect();
    scope.files.retain(|file| changed.contains(file));
    scope.scoped = true;
    Ok(())
}

/// What a path of a command points at.
enum Target {
    /// The project directory itself: every file is in scope.
    Project,
    /// A file or directory of the project, relative to it.
    Inside(String),
    /// A path from the root outside the project: no file of the project is
    /// in scope for it, and it does not widen the scope to the whole project.
    Elsewhere,
}

/// Returns the target of the path.
fn target(dir: &Path, path: &str) -> Target {
    if let Some(inside) = relative(dir, path) {
        return Target::Inside(inside);
    }
    let candidate = Path::new(path);
    if candidate.has_root() && candidate.strip_prefix(dir).is_err() {
        Target::Elsewhere
    } else {
        Target::Project
    }
}

/// Path relative to `dir` with forward slashes; `None` outside the
/// directory.
///
/// A path from the root is never relative to the project: on Windows
/// `/srv/other` has no drive and is not absolute, yet it names a place
/// outside the project, not a directory `srv` of the project.
fn relative(dir: &Path, path: &str) -> Option<String> {
    let candidate = Path::new(path);
    let local = if candidate.has_root() {
        candidate.strip_prefix(dir).ok()?.to_path_buf()
    } else {
        PathBuf::from(path)
    };
    let text = local.to_string_lossy().replace('\\', "/");
    let text = text.trim_start_matches("./").trim_end_matches('/');
    (!text.is_empty() && text != ".").then(|| text.to_owned())
}

/// Lists the files of the directory.
fn list_files(ctx: &ExecCtx, dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = match ctx.files() {
        Some(service) => service
            .walk(&WalkSpec::source_tree(dir))
            .map(|walk| {
                walk.filter_map(|entry| entry.ok())
                    .filter(|entry| !entry.is_dir)
                    .filter_map(|entry| relative(dir, &entry.path.to_string_lossy()))
                    .collect()
            })
            .unwrap_or_default(),
        None => {
            let mut found = Vec::new();
            walk_directory(dir, dir, &mut found);
            found
        }
    };
    files.sort();
    files
}

/// Walks the directory and collects the files.
fn walk_directory(root: &Path, current: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if !SKIPPED_DIRECTORIES.contains(&name.as_str()) {
                walk_directory(root, &path, found);
            }
        } else if let Some(file) = relative(root, &path.to_string_lossy()) {
            found.push(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a path inside the directory or relative is accepted.
    #[test]
    fn a_path_inside_the_directory_or_relative_is_accepted() {
        let dir = Path::new("/srv/app");
        let paths = ["/srv/app/a.py".to_owned(), "src/b.py".to_owned()];
        assert!(ensure_inside(dir, &paths).is_ok());
        assert!(ensure_inside(dir, &[]).is_ok());
    }

    /// Covers the case: an absolute path outside the directory is an error that names both.
    #[test]
    fn an_absolute_path_outside_the_directory_is_an_error_that_names_both() {
        let dir = Path::new("/srv/app");
        let paths = ["/srv/app/a.py".to_owned(), "/srv/other/b.py".to_owned()];
        let error = ensure_inside(dir, &paths).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        let message = &error.data().message;
        assert!(message.contains("/srv/other/b.py"), "{message}");
        assert!(message.contains("/srv/app"), "{message}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
