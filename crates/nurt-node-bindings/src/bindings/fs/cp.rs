// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/cp.rs
// Responsibility:   The native part of fs.cp and fs.cpSync: path checks and recursive copy.
// Dependencies:     std, crate::bindings::fs::{plan, ops, errmap}
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The native part of `fs.cp` and `fs.cpSync`.
//!
//! `cpSyncCheckPaths` validates the pair of paths, `cpSyncOverrideFile`
//! replaces one file, and `cpSyncCopyDir` and `CpDirJob` copy a tree. A tree
//! copy is planned first as a list of [`Step`] values and run as one change,
//! so the log records one entry for the whole copy. The times of the
//! copies are set after the change, because a file that does not exist yet
//! cannot be a target of a change of attributes.

use std::path::{Path, PathBuf};

use nurt_contracts::fs::LinkKind;

use super::constants::{UV_DIRENT_DIR, UV_DIRENT_FILE, UV_DIRENT_LINK};
use super::errmap::{FsFailure, OpResult, named, uv_failure, uv_failure2};
use super::fdio;
use super::ops::{Reply, mkdir_all, scan_dir, text_of};
use super::plan::{self, Step};
use crate::uv;

/// Options of a tree copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyOptions {
    /// Overwrite files that exist.
    pub force: bool,
    /// Copy what a link points to instead of the link.
    pub dereference: bool,
    /// Fail when a file exists and `force` is false.
    pub error_on_exist: bool,
    /// Keep the text of relative links instead of resolving it.
    pub verbatim_symlinks: bool,
    /// Give the copies the times of the sources.
    pub preserve_timestamps: bool,
    /// The destination did not exist when the call started: nothing that is
    /// already there is overwritten, and special files are reported.
    pub fresh_destination: bool,
    /// `COPYFILE_*` flags for the copy of a file.
    pub copyfile_flags: i32,
}

/// Builds the failure of a copy with the code.
fn cp_error(code: &str, message: String) -> FsFailure {
    FsFailure::coded(code, message)
}

/// Returns the metadata of the path, following links when requested.
fn stat_of(path: &Path, follow: bool) -> std::io::Result<std::fs::Metadata> {
    if follow {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    }
}

/// Reports whether the two paths are the same file.
fn same_file(left: &Path, right: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (std::fs::metadata(left), std::fs::metadata(right)) {
            return a.dev() == b.dev() && a.ino() == b.ino();
        }
        false
    }
    #[cfg(not(unix))]
    {
        match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }
}

/// `cpSyncCheckPaths`: validates the pair of paths of `cpSync` and creates
/// the parent directory of the destination.
pub fn check_paths(src: &Path, dest: &Path, dereference: bool, recursive: bool) -> OpResult<()> {
    let syscall = if dereference { "stat" } else { "lstat" };
    let src_meta = stat_of(src, !dereference)
        .map_err(|error| uv_failure(uv::from_io_error(&error), syscall, &text_of(src)))?;
    let dest_meta = stat_of(dest, dereference).ok();
    let src_is_dir = src_meta.is_dir() || (dereference && src_meta.file_type().is_symlink());
    let src_text = text_of(src);
    let dest_text = text_of(dest);

    if let Some(dest_meta) = &dest_meta {
        if same_file(src, dest) {
            return Err(cp_error(
                "ERR_FS_CP_EINVAL",
                format!("src and dest cannot be the same {dest_text}"),
            ));
        }
        if src_is_dir && !dest_meta.is_dir() {
            return Err(cp_error(
                "ERR_FS_CP_DIR_TO_NON_DIR",
                format!("Cannot overwrite non-directory {dest_text} with directory {src_text}"),
            ));
        }
        if !src_is_dir && dest_meta.is_dir() {
            return Err(cp_error(
                "ERR_FS_CP_NON_DIR_TO_DIR",
                format!("Cannot overwrite directory {dest_text} with non-directory {src_text}"),
            ));
        }
    }

    let mut with_separator = src_text.clone();
    if !with_separator.ends_with(std::path::MAIN_SEPARATOR) {
        with_separator.push(std::path::MAIN_SEPARATOR);
    }
    if src_is_dir && dest_text.starts_with(&with_separator) {
        return Err(cp_error(
            "ERR_FS_CP_EINVAL",
            format!("Cannot copy {with_separator} to a subdirectory of self {dest_text}"),
        ));
    }
    let mut ancestor = dest.parent().map(Path::to_path_buf);
    while let Some(parent) = ancestor {
        if parent.as_os_str().is_empty() || parent.parent().is_none() {
            break;
        }
        if src.parent() == Some(parent.as_path()) {
            break;
        }
        if same_file(src, &parent) {
            return Err(cp_error(
                "ERR_FS_CP_EINVAL",
                format!("Cannot copy {with_separator} to a subdirectory of self {dest_text}"),
            ));
        }
        ancestor = parent.parent().map(Path::to_path_buf);
    }
    if src_is_dir && !recursive {
        return Err(cp_error(
            "ERR_FS_EISDIR",
            format!("Recursive option not enabled, cannot copy a directory: {with_separator}"),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        let kind = src_meta.file_type();
        if kind.is_socket() {
            return Err(cp_error(
                "ERR_FS_CP_SOCKET",
                format!("Cannot copy a socket file: {dest_text}"),
            ));
        }
        if kind.is_fifo() {
            return Err(cp_error(
                "ERR_FS_CP_FIFO_PIPE",
                format!("Cannot copy a FIFO pipe: {dest_text}"),
            ));
        }
    }
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty() && !parent.exists() {
            mkdir_all(parent, 0o777).ok();
        }
    Ok(())
}

/// Returns the access and modification times of the path.
fn source_times(path: &Path) -> Option<(f64, f64)> {
    let meta = std::fs::metadata(path).ok()?;
    let seconds = |time: std::io::Result<std::time::SystemTime>| -> f64 {
        match time.map(|value| value.duration_since(std::time::UNIX_EPOCH)) {
            Ok(Ok(after)) => after.as_secs_f64(),
            _ => 0.0,
        }
    };
    Some((seconds(meta.accessed()), seconds(meta.modified())))
}

/// Copies the times of the sources to the destinations.
fn copy_times(pairs: &[(PathBuf, PathBuf)]) -> OpResult<()> {
    for (src, dest) in pairs {
        if let Some((atime, mtime)) = source_times(src) {
            fdio::utimes_at(dest, atime, mtime, true)
                .map_err(|error| uv_failure(uv::from_io_error(&error), "utime", &text_of(dest)))?;
        }
    }
    Ok(())
}

/// `cpSyncOverrideFile`: replaces the destination file by a copy of the
/// source.
pub fn override_file(
    src: &Path,
    dest: &Path,
    mode: i32,
    preserve_timestamps: bool,
) -> OpResult<()> {
    plan::execute(
        "cp",
        vec![Step::CopyFile {
            src: src.to_path_buf(),
            dst: dest.to_path_buf(),
            mode: mode & !1,
        }],
    )
    .map_err(|errno| uv_failure2(errno, "cp", &text_of(src), &text_of(dest)))?;
    if preserve_timestamps {
        copy_times(&[(src.to_path_buf(), dest.to_path_buf())])?;
    }
    Ok(())
}

/// What a copy of a tree is going to do.
#[derive(Default)]
struct CopyPlan {
    /// Entries that are removed first, as a change of their own: a link or
    /// a file cannot be declared twice in one change.
    clear: Vec<Step>,
    /// The change that creates the copy.
    steps: Vec<Step>,
    /// Pairs of the source and the copy whose times are set at the end.
    times: Vec<(PathBuf, PathBuf)>,
}

enum Issue {
    Failure(FsFailure),
    Special { kind: &'static str, path: PathBuf },
}

/// Plans the copy of an entry.
fn plan_entry(
    src: &Path,
    dest: &Path,
    options: &CopyOptions,
    plan: &mut CopyPlan,
) -> Result<(), Issue> {
    let meta = stat_of(src, options.dereference).map_err(|error| {
        Issue::Failure(uv_failure(
            uv::from_io_error(&error),
            if options.dereference { "stat" } else { "lstat" },
            &text_of(src),
        ))
    })?;
    let kind = meta.file_type();
    if kind.is_dir() {
        return plan_directory(src, dest, options, plan);
    }
    if kind.is_symlink() {
        return plan_link(src, dest, options, plan);
    }
    if kind.is_file() {
        return plan_file(src, dest, options, plan);
    }
    if options.fresh_destination {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileTypeExt;
            let name = if kind.is_socket() {
                "socket"
            } else if kind.is_fifo() {
                "fifo"
            } else {
                "unknown"
            };
            return Err(Issue::Special {
                kind: name,
                path: dest.to_path_buf(),
            });
        }
        #[cfg(not(unix))]
        {
            return Err(Issue::Special {
                kind: "unknown",
                path: dest.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// Plans the copy of a file.
fn plan_file(
    src: &Path,
    dest: &Path,
    options: &CopyOptions,
    plan: &mut CopyPlan,
) -> Result<(), Issue> {
    let exists = std::fs::symlink_metadata(dest).is_ok();
    if exists && !options.fresh_destination && !options.force {
        if options.error_on_exist {
            return Err(Issue::Failure(cp_error(
                "ERR_FS_CP_EEXIST",
                format!(
                    "Target already exists: cp returned EEXIST ({} already exists) {}",
                    text_of(dest),
                    text_of(dest)
                ),
            )));
        }
        return Ok(());
    }
    let exclusive = options.fresh_destination || !exists;
    let mode = if exclusive {
        options.copyfile_flags | 1
    } else {
        options.copyfile_flags & !1
    };
    plan.steps.push(Step::CopyFile {
        src: src.to_path_buf(),
        dst: dest.to_path_buf(),
        mode,
    });
    if options.preserve_timestamps {
        plan.times.push((src.to_path_buf(), dest.to_path_buf()));
    }
    Ok(())
}

/// Plans the copy of a link.
fn plan_link(
    src: &Path,
    dest: &Path,
    options: &CopyOptions,
    plan: &mut CopyPlan,
) -> Result<(), Issue> {
    let stored = std::fs::read_link(src).map_err(|error| {
        Issue::Failure(uv_failure(
            uv::from_io_error(&error),
            "readlink",
            &text_of(src),
        ))
    })?;
    let target = if !options.verbatim_symlinks && stored.is_relative() {
        let base = src.parent().unwrap_or_else(|| Path::new("."));
        plan::absolute_path(&base.join(&stored)).unwrap_or(stored)
    } else {
        stored
    };
    if std::fs::symlink_metadata(dest).is_ok() {
        if options.fresh_destination {
            return Err(Issue::Failure(uv_failure(
                named("EEXIST"),
                "symlink",
                &text_of(dest),
            )));
        }
        plan.clear.push(Step::RemoveFile {
            path: dest.to_path_buf(),
        });
    }
    let kind = if std::fs::metadata(src).is_ok_and(|meta| meta.is_dir()) {
        LinkKind::SymlinkDirectory
    } else {
        LinkKind::SymlinkFile
    };
    plan.steps.push(Step::Symlink {
        target,
        link: dest.to_path_buf(),
        kind,
    });
    Ok(())
}

/// Plans the copy of a directory.
fn plan_directory(
    src: &Path,
    dest: &Path,
    options: &CopyOptions,
    plan: &mut CopyPlan,
) -> Result<(), Issue> {
    let existed = std::fs::metadata(dest).is_ok_and(|meta| meta.is_dir());
    if !existed {
        #[cfg(unix)]
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(src)
                .map(|meta| meta.permissions().mode() & 0o7777)
                .unwrap_or(0o777)
                | 0o700
        };
        #[cfg(not(unix))]
        let mode = 0o777;
        plan.steps.push(Step::Mkdir {
            path: dest.to_path_buf(),
            mode,
        });
    }
    let entries = scan_dir(src).map_err(|error| {
        Issue::Failure(uv_failure(
            uv::from_io_error(&error),
            "scandir",
            &text_of(src),
        ))
    })?;
    for (name, kind) in entries {
        let name_path = super::codec::path_from_bytes(name);
        let child_src = src.join(&name_path);
        let child_dest = dest.join(&name_path);
        let known = matches!(kind, UV_DIRENT_DIR | UV_DIRENT_FILE | UV_DIRENT_LINK);
        if !known && !options.fresh_destination {
            continue;
        }
        plan_entry(&child_src, &child_dest, options, plan)?;
    }
    if options.preserve_timestamps {
        plan.times.push((src.to_path_buf(), dest.to_path_buf()));
    }
    Ok(())
}

/// Copies a tree: `cpSyncCopyDir` and `CpDirJob`. A special file in a fresh
/// destination is reported as a [`Reply::CopySpecial`] and nothing is
/// copied.
pub fn copy_tree(src: &Path, dest: &Path, options: &CopyOptions) -> OpResult<Reply> {
    let mut plan = CopyPlan::default();
    match plan_directory(src, dest, options, &mut plan) {
        Ok(()) => {}
        Err(Issue::Failure(failure)) => return Err(failure),
        Err(Issue::Special { kind, path }) => {
            return Ok(Reply::CopySpecial {
                kind,
                path: text_of(&path),
            });
        }
    }
    if !plan.clear.is_empty() {
        let clear = std::mem::take(&mut plan.clear);
        plan::execute("cp", clear).map_err(|errno| uv_failure(errno, "cp", &text_of(dest)))?;
    }
    plan::execute("cp", std::mem::take(&mut plan.steps))
        .map_err(|errno| uv_failure(errno, "cp", &text_of(dest)))?;
    copy_times(&plan.times)?;
    Ok(Reply::Undefined)
}

#[cfg(test)]
mod tests {
    use super::{CopyOptions, check_paths, copy_tree};

    /// Builds the options of a copy for the tests.
    fn options() -> CopyOptions {
        CopyOptions {
            force: true,
            dereference: false,
            error_on_exist: false,
            verbatim_symlinks: false,
            preserve_timestamps: false,
            fresh_destination: false,
            copyfile_flags: 0,
        }
    }

    /// Covers the case: a directory cannot be copied into itself.
    #[test]
    fn a_directory_cannot_be_copied_into_itself() {
        let root = tempfile::tempdir().expect("temporary directory");
        let src = root.path().join("tree");
        std::fs::create_dir(&src).expect("source directory");
        let inside = src.join("inner");
        let failure = check_paths(&src, &inside, false, true).expect_err("must refuse");
        assert_eq!(failure.code(), "ERR_FS_CP_EINVAL");
    }

    /// Covers the case: a tree is copied with its files.
    #[test]
    fn a_tree_is_copied_with_its_files() {
        let root = tempfile::tempdir().expect("temporary directory");
        let src = root.path().join("src");
        std::fs::create_dir_all(src.join("sub")).expect("source tree");
        std::fs::write(src.join("a.txt"), b"alpha").expect("file");
        std::fs::write(src.join("sub").join("b.txt"), b"beta").expect("file");
        let dest = root.path().join("dest");
        copy_tree(&src, &dest, &options()).expect("copy");
        assert_eq!(
            std::fs::read(dest.join("a.txt")).expect("copy of a"),
            b"alpha"
        );
        assert_eq!(
            std::fs::read(dest.join("sub").join("b.txt")).expect("copy of b"),
            b"beta"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
