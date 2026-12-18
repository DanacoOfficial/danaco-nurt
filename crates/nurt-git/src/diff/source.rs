// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::diff::source
// Responsibility:   Repository access for differences and status.
// Dependencies:     bstr, gix, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Repository access for differences and status: opening without external
//! programs, file contents in the form stored by Git, attributes of the
//! difference and the file lists of the compared sides.
//!
//! Filter drivers (`filter.<name>.clean`, `smudge`, `process`) and text
//! conversion programs (`diff.<name>.textconv`) are not run: worktree files
//! are compared after the built-in conversions only (`core.autocrlf`,
//! `core.eol`, `text`, `eol`, `ident`, `working-tree-encoding`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path as StdPath, PathBuf};

use bstr::{BStr, BString, ByteSlice};
use gix::ObjectId;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::ExecCtx;

use crate::repo::GitRepo;

/// Bytes inspected for a NUL byte when deciding whether content is binary.
pub const BINARY_PROBE: usize = 8000;

/// Mode of a regular file.
pub(crate) const MODE_FILE: u32 = 0o100_644;
/// Mode of an executable file.
pub(crate) const MODE_EXECUTABLE: u32 = 0o100_755;
/// Mode of a symbolic link.
pub(crate) const MODE_LINK: u32 = 0o120_000;
/// Mode of a submodule commit.
pub(crate) const MODE_GITLINK: u32 = 0o160_000;

/// Configuration keys of filter drivers that name programs.
const FILTER_PROGRAM_KEYS: [&str; 3] = ["clean", "smudge", "process"];

/// A repository opened for reading, with the notes that the opening raised.
#[derive(Debug)]
pub struct Opened {
    /// The repository.
    pub repo: GitRepo,
    /// Settings that are not applied because they name programs.
    pub notes: Vec<NotableEntry>,
}

/// Opens the repository that contains `path`, searching upwards, and
/// removes the filter driver sections from its in-memory configuration so
/// that no filter program is started.
///
/// The removed drivers are recorded in the repository
/// ([`GitRepo::unrun_filters`]); a [`Reader`] made with [`Reader::for_repo`]
/// notes `filter_not_applied` for the files it reads whose `filter`
/// attribute names one of them, and only for those.
///
/// # Errors
///
/// As [`GitRepo::discover`].
pub fn open_repository(path: &StdPath, ctx: &ExecCtx) -> Result<Opened, Error> {
    let mut repo = GitRepo::discover(path, ctx)?;
    let drivers = strip_filter_drivers(repo.gix_mut())?;
    repo.set_unrun_filters(drivers);
    Ok(Opened {
        repo,
        notes: Vec::new(),
    })
}

/// Removes the filter drivers from the configuration and returns the names
/// of those that name a program, in order.
fn strip_filter_drivers(repo: &mut gix::Repository) -> Result<Vec<String>, Error> {
    let mut drivers = Vec::new();
    let mut snapshot = repo.config_snapshot_mut();
    let ids: Vec<_> = snapshot
        .sections_and_ids_by_name("filter")
        .map(|sections| {
            sections
                .map(|(section, id)| {
                    let names_program = FILTER_PROGRAM_KEYS
                        .iter()
                        .any(|key| section.value(key).is_some());
                    if names_program && let Some(name) = section.header().subsection_name() {
                        drivers.push(name.to_str_lossy().into_owned());
                    }
                    id
                })
                .collect()
        })
        .unwrap_or_default();
    for id in ids {
        snapshot.remove_section_by_id(id);
    }
    snapshot
        .commit()
        .map_err(|error| read_error("configuration", &error))?;
    drivers.sort();
    drivers.dedup();
    Ok(drivers)
}

/// Error of a failed read of repository data.
pub(crate) fn read_error(what: &str, error: &dyn std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::StageFailed,
        format!("cannot read {what}: {error}"),
    )
    .with_problem("read_failed")
}

/// An entry of one side of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Mode in the Git encoding, for example `0o100644`.
    pub mode: u32,
    /// Object of the content; `None` when the content is a worktree file that
    /// must be read.
    pub id: Option<ObjectId>,
}

impl Entry {
    /// The entry is a regular or executable file.
    #[must_use]
    pub fn is_file(&self) -> bool {
        self.mode & 0o170_000 == 0o100_000
    }

    /// The entry is a symbolic link.
    #[must_use]
    pub fn is_link(&self) -> bool {
        self.mode == MODE_LINK
    }
}

/// The mode in six octal digits.
#[must_use]
pub fn mode_text(mode: u32) -> String {
    format!("{mode:06o}")
}

/// Mode of a tree entry.
pub(crate) fn tree_mode(mode: gix::object::tree::EntryMode) -> u32 {
    u32::from(mode.value())
}

/// Mode of an index entry.
pub(crate) fn index_mode(mode: gix::index::entry::Mode) -> u32 {
    mode.bits()
}

/// Files of a tree, sorted by path.
pub(crate) fn tree_files(
    repo: &gix::Repository,
    tree: ObjectId,
) -> Result<BTreeMap<BString, Entry>, Error> {
    let mut files = BTreeMap::new();
    if tree == ObjectId::empty_tree(repo.object_hash()) {
        return Ok(files);
    }
    let tree = repo
        .find_tree(tree)
        .map_err(|error| read_error("tree", &error))?;
    let mut recorder = gix::traverse::tree::Recorder::default();
    tree.traverse()
        .breadthfirst(&mut recorder)
        .map_err(|error| read_error("tree", &error))?;
    for record in recorder.records {
        if record.mode.is_tree() {
            continue;
        }
        files.insert(
            record.filepath,
            Entry {
                mode: tree_mode(record.mode),
                id: Some(record.oid),
            },
        );
    }
    Ok(files)
}

/// Entries of the conflict stages 1 to 3 of each path with a conflict.
pub(crate) type ConflictStages = BTreeMap<BString, [Option<Entry>; 3]>;

/// Stage-0 files of the index, sorted by path, and the paths with conflict
/// stages.
pub(crate) fn index_files(index: &gix::index::State) -> (BTreeMap<BString, Entry>, ConflictStages) {
    let mut files = BTreeMap::new();
    let mut conflicts: ConflictStages = BTreeMap::new();
    for entry in index.entries() {
        let path = entry.path(index).to_owned();
        let side = Entry {
            mode: index_mode(entry.mode),
            id: Some(entry.id),
        };
        match entry.stage_raw() {
            0 => {
                if !entry
                    .flags
                    .contains(gix::index::entry::Flags::INTENT_TO_ADD)
                {
                    files.insert(path, side);
                }
            }
            stage => {
                let slot = conflicts.entry(path).or_default();
                if let Some(cell) = slot.get_mut(stage as usize - 1) {
                    *cell = Some(side);
                }
            }
        }
    }
    (files, conflicts)
}

/// The tree of the commit named by `rev`, or of `HEAD` when `rev` is
/// `None`; the empty tree for an unborn `HEAD`.
///
/// # Errors
///
/// `E_GIT_REVISION` with problem `invalid_syntax`, `not_found` or
/// `not_a_commit`.
pub(crate) fn resolve_tree(repo: &gix::Repository, rev: Option<&str>) -> Result<ObjectId, Error> {
    let Some(rev) = rev else {
        return repo
            .head_tree_id_or_empty()
            .map(gix::Id::detach)
            .map_err(|error| read_error("HEAD", &error));
    };
    if rev.is_empty() || rev.starts_with('-') || rev.chars().any(char::is_control) {
        return Err(revision_error(
            rev,
            "invalid_syntax",
            "is not a valid revision",
        ));
    }
    let id = repo
        .rev_parse_single(rev)
        .map_err(|_| revision_error(rev, "not_found", "does not name a revision"))?;
    let object = id
        .object()
        .map_err(|_| revision_error(rev, "not_found", "does not name a revision"))?;
    let tree = object
        .peel_to_tree()
        .map_err(|_| revision_error(rev, "not_a_commit", "does not name a commit or a tree"))?;
    Ok(tree.id)
}

/// Builds the error that reports a problem with the revision.
fn revision_error(rev: &str, problem: &str, what: &str) -> Error {
    Error::new(
        ErrorCode::GitRevision,
        format!("`{rev}` {what}, use a branch, a tag or a commit"),
    )
    .with_problem(problem)
    .with_found(rev)
}

/// Attribute `diff` of a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffAttr {
    /// Not specified: binary when the content contains a NUL byte.
    Auto,
    /// `-diff` or `binary`: always binary.
    Binary,
    /// `diff`: always text.
    Text,
    /// `diff=<name>`: the driver `diff.<name>.*`.
    Driver(String),
}

/// Reader of file contents and attributes.
pub struct Reader<'r> {
    repo: &'r gix::Repository,
    workdir: Option<PathBuf>,
    pipeline: Option<gix::filter::Pipeline<'r>>,
    index: gix::worktree::IndexPersistedOrInMemory,
    attributes: Option<gix::AttributeStack<'r>>,
    attribute_out: Option<gix::attrs::search::Outcome>,
    /// Matches of the attribute `filter`.
    filter_out: Option<gix::attrs::search::Outcome>,
    /// Filter drivers removed from the configuration of the repository.
    unrun_filters: BTreeSet<String>,
    /// Files read whose `filter` attribute names a removed driver, by driver.
    unfiltered: BTreeMap<String, BTreeSet<String>>,
    filemode: bool,
}

impl<'r> Reader<'r> {
    /// Prepares a reader for `repo`.
    ///
    /// # Errors
    ///
    /// Fails when the index or the attribute files cannot be read.
    pub fn new(repo: &'r gix::Repository) -> Result<Self, Error> {
        let workdir = repo.workdir().map(StdPath::to_path_buf);
        let (pipeline, index) = if workdir.is_some() {
            let (pipeline, index) = repo
                .filter_pipeline(None)
                .map_err(|error| read_error("attributes", &error))?;
            (Some(pipeline), index)
        } else {
            let index = repo
                .index_or_empty()
                .map_err(|error| read_error("index", &error))?;
            (
                None,
                gix::worktree::IndexPersistedOrInMemory::Persisted(index),
            )
        };
        let source = if workdir.is_some() {
            gix::worktree::stack::state::attributes::Source::WorktreeThenIdMapping
        } else {
            gix::worktree::stack::state::attributes::Source::IdMapping
        };
        let attributes = repo.attributes_only(&index, source).ok();
        let attribute_out = attributes
            .as_ref()
            .map(|stack| stack.selected_attribute_matches(["diff"]));
        let filter_out = attributes
            .as_ref()
            .map(|stack| stack.selected_attribute_matches(["filter"]));
        let filemode = repo
            .config_snapshot()
            .boolean("core.fileMode")
            .unwrap_or(!cfg!(windows));
        Ok(Self {
            repo,
            workdir,
            pipeline,
            index,
            attributes,
            attribute_out,
            filter_out,
            unrun_filters: BTreeSet::new(),
            unfiltered: BTreeMap::new(),
            filemode,
        })
    }

    /// Prepares a reader for `repo` that notes the files it reads without
    /// the filter driver their `filter` attribute names, because the driver
    /// was removed from the configuration ([`GitRepo::unrun_filters`]).
    ///
    /// # Errors
    ///
    /// As [`Reader::new`].
    pub fn for_repo(repo: &'r GitRepo) -> Result<Self, Error> {
        let mut reader = Self::new(repo.gix())?;
        reader.unrun_filters = repo.unrun_filters().iter().cloned().collect();
        Ok(reader)
    }

    /// `filter_not_applied`, one note per removed filter driver that the
    /// `filter` attribute of a file read so far names, with the first such
    /// file and the number of them. A driver that no file read uses has no
    /// effect on the result and gets no note.
    #[must_use]
    pub fn filter_notes(&self) -> Vec<NotableEntry> {
        self.unfiltered
            .iter()
            .map(|(driver, paths)| {
                let mut note = NotableEntry::new(Notable::FilterNotApplied);
                note.path = paths.first().cloned();
                note.count = Some(paths.len() as u64);
                note.detail = Some(format!(
                    "filter driver `{driver}` not run, the content is compared unfiltered"
                ));
                note
            })
            .collect()
    }

    /// Records `path` when its `filter` attribute names a removed driver: its
    /// content was compared without that filter. Reading a working tree file
    /// records it; a caller that compares files through another pipeline,
    /// such as the status of the library, records the files it found changed.
    pub fn note_unfiltered(&mut self, path: &BStr) {
        if self.unrun_filters.is_empty() {
            return;
        }
        let (Some(stack), Some(out)) = (self.attributes.as_mut(), self.filter_out.as_mut()) else {
            return;
        };
        let Ok(platform) = stack.at_entry(path, None) else {
            return;
        };
        out.reset();
        platform.matching_attributes(out);
        let Some(found) = out.iter_selected().next() else {
            return;
        };
        let gix::attrs::StateRef::Value(value) = found.assignment.state else {
            return;
        };
        let driver = value.as_bstr().to_str_lossy();
        if self.unrun_filters.contains(driver.as_ref()) {
            self.unfiltered
                .entry(driver.into_owned())
                .or_default()
                .insert(path.to_str_lossy().into_owned());
        }
    }

    /// The index the reader uses.
    #[must_use]
    pub fn index(&self) -> &gix::index::State {
        &self.index
    }

    /// Content of a blob.
    ///
    /// # Errors
    ///
    /// Fails when the object is missing.
    pub fn blob(&self, id: ObjectId) -> Result<Vec<u8>, Error> {
        if id.is_null() {
            return Ok(Vec::new());
        }
        let object = self
            .repo
            .find_object(id)
            .map_err(|error| read_error("object", &error))?;
        Ok(object.detach().data)
    }

    /// Content of an entry; a submodule commit reads as
    /// `Subproject commit <id>`.
    ///
    /// # Errors
    ///
    /// Fails when the object or the file cannot be read.
    pub fn content(&mut self, path: &BStr, entry: &Entry) -> Result<Vec<u8>, Error> {
        if entry.mode == MODE_GITLINK {
            let id = entry
                .id
                .unwrap_or_else(|| ObjectId::null(self.repo.object_hash()));
            return Ok(format!("Subproject commit {id}\n").into_bytes());
        }
        match entry.id {
            Some(id) => self.blob(id),
            None => Ok(self
                .worktree(path, None)?
                .map(|(data, _)| data)
                .unwrap_or_default()),
        }
    }

    /// A worktree file in the form stored by Git with its mode; `None` when
    /// the file does not exist or is a directory. `index_mode` gives the
    /// executable bit when `core.fileMode` is off.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read or converted.
    pub fn worktree(
        &mut self,
        path: &BStr,
        index_mode: Option<u32>,
    ) -> Result<Option<(Vec<u8>, u32)>, Error> {
        let Some(root) = &self.workdir else {
            return Ok(None);
        };
        let relative = gix::path::from_bstr(path).map_err(|error| read_error("path", &error))?;
        let full = root.join(&relative);
        let Ok(metadata) = std::fs::symlink_metadata(&full) else {
            return Ok(None);
        };
        if metadata.file_type().is_symlink() {
            let target = std::fs::read_link(&full).map_err(|error| read_error("link", &error))?;
            let bytes = gix::path::into_bstr(target)
                .map_err(|error| read_error("link", &error))?
                .into_owned();
            return Ok(Some((bytes.into(), MODE_LINK)));
        }
        if metadata.is_dir() {
            return Ok(None);
        }
        // Opening a named pipe for reading waits for a writer without end.
        if !metadata.is_file() {
            return Err(read_error("file", &"not a regular file"));
        }
        let mode = self.file_mode(&metadata, index_mode);
        let file = std::fs::File::open(&full).map_err(|error| read_error("file", &error))?;
        self.note_unfiltered(path);
        let Some(pipeline) = self.pipeline.as_mut() else {
            return Ok(None);
        };
        let outcome = pipeline
            .convert_to_git(file, &relative, &self.index)
            .map_err(|error| read_error("file", &error))?;
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut { outcome }, &mut data)
            .map_err(|error| read_error("file", &error))?;
        Ok(Some((data, mode)))
    }

    /// `data` as the file `path` would be stored by Git: the clean filters and
    /// the line ending conversion of the attributes of `path` applied. Without
    /// a working tree the data are returned unchanged.
    ///
    /// # Errors
    ///
    /// Fails when a filter rejects the data.
    pub fn to_git(&mut self, path: &BStr, data: &[u8]) -> Result<Vec<u8>, Error> {
        if self.pipeline.is_none() {
            return Ok(data.to_vec());
        }
        self.note_unfiltered(path);
        let Some(pipeline) = self.pipeline.as_mut() else {
            return Ok(data.to_vec());
        };
        let relative = gix::path::from_bstr(path).map_err(|error| read_error("path", &error))?;
        let outcome = pipeline
            .convert_to_git(std::io::Cursor::new(data), &relative, &self.index)
            .map_err(|error| read_error("file", &error))?;
        let mut converted = Vec::new();
        std::io::Read::read_to_end(&mut { outcome }, &mut converted)
            .map_err(|error| read_error("file", &error))?;
        Ok(converted)
    }

    /// Returns the mode of the file from its metadata and its index mode.
    fn file_mode(&self, metadata: &std::fs::Metadata, index_mode: Option<u32>) -> u32 {
        if !self.filemode {
            return match index_mode {
                Some(MODE_EXECUTABLE) => MODE_EXECUTABLE,
                _ => MODE_FILE,
            };
        }
        if is_executable(metadata) {
            MODE_EXECUTABLE
        } else {
            MODE_FILE
        }
    }

    /// The `diff` attribute of `path`.
    pub fn diff_attr(&mut self, path: &BStr) -> DiffAttr {
        let (Some(stack), Some(out)) = (self.attributes.as_mut(), self.attribute_out.as_mut())
        else {
            return DiffAttr::Auto;
        };
        let Ok(platform) = stack.at_entry(path, None) else {
            return DiffAttr::Auto;
        };
        out.reset();
        platform.matching_attributes(out);
        let Some(found) = out.iter_selected().next() else {
            return DiffAttr::Auto;
        };
        match found.assignment.state {
            gix::attrs::StateRef::Set => DiffAttr::Text,
            gix::attrs::StateRef::Unset => DiffAttr::Binary,
            gix::attrs::StateRef::Value(value) => {
                DiffAttr::Driver(value.as_bstr().to_str_lossy().into_owned())
            }
            gix::attrs::StateRef::Unspecified => DiffAttr::Auto,
        }
    }

    /// The repository.
    #[must_use]
    pub fn repo(&self) -> &'r gix::Repository {
        self.repo
    }
}

/// Returns whether the file is executable.
#[cfg(unix)]
fn is_executable(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

/// Returns false because the platform has no executable bit.
#[cfg(not(unix))]
fn is_executable(_metadata: &std::fs::Metadata) -> bool {
    false
}

/// Content contains a NUL byte among its first [`BINARY_PROBE`] bytes.
#[must_use]
pub fn looks_binary(data: &[u8]) -> bool {
    data.get(..data.len().min(BINARY_PROBE))
        .unwrap_or_default()
        .contains(&0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::fixture::Fixture;

    /// Covers the case: looks binary probes only the first bytes.
    #[test]
    fn looks_binary_probes_only_the_first_bytes() {
        assert!(!looks_binary(b""));
        assert!(looks_binary(b"a\0b"));
        let mut late = vec![b'a'; BINARY_PROBE];
        late.push(0);
        assert!(!looks_binary(&late));
        late[BINARY_PROBE - 1] = 0;
        assert!(looks_binary(&late));
    }

    /// Covers the case: formats modes in six octal digits.
    #[test]
    fn formats_modes_in_six_octal_digits() {
        assert_eq!(mode_text(MODE_FILE), "100644");
        assert_eq!(mode_text(MODE_GITLINK), "160000");
    }

    /// Covers the case: worktree rejects a file that is not regular.
    #[cfg(unix)]
    #[test]
    fn worktree_rejects_a_file_that_is_not_regular() {
        let fixture = Fixture::new();
        fixture.commit(&[("a.txt", "1\n")]);
        fixture.remove("a.txt");
        let _socket =
            std::os::unix::net::UnixListener::bind(fixture.root().join("a.txt")).expect("socket");
        let repo = fixture.repo();
        let mut reader = Reader::new(&repo).unwrap();
        let error = reader.worktree("a.txt".into(), None).unwrap_err();
        assert!(error.to_string().contains("not a regular file"), "{error}");
    }

    /// Covers the case: worktree reports missing file and directory as absent.
    #[test]
    fn worktree_reports_missing_file_and_directory_as_absent() {
        let fixture = Fixture::new();
        fixture.commit(&[("dir/a.txt", "1\n")]);
        let repo = fixture.repo();
        let mut reader = Reader::new(&repo).unwrap();
        assert!(reader.worktree("missing".into(), None).unwrap().is_none());
        assert!(reader.worktree("dir".into(), None).unwrap().is_none());
        let (data, mode) = reader.worktree("dir/a.txt".into(), None).unwrap().unwrap();
        assert_eq!((data.as_slice(), mode), (&b"1\n"[..], MODE_FILE));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
