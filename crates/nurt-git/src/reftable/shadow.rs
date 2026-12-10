// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::shadow
// Responsibility:   The view of a reftable repository as a repository with files storage, and the writing back of its changes to the tables.
// Dependencies:     hex, crate::reftable
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The view of a reftable repository as a repository with files storage.
//!
//! The repository library reads and writes references as files. A repository
//! with the reftable storage is therefore served through a *shadow* directory
//! inside its repository directory: the shadow holds `HEAD`, the loose
//! references and `logs/` made from the tables, and links to everything else
//! (`objects`, `config`, `index`, `hooks`, ...). The library opens the shadow
//! with the working tree of the repository. When the shadow is dropped, the
//! references and the log entries that differ from the tables are written as
//! new tables, a file that the library created in the shadow in place of a
//! link (the index, `MERGE_HEAD`, ...) is moved to the repository directory,
//! and the shadow is removed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode, Result};

use super::model::RefValue;
use super::reflog::{parse_id, parse_line};
use super::stack::Stack;

/// Name of the reference of the head.
pub(crate) const HEAD: &str = "HEAD";

/// Entries of the repository directory that the shadow does not link.
const OWN: [&str; 5] = [HEAD, "refs", "reftable", "packed-refs", "logs"];

/// Entries of the shadow that hold the references and are not moved to the
/// repository directory.
pub(super) const REFERENCE_ENTRIES: [&str; 4] = [HEAD, "refs", "packed-refs", "logs"];

/// Prefix of the name of a shadow directory.
const PREFIX: &str = "nurt-reftable-";

/// The error of a file operation on `path`.
pub(super) fn io_error(path: &Path, error: &std::io::Error) -> Error {
    Error::new(
        ErrorCode::Io,
        format!("reftable: {}: {error}", path.display()),
    )
}

/// Text of a reference file for `value`.
fn ref_text(value: &RefValue) -> Option<String> {
    match value {
        RefValue::Deleted => None,
        RefValue::Id(id) | RefValue::Peeled { id, .. } => Some(format!("{}\n", hex::encode(id))),
        RefValue::Symref(target) => Some(format!("ref: {target}\n")),
    }
}

/// The value that the text of a reference file states.
fn parse_ref(text: &str) -> Option<RefValue> {
    let text = text.trim();
    match text.strip_prefix("ref:") {
        Some(target) => Some(RefValue::Symref(target.trim().to_owned())),
        None => parse_id(text).map(RefValue::Id),
    }
}

/// Reads every file below `dir` as a reference; `prefix` is the name of `dir`.
fn scan(dir: &Path, prefix: &str, into: &mut BTreeMap<String, RefValue>) -> Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry.map_err(|error| io_error(dir, &error))?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let path = entry.path();
        if path.is_dir() {
            scan(&path, &format!("{name}/"), into)?;
        } else if !name.ends_with(".lock") {
            let text = fs::read_to_string(&path).map_err(|error| io_error(&path, &error))?;
            if let Some(value) = parse_ref(&text) {
                into.insert(name, value);
            }
        }
    }
    Ok(())
}

/// The references of a shadow directory: `HEAD`, the loose references and
/// the lines of `packed-refs`.
pub(crate) fn read_refs(dir: &Path) -> Result<BTreeMap<String, RefValue>> {
    let mut refs = BTreeMap::new();
    if let Ok(packed) = fs::read_to_string(dir.join("packed-refs")) {
        for line in packed.lines().filter(|line| !line.starts_with(['#', '^'])) {
            if let Some((id, name)) = line.split_once(' ')
                && let Some(id) = parse_id(id)
            {
                refs.insert(name.to_owned(), RefValue::Id(id));
            }
        }
    }
    scan(&dir.join("refs"), "refs/", &mut refs)?;
    if let Ok(text) = fs::read_to_string(dir.join(HEAD))
        && let Some(value) = parse_ref(&text)
    {
        refs.insert(HEAD.to_owned(), value);
    }
    Ok(refs)
}

/// The entries of the logs in `dir/logs`, by reference name, oldest first.
pub(super) fn read_logs(dir: &Path) -> BTreeMap<String, Vec<super::model::LogEntry>> {
    /// Reads the files below `dir`; `prefix` is the name of `dir`.
    fn walk(dir: &Path, prefix: &str, into: &mut BTreeMap<String, Vec<super::model::LogEntry>>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let path = entry.path();
            if path.is_dir() {
                walk(&path, &format!("{name}/"), into);
            } else if let Ok(text) = fs::read_to_string(&path) {
                into.insert(name, text.lines().filter_map(parse_line).collect());
            }
        }
    }
    let mut logs = BTreeMap::new();
    walk(&dir.join("logs"), "", &mut logs);
    logs
}

/// The shadow of one repository.
#[derive(Debug)]
pub(crate) struct Shadow {
    pub(super) real: PathBuf,
    pub(super) dir: PathBuf,
    pub(super) before: BTreeMap<String, RefValue>,
}

impl Shadow {
    /// Makes the shadow of the repository directory `real`.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the tables cannot be read or the shadow cannot
    /// be written, with `E_FORMAT` for a damaged table.
    pub(crate) fn create(real: &Path) -> Result<Self> {
        let stack = Stack::open(&real.join("reftable"))?;
        let before: BTreeMap<String, RefValue> = stack
            .refs()?
            .into_iter()
            .map(|record| (record.name, record.value))
            .collect();
        let suffix = format!(
            "{PREFIX}{}-{:x}",
            std::process::id(),
            stack.next_update_index()
        );
        let dir = real.join(unique(&suffix));
        fs::create_dir(&dir).map_err(|error| io_error(&dir, &error))?;
        let shadow = Self {
            real: real.to_path_buf(),
            dir,
            before,
        };
        shadow.fill()?;
        Ok(shadow)
    }

    /// The directory the repository library opens.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Writes `HEAD` and the references and links the other entries.
    fn fill(&self) -> Result<()> {
        let mut head = "ref: refs/heads/main\n".to_owned();
        for (name, value) in &self.before {
            let Some(text) = ref_text(value) else {
                continue;
            };
            let path = self.dir.join(name);
            if name == HEAD {
                head = text;
                continue;
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|error| io_error(parent, &error))?;
            }
            fs::write(&path, text).map_err(|error| io_error(&path, &error))?;
        }
        let path = self.dir.join(HEAD);
        fs::write(&path, head).map_err(|error| io_error(&path, &error))?;
        self.link_entries()
    }

    /// Links every entry of the repository directory that the shadow does not
    /// make itself.
    fn link_entries(&self) -> Result<()> {
        let entries = fs::read_dir(&self.real).map_err(|error| io_error(&self.real, &error))?;
        for entry in entries {
            let entry = entry.map_err(|error| io_error(&self.real, &error))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if OWN.contains(&name.as_str()) || name.starts_with(PREFIX) {
                continue;
            }
            link(&entry.path(), &self.dir.join(&name))?;
        }
        Ok(())
    }
}

/// A name that no shadow of this process has had.
fn unique(base: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    format!("{base}-{nanos:x}")
}

/// Links `target` as `link_path`.
#[cfg(unix)]
fn link(target: &Path, link_path: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, link_path).map_err(|error| io_error(link_path, &error))
}

/// Links `target` as `link_path`.
#[cfg(not(unix))]
fn link(target: &Path, link_path: &Path) -> Result<()> {
    let outcome = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link_path)
    } else {
        std::os::windows::fs::symlink_file(target, link_path)
    };
    outcome.map_err(|error| io_error(link_path, &error))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
