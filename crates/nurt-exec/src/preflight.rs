// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::preflight
// Responsibility:   Checks of all targets of a file operation before the first change.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Checks of all targets of a file operation before the first change.
//!
//! [`check`] looks at every declared target once and collects every problem it
//! finds: an invalid path, a path that is too long, a missing or existing
//! target, a target of the wrong kind, a directory that cannot be written, a
//! read-only attribute, a file held by another process and a target that
//! changed since the state the operation expects. [`into_error`] turns the
//! complete list into one error, so that a caller learns about all problems
//! with one call and not one after another.

use std::collections::{HashMap, HashSet};

use nurt_contracts::env::PathStyle;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::fs::{AbsPath, FileKind, FileMeta, Follow, Fs, FsErrorKind};
use nurt_contracts::log::{Expect, TargetAction, TargetPath, TargetSpec, conflict_error};
use serde_json::json;

/// Longest name of one path component, in bytes on POSIX systems and in UTF-16
/// code units on Windows.
const MAX_NAME_UNITS: usize = 255;

/// Longest path of the extended-length form on Windows, in UTF-16 code units.
const MAX_WINDOWS_PATH_UNITS: usize = 32_767;

/// `FILE_ATTRIBUTE_READONLY`.
const WINDOWS_READ_ONLY: u32 = 0x1;

/// Characters that Windows does not allow in a name, besides the control
/// characters and the colon (which names an alternate data stream).
const WINDOWS_FORBIDDEN: &[char] = &['<', '>', '"', '|', '?', '*'];

/// Number of targets up to which the holders of a file are looked up on
/// Windows; the lookup is costly for large operations.
const HOLDERS_LIMIT: usize = 64;

/// One problem found before the operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Finding {
    /// Code the problem has when it is reported alone.
    pub(crate) code: ErrorCode,
    /// Stable name of the problem, for example `missing` or `read_only`.
    pub(crate) problem: &'static str,
    /// Target concerned, in the text form of the report.
    pub(crate) path: String,
    /// Description of the problem with the target.
    pub(crate) message: String,
}

impl Finding {
    /// Creates the finding with the code, the problem, the path and the message.
    fn new(code: ErrorCode, problem: &'static str, path: &AbsPath, message: String) -> Self {
        Self {
            code,
            problem,
            path: path.to_language_string(),
            message,
        }
    }

    /// Reports whether the finding describes a conflict.
    fn is_conflict(&self) -> bool {
        self.problem == CONFLICT
    }
}

/// Name of the problem of a target that differs from the expected state.
const CONFLICT: &str = "conflict";

/// What is known about the parent directory of a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Parent {
    Writable,
    NotWritable,
    Missing,
    NotDirectory,
    Unknown,
}

/// Looks at all `specs` and returns every problem found, in the order of the
/// targets. An empty list means the operation may start.
pub(crate) fn check(fs: &dyn Fs, style: PathStyle, specs: &[TargetSpec]) -> Vec<Finding> {
    let mut checker = Checker {
        fs,
        style,
        creates: created_paths(specs),
        parents: HashMap::new(),
        look_up_holders: specs.len() <= HOLDERS_LIMIT,
        findings: Vec::new(),
    };
    for spec in specs {
        if let TargetPath::Fs(path) = &spec.path {
            checker.target(spec, path);
        }
    }
    checker.findings
}

/// Paths that the declared targets create, so that a missing parent that is
/// created by the same operation is not reported.
fn created_paths(specs: &[TargetSpec]) -> HashSet<AbsPath> {
    specs
        .iter()
        .filter(|spec| matches!(spec.action, TargetAction::Create | TargetAction::CreateTree))
        .filter_map(|spec| match &spec.path {
            TargetPath::Fs(path) => Some(path.clone()),
            TargetPath::Provider(_) => None,
        })
        .collect()
}

/// The error that reports `findings`; `findings` must not be empty.
///
/// A list of conflicts only is the conflict error of
/// [`nurt_contracts::log::conflict_error`]. A single other problem keeps
/// its own code. Several problems of different kinds are one error whose code
/// is the one of the most serious problem and whose detail `problems` lists
/// every problem with its code, name, path and description.
pub(crate) fn into_error(findings: &[Finding]) -> Error {
    if findings.iter().all(Finding::is_conflict) {
        let paths: Vec<String> = findings.iter().map(|f| f.path.clone()).collect();
        return conflict_error(&paths);
    }
    let Some(lead) = findings.iter().min_by_key(|finding| rank(finding.code)) else {
        return Error::new(
            ErrorCode::Internal,
            "the operation was refused without a finding",
        );
    };
    let list: Vec<String> = findings
        .iter()
        .map(|finding| format!("{} ({})", finding.message, finding.code))
        .collect();
    let message = if findings.len() == 1 {
        lead.message.clone()
    } else {
        format!(
            "{} problems found before the operation started and nothing was changed: {}",
            findings.len(),
            list.join("; ")
        )
    };
    let paths: Vec<&str> = findings.iter().map(|f| f.path.as_str()).collect();
    let problems: Vec<_> = findings
        .iter()
        .map(|finding| {
            json!({
                "code": finding.code.as_str(),
                "problem": finding.problem,
                "path": finding.path,
                "message": finding.message,
            })
        })
        .collect();
    let mut error = Error::new(lead.code, message)
        .with_problem(lead.problem)
        .with_found(paths.join(", "))
        .with_detail("problems", json!(problems))
        .with_effect_applied(false);
    if findings.iter().any(Finding::is_conflict) {
        error = error.with_detail("override", json!("NURT_CONFLICT=force"));
    }
    error
}

/// Order in which the codes of several problems are considered for the code
/// of the error: the problem that most plainly stops the operation first.
fn rank(code: ErrorCode) -> u8 {
    match code {
        ErrorCode::Permission => 0,
        ErrorCode::NotFound => 1,
        ErrorCode::Exists => 2,
        ErrorCode::InUse => 3,
        ErrorCode::InvalidValue => 4,
        ErrorCode::Stale => 5,
        _ => 6,
    }
}

struct Checker<'a> {
    fs: &'a dyn Fs,
    style: PathStyle,
    creates: HashSet<AbsPath>,
    parents: HashMap<AbsPath, Parent>,
    look_up_holders: bool,
    findings: Vec<Finding>,
}

impl Checker<'_> {
    /// Checks the target of the specification.
    fn target(&mut self, spec: &TargetSpec, path: &AbsPath) {
        if !self.path(path) {
            return;
        }
        if let TargetAction::Rename { to, replace } = &spec.action
            && self.path(to)
        {
            self.destination(to, *replace);
        }
        let meta = match self.fs.metadata(path, Follow::NoFollow) {
            Ok(meta) => Some(meta),
            Err(error)
                if matches!(
                    error.kind,
                    FsErrorKind::NotFound | FsErrorKind::NotADirectory
                ) =>
            {
                None
            }
            Err(error) => {
                self.findings.push(Finding::new(
                    Error::from(error.clone()).code(),
                    "unreadable",
                    path,
                    format!(
                        "{} cannot be examined ({})",
                        display(path),
                        error.kind.as_str()
                    ),
                ));
                return;
            }
        };
        self.state(spec, path, meta.as_ref());
        self.parent(spec, path);
        if let Some(meta) = &meta {
            self.attributes(spec, path, meta);
            self.holders(spec, path);
        }
        self.expectation(spec, path, meta.as_ref());
    }

    /// Checks the spelling and the length of `path`; false when the path is
    /// unusable and further checks of the target would only repeat the error.
    fn path(&mut self, path: &AbsPath) -> bool {
        let before = self.findings.len();
        let text = path.to_language_string();
        if text.contains('\0') {
            self.invalid(path, "invalid_path", "contains a NUL character".to_owned());
        }
        let windows = self.style == PathStyle::Windows;
        if windows && text.encode_utf16().count() > MAX_WINDOWS_PATH_UNITS {
            self.invalid(
                path,
                "path_too_long",
                format!("is longer than {MAX_WINDOWS_PATH_UNITS} UTF-16 code units"),
            );
        }
        for name in path.as_path().components().filter_map(|part| match part {
            std::path::Component::Normal(name) => Some(name),
            _ => None,
        }) {
            let name = name.to_string_lossy();
            let units = if windows {
                name.encode_utf16().count()
            } else {
                name.len()
            };
            if units > MAX_NAME_UNITS {
                self.invalid(
                    path,
                    "name_too_long",
                    format!(
                        "has a name longer than {MAX_NAME_UNITS}: `{}`",
                        shorten(&name)
                    ),
                );
            }
            if windows && let Some(bad) = name.chars().find(|c| is_windows_forbidden(*c)) {
                self.invalid(
                    path,
                    "invalid_name",
                    format!("has the character {bad:?} that Windows does not allow in a name"),
                );
            }
        }
        self.findings.len() == before
    }

    /// Records the finding of an invalid target.
    fn invalid(&mut self, path: &AbsPath, problem: &'static str, what: String) {
        self.findings.push(Finding::new(
            ErrorCode::InvalidValue,
            problem,
            path,
            format!("the path {} {what}", display(path)),
        ));
    }

    /// Existence and kind of the target against the declared action.
    fn state(&mut self, spec: &TargetSpec, path: &AbsPath, meta: Option<&FileMeta>) {
        let finding = match (&spec.action, meta) {
            (TargetAction::Create | TargetAction::CreateTree, Some(_)) => Some((
                ErrorCode::Exists,
                "exists",
                format!("{} already exists", display(path)),
            )),
            (
                TargetAction::Delete
                | TargetAction::Truncate
                | TargetAction::Attributes
                | TargetAction::Append
                | TargetAction::Rename { .. },
                None,
            ) => Some((
                ErrorCode::NotFound,
                "missing",
                format!("{} does not exist", display(path)),
            )),
            (TargetAction::Modify | TargetAction::Append | TargetAction::Truncate, Some(meta))
                if meta.kind == FileKind::Directory =>
            {
                Some((
                    ErrorCode::InvalidValue,
                    "is_directory",
                    format!("{} is a directory, a file is expected", display(path)),
                ))
            }
            _ => None,
        };
        if let Some((code, problem, message)) = finding {
            self.findings
                .push(Finding::new(code, problem, path, message));
        }
    }

    /// Checks the destination of a move or a copy.
    fn destination(&mut self, to: &AbsPath, replace: bool) {
        if !replace && self.fs.metadata(to, Follow::NoFollow).is_ok() {
            self.findings.push(Finding::new(
                ErrorCode::Exists,
                "destination_exists",
                to,
                format!("the destination {} already exists", display(to)),
            ));
        }
        self.parent_of(to, "destination");
    }

    /// The directory that holds the target must exist and be writable when
    /// the operation changes the directory entry.
    fn parent(&mut self, spec: &TargetSpec, path: &AbsPath) {
        let changes_entry = matches!(
            spec.action,
            TargetAction::Create
                | TargetAction::CreateTree
                | TargetAction::Modify
                | TargetAction::Delete
                | TargetAction::Replace
                | TargetAction::Rename { .. }
                | TargetAction::Link
        );
        if changes_entry {
            self.parent_of(path, "target");
        }
    }

    /// Checks the parent directory of the path for the role.
    fn parent_of(&mut self, path: &AbsPath, role: &str) {
        let Some(parent) = path.parent() else {
            return;
        };
        let state = match self.parents.get(&parent) {
            Some(state) => *state,
            None => {
                let state = self.parent_state(&parent);
                self.parents.insert(parent.clone(), state);
                state
            }
        };
        let (code, problem, message) = match state {
            Parent::Writable | Parent::Unknown => return,
            Parent::NotWritable if self.fs.volume(&parent).is_ok_and(|volume| volume.read_only) => {
                (
                    ErrorCode::Permission,
                    "parent_not_writable",
                    format!(
                        "the directory {} of the {role} is on a read-only volume, so nothing can be changed there",
                        display(&parent)
                    ),
                )
            }
            Parent::NotWritable => (
                ErrorCode::Permission,
                "parent_not_writable",
                format!(
                    "the directory {} of the {role} is not writable",
                    display(&parent)
                ),
            ),
            Parent::NotDirectory => (
                ErrorCode::InvalidValue,
                "parent_not_directory",
                format!("{} is not a directory", display(&parent)),
            ),
            Parent::Missing if self.is_created(&parent) => return,
            Parent::Missing => (
                ErrorCode::NotFound,
                "parent_missing",
                format!(
                    "the directory {} of the {role} does not exist",
                    display(&parent)
                ),
            ),
        };
        self.findings
            .push(Finding::new(code, problem, path, message));
    }

    /// Returns the state of the parent directory.
    fn parent_state(&self, parent: &AbsPath) -> Parent {
        match self.fs.can_write_dir(parent) {
            Ok(true) => Parent::Writable,
            Ok(false) => Parent::NotWritable,
            Err(error) if error.kind == FsErrorKind::NotFound => Parent::Missing,
            Err(error) if error.kind == FsErrorKind::NotADirectory => Parent::NotDirectory,
            Err(_) => Parent::Unknown,
        }
    }

    /// Whether `dir` or one of its ancestors is created by the operation.
    fn is_created(&self, dir: &AbsPath) -> bool {
        let mut current = Some(dir.clone());
        while let Some(path) = current {
            if self.creates.contains(&path) {
                return true;
            }
            current = path.parent();
        }
        false
    }

    /// The read-only attribute of Windows stops a change of the entry.
    fn attributes(&mut self, spec: &TargetSpec, path: &AbsPath, meta: &FileMeta) {
        let changes_content = matches!(
            spec.action,
            TargetAction::Modify
                | TargetAction::Append
                | TargetAction::Truncate
                | TargetAction::Delete
                | TargetAction::Replace
                | TargetAction::Rename { .. }
        );
        if changes_content && meta.windows_attributes & WINDOWS_READ_ONLY != 0 {
            self.findings.push(Finding::new(
                ErrorCode::Permission,
                "read_only",
                path,
                format!("{} has the read-only attribute", display(path)),
            ));
        }
    }

    /// A file that another process holds open cannot be replaced on Windows.
    fn holders(&mut self, spec: &TargetSpec, path: &AbsPath) {
        let changes_content = matches!(
            spec.action,
            TargetAction::Modify
                | TargetAction::Delete
                | TargetAction::Replace
                | TargetAction::Rename { .. }
        );
        if self.style != PathStyle::Windows || !self.look_up_holders || !changes_content {
            return;
        }
        if let Ok(holders) = self.fs.holders(path)
            && !holders.is_empty()
        {
            let names: Vec<String> = holders
                .iter()
                .map(|holder| format!("{} ({})", holder.name, holder.pid))
                .collect();
            self.findings.push(Finding::new(
                ErrorCode::InUse,
                "in_use",
                path,
                format!("{} is in use by {}", display(path), names.join(", ")),
            ));
        }
    }

    /// The target against the state the operation expects to find.
    fn expectation(&mut self, spec: &TargetSpec, path: &AbsPath, meta: Option<&FileMeta>) {
        let conflict = match (&spec.expect, meta) {
            (Expect::Unchecked, _) => None,
            (Expect::Absent, Some(_))
                if !matches!(spec.action, TargetAction::Create | TargetAction::CreateTree) =>
            {
                Some("appeared after the operation was planned")
            }
            (Expect::Absent, _) => None,
            (Expect::Etag(_) | Expect::Hash(_), None) => Some("was removed after it was read"),
            (Expect::Etag(expected), Some(meta)) => (!expected.matches(&meta.etag())
                || expected
                    .hash
                    .is_some_and(|hash| self.hash_differs(path, hash)))
            .then_some("changed after it was read"),
            (Expect::Hash(expected), Some(_)) => self
                .hash_differs(path, *expected)
                .then_some("changed after it was read"),
        };
        if let Some(what) = conflict {
            self.findings.push(Finding::new(
                ErrorCode::Stale,
                CONFLICT,
                path,
                format!("{} {what}", display(path)),
            ));
        }
    }

    /// Reports whether the content hash of the path differs from the expected one.
    fn hash_differs(&self, path: &AbsPath, expected: nurt_contracts::fs::ContentHash) -> bool {
        self.fs
            .content_hash(path)
            .is_ok_and(|current| current != expected)
    }
}

/// Returns the path as the text shown in messages.
fn display(path: &AbsPath) -> String {
    path.to_language_string()
}

/// Reports whether the character is forbidden in Windows names.
fn is_windows_forbidden(c: char) -> bool {
    c.is_control() || WINDOWS_FORBIDDEN.contains(&c)
}

/// A name shortened for a message.
fn shorten(name: &str) -> String {
    const KEEP: usize = 24;
    if name.chars().count() <= KEEP {
        return name.to_owned();
    }
    let head: String = name.chars().take(KEEP).collect();
    format!("{head}…")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nurt_contracts::fs::Holder;
    use nurt_contracts::log::FileOp;
    use nurt_testkit::clock::VirtualClock;
    use nurt_testkit::vfs::{VirtualFs, test_path};

    use super::*;

    /// Creates the virtual file system used by the tests.
    fn world() -> Arc<VirtualFs> {
        let fs = Arc::new(VirtualFs::new(Arc::new(VirtualClock::new())));
        fs.create_dir_all(&test_path("/data").unwrap()).unwrap();
        fs
    }

    /// Parses the absolute path for the tests.
    fn abs(text: &str) -> AbsPath {
        test_path(text).unwrap()
    }

    /// Returns the problems named by the findings.
    fn problems(findings: &[Finding]) -> Vec<&str> {
        findings.iter().map(|finding| finding.problem).collect()
    }

    /// Checks the specifications against the file system under the rules of POSIX.
    fn check_posix(fs: &VirtualFs, specs: &[TargetSpec]) -> Vec<Finding> {
        check(fs, PathStyle::Posix, specs)
    }

    /// Covers the case: clean targets have no findings.
    #[test]
    fn clean_targets_have_no_findings() {
        let fs = world();
        fs.write_file(&abs("/data/a.txt"), b"a").unwrap();
        let specs = [
            FileOp::write(abs("/data/a.txt"), Vec::new()).target,
            FileOp::create(abs("/data/b.txt"), Vec::new()).target,
        ];
        assert!(check_posix(&fs, &specs).is_empty());
    }

    /// Covers the case: parent created by the same operation is not missing.
    #[test]
    fn parent_created_by_the_same_operation_is_not_missing() {
        let fs = world();
        let specs = [
            FileOp::create_dir(abs("/data/new"), 0o755).target,
            FileOp::create(abs("/data/new/deep/a.txt"), Vec::new()).target,
        ];
        assert!(check_posix(&fs, &specs).is_empty());
    }

    /// Covers the case: missing parent is reported for every target.
    #[test]
    fn missing_parent_is_reported_for_every_target() {
        let fs = world();
        let specs = [
            FileOp::create(abs("/data/none/a.txt"), Vec::new()).target,
            FileOp::create(abs("/data/none/b.txt"), Vec::new()).target,
        ];
        let findings = check_posix(&fs, &specs);
        assert_eq!(problems(&findings), ["parent_missing", "parent_missing"]);
        assert!(
            findings
                .iter()
                .all(|finding| finding.code == ErrorCode::NotFound)
        );
    }

    /// Covers the case: a directory on a read only volume says so.
    #[test]
    fn a_directory_on_a_read_only_volume_says_so() {
        let fs = world();
        let config = nurt_testkit::vfs::VolumeConfig {
            read_only: true,
            ..nurt_testkit::vfs::VolumeConfig::default()
        };
        fs.add_volume(&abs("/ro"), config).unwrap();
        let specs = [FileOp::create(abs("/ro/a.txt"), Vec::new()).target];
        let findings = check_posix(&fs, &specs);
        assert_eq!(problems(&findings), ["parent_not_writable"]);
        assert!(
            findings[0].message.contains("read-only volume"),
            "{}",
            findings[0].message
        );
        let plain = [FileOp::create(abs("/data/a.txt"), Vec::new()).target];
        assert!(check_posix(&fs, &plain).is_empty());
    }

    /// Covers the case: parent that is a file is reported.
    #[test]
    fn parent_that_is_a_file_is_reported() {
        let fs = world();
        fs.write_file(&abs("/data/file"), b"x").unwrap();
        let specs = [FileOp::create(abs("/data/file/a.txt"), Vec::new()).target];
        assert_eq!(
            problems(&check_posix(&fs, &specs)),
            ["parent_not_directory"]
        );
    }

    /// Covers the case: existing missing and misplaced targets are reported together.
    #[test]
    fn existing_missing_and_misplaced_targets_are_reported_together() {
        let fs = world();
        fs.write_file(&abs("/data/there"), b"x").unwrap();
        fs.create_dir_all(&abs("/data/dir")).unwrap();
        let specs = [
            FileOp::create(abs("/data/there"), Vec::new()).target,
            FileOp::remove(abs("/data/gone")).target,
            FileOp::write(abs("/data/dir"), Vec::new()).target,
        ];
        let findings = check_posix(&fs, &specs);
        assert_eq!(problems(&findings), ["exists", "missing", "is_directory"]);
        let error = into_error(&findings);
        assert_eq!(error.code(), ErrorCode::NotFound);
        assert!(error.message.starts_with("3 problems"), "{error:?}");
        assert_eq!(error.details["problems"].as_array().unwrap().len(), 3);
    }

    /// Covers the case: name longer than the limit is reported with the path checks of the style.
    #[test]
    fn name_longer_than_the_limit_is_reported_with_the_path_checks_of_the_style() {
        let fs = world();
        let long = format!("/data/{}", "n".repeat(256));
        let specs = [FileOp::create(abs(&long), Vec::new()).target];
        assert_eq!(problems(&check_posix(&fs, &specs)), ["name_too_long"]);
        let short = format!("/data/{}", "n".repeat(255));
        let specs = [FileOp::create(abs(&short), Vec::new()).target];
        assert!(check_posix(&fs, &specs).is_empty());
    }

    /// Covers the case: windows rules apply only to the windows style.
    #[test]
    fn windows_rules_apply_only_to_the_windows_style() {
        let fs = world();
        let deep = format!("/data/{}", vec!["d".repeat(200); 200].join("/"));
        let specs = [
            FileOp::create(abs("/data/what?.txt"), Vec::new()).target,
            FileOp::create(abs(&deep), Vec::new()).target,
        ];
        assert!(
            check_posix(&fs, &specs)
                .iter()
                .all(|f| f.problem == "parent_missing")
        );
        let findings = check(&*fs, PathStyle::Windows, &specs);
        assert_eq!(problems(&findings), ["invalid_name", "path_too_long"]);
        assert!(
            findings
                .iter()
                .all(|finding| finding.code == ErrorCode::InvalidValue)
        );
    }

    /// Covers the case: file held by another process is reported on windows.
    #[test]
    fn file_held_by_another_process_is_reported_on_windows() {
        let fs = world();
        let path = abs("/data/held.txt");
        fs.write_file(&path, b"x").unwrap();
        fs.set_holders(
            &path,
            vec![Holder {
                pid: 42,
                name: "editor.exe".to_owned(),
            }],
        );
        let specs = [FileOp::write(path, Vec::new()).target];
        assert!(check_posix(&fs, &specs).is_empty());
        let findings = check(&*fs, PathStyle::Windows, &specs);
        assert_eq!(problems(&findings), ["in_use"]);
        assert!(findings[0].message.contains("editor.exe (42)"));
    }

    /// Covers the case: expected state that no longer holds is a conflict.
    #[test]
    fn expected_state_that_no_longer_holds_is_a_conflict() {
        let fs = world();
        let path = abs("/data/a.txt");
        fs.write_file(&path, b"one").unwrap();
        let tag = fs.etag(&path, Follow::NoFollow).unwrap();
        let hash = fs.content_hash(&path).unwrap();
        let specs = [
            FileOp::write(path.clone(), Vec::new())
                .expecting(Expect::Etag(tag))
                .target,
            FileOp::write(path.clone(), Vec::new())
                .expecting(Expect::Hash(hash))
                .target,
            FileOp::write(path.clone(), Vec::new())
                .expecting(Expect::Absent)
                .target,
        ];
        assert!(problems(&check_posix(&fs, &specs[..2])).is_empty());
        fs.write_file(&path, b"other content").unwrap();
        let findings = check_posix(&fs, &specs);
        assert_eq!(problems(&findings), ["conflict", "conflict", "conflict"]);
        let error = into_error(&findings);
        assert_eq!(error.code(), ErrorCode::Stale);
        assert!(error.message.contains("NURT_CONFLICT=force"), "{error:?}");
    }

    /// Covers the case: removed file is a conflict with its tag.
    #[test]
    fn removed_file_is_a_conflict_with_its_tag() {
        let fs = world();
        let path = abs("/data/a.txt");
        fs.write_file(&path, b"one").unwrap();
        let tag = fs.etag(&path, Follow::NoFollow).unwrap();
        fs.remove_entry(&path).unwrap();
        let specs = [FileOp::write(path, Vec::new())
            .expecting(Expect::Etag(tag))
            .target];
        assert_eq!(problems(&check_posix(&fs, &specs)), ["conflict"]);
    }

    /// Covers the case: code of several problems is the most serious one.
    #[test]
    fn code_of_several_problems_is_the_most_serious_one() {
        let path = abs("/data/a");
        let make = |code, problem| Finding::new(code, problem, &path, format!("{problem} message"));
        let error = into_error(&[
            make(ErrorCode::Exists, "exists"),
            make(ErrorCode::Permission, "read_only"),
            make(ErrorCode::Stale, CONFLICT),
        ]);
        assert_eq!(error.code(), ErrorCode::Permission);
        assert_eq!(error.details["override"], "NURT_CONFLICT=force");
        assert!(error.message.contains("3 problems"));
    }

    /// Covers the case: single problem keeps its message and code.
    #[test]
    fn single_problem_keeps_its_message_and_code() {
        let path = abs("/data/a");
        let finding = Finding::new(ErrorCode::NotFound, "missing", &path, "gone".to_owned());
        let error = into_error(&[finding]);
        assert_eq!(error.code(), ErrorCode::NotFound);
        assert_eq!(error.message, "gone");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
