// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::store
// Responsibility:   The store of the layers in the state directory: numbering, records, locks and removal.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The store of the layers in the state directory of the account:
//! `<state>/sandbox/`, mode 0700, one directory `sb<N>/` per layer.
//!
//! | File | Content |
//! |---|---|
//! | `sequence`, `sequence.lock` | the last number of a layer and its lock; a number is never given twice |
//! | `sb<N>/layer.json` | the record of the layer ([`LayerManifest`]) |
//! | `sb<N>/layer.lock` | the lock that the process running or exporting the layer holds |
//! | `sb<N>/plan.json` | the plan of the mounts |
//! | `sb<N>/entries.jsonl`, `sb<N>/files/`, `sb<N>/events.jsonl` | the changes, their content and the events of the processes |
//!
//! A layer is created in `sb<N>.partial/` and renamed when complete; a
//! record is replaced through a temporary file and a rename. A layer in an
//! active state whose lock is free has lost its process and is reported as
//! `lost`.

mod manifest;
pub mod retention;

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode, Result};

pub use self::manifest::{
    FORMAT, LayerCounts, LayerManifest, LayerRun, LayerState, MAX_MANIFEST_BYTES, is_layer_id,
    layer_number,
};
pub(crate) use self::manifest::corrupt;

/// Name of the directory of the store in the state directory.
pub const DIR_NAME: &str = "sandbox";

/// Name of the record of a layer.
const MANIFEST: &str = "layer.json";
/// Name of the lock of a layer.
const LOCK: &str = "layer.lock";
/// Name of the file of the last number.
const SEQUENCE: &str = "sequence";
/// Name of the lock of the numbering.
const SEQUENCE_LOCK: &str = "sequence.lock";
/// Suffix of a layer that is being created.
const PARTIAL: &str = ".partial";

/// The error of an operation on a file of the store.
fn io_error(path: &Path, error: &io::Error) -> Error {
    let code = match error.kind() {
        io::ErrorKind::NotFound => ErrorCode::NotFound,
        io::ErrorKind::PermissionDenied => ErrorCode::Permission,
        io::ErrorKind::AlreadyExists => ErrorCode::Exists,
        _ => ErrorCode::Io,
    };
    Error::new(code, format!("`{}`: {error}", path.display()))
        .with_detail("path", serde_json::json!(path.display().to_string()))
}

/// Creates the directory `path` with mode 0700 when it is missing.
fn private_dir(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(|error| io_error(path, &error))
}

/// Opens `path` for writing with mode 0600, truncating it.
fn private_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(|error| io_error(path, &error))
}

/// Replaces `path` with `bytes` through a temporary file and a rename.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = path.with_file_name(format!(".{name}.tmp"));
    let mut file = private_file(&temporary)?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| io_error(&temporary, &error))?;
    fs::rename(&temporary, path).map_err(|error| io_error(path, &error))
}

/// Opens or creates the lock file `path`.
fn lock_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(|error| io_error(path, &error))
}

/// The lock of a layer; the layer is free again when the value is dropped.
#[derive(Debug)]
pub struct LayerLock {
    /// The locked file.
    _file: File,
}

/// The store of the layers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// The store in the state directory `state_dir`.
    #[must_use]
    pub fn new(state_dir: &Path) -> Self {
        Self {
            root: state_dir.join(DIR_NAME),
        }
    }

    /// The directory of the store.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The directory of the layer `id`.
    #[must_use]
    pub fn layer_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Gives the next identifier `sb<N>`: one more than the larger of the
    /// last number and every layer in the store.
    ///
    /// Fails with `E_IO` or `E_PERMISSION` when the store cannot be written.
    pub fn next_id(&self) -> Result<String> {
        private_dir(&self.root)?;
        let lock_path = self.root.join(SEQUENCE_LOCK);
        let lock = lock_file(&lock_path)?;
        lock.lock().map_err(|error| io_error(&lock_path, &error))?;
        let path = self.root.join(SEQUENCE);
        let recorded = match fs::read_to_string(&path) {
            Ok(text) => text.trim().parse::<u64>().unwrap_or(0),
            Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
            Err(error) => return Err(io_error(&path, &error)),
        };
        let present = self.numbers()?.into_iter().max().unwrap_or(0);
        let next = recorded.max(present).saturating_add(1);
        replace(&path, format!("{next}\n").as_bytes())?;
        drop(lock);
        Ok(format!("sb{next}"))
    }

    /// Creates the layer of `manifest` with its record, through
    /// `sb<N>.partial/`.
    ///
    /// Fails with `E_EXISTS` when the layer exists, and with `E_IO` when it
    /// cannot be written.
    pub fn create(&self, manifest: &LayerManifest) -> Result<()> {
        if !is_layer_id(&manifest.id) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!("`{}` is no identifier of a layer", manifest.id),
            ));
        }
        private_dir(&self.root)?;
        let target = self.layer_dir(&manifest.id);
        if target.exists() {
            return Err(Error::new(
                ErrorCode::Exists,
                format!("the layer {} exists", manifest.id),
            ));
        }
        let partial = self.root.join(format!("{}{PARTIAL}", manifest.id));
        private_dir(&partial)?;
        replace(&partial.join(MANIFEST), &manifest.to_bytes()?)?;
        drop(lock_file(&partial.join(LOCK))?);
        fs::rename(&partial, &target).map_err(|error| io_error(&target, &error))
    }

    /// Numbers of the layers in the store.
    fn numbers(&self) -> Result<Vec<u64>> {
        Ok(self
            .ids()?
            .iter()
            .filter_map(|id| layer_number(id))
            .collect())
    }

    /// Identifiers of the complete layers, in the order of their numbers.
    ///
    /// Fails with `E_IO` or `E_PERMISSION` when the store cannot be read; a
    /// missing store has no layers.
    pub fn ids(&self) -> Result<Vec<String>> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(io_error(&self.root, &error)),
        };
        let mut found: Vec<(u64, String)> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| io_error(&self.root, &error))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if let (true, Some(number)) = (directory, layer_number(&name)) {
                found.push((number, name));
            }
        }
        found.sort();
        Ok(found.into_iter().map(|(_, id)| id).collect())
    }

    /// The error of a layer that is not in the store.
    fn missing(id: &str) -> Error {
        Error::new(ErrorCode::NotFound, format!("there is no layer {id}; sandbox.list shows the layers"))
            .with_problem("sandbox")
            .with_detail("id", serde_json::json!(id))
    }

    /// Reads the record of the layer `id`.
    ///
    /// Fails with `E_INVALID_VALUE` for an identifier that is no `sb<N>`,
    /// with `E_NOT_FOUND` and `problem = sandbox` for a layer that is not in
    /// the store, and with `E_SANDBOX_CORRUPT` for a damaged record.
    pub fn read(&self, id: &str) -> Result<LayerManifest> {
        if !is_layer_id(id) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!("`{id}` is no identifier of a layer; layers are named sb1, sb2 and so on"),
            )
            .with_found(id));
        }
        let dir = self.layer_dir(id);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(corrupt(id, "its directory is no directory")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Self::missing(id)),
            Err(error) => return Err(io_error(&dir, &error)),
        }
        let path = dir.join(MANIFEST);
        let file = File::open(&path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => corrupt(id, "layer.json is missing"),
            _ => io_error(&path, &error),
        })?;
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| io_error(&path, &error))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_MANIFEST_BYTES {
            return Err(corrupt(id, "layer.json is too large"));
        }
        LayerManifest::read(id, &bytes)
    }

    /// Replaces the record of its layer with `manifest`.
    ///
    /// Fails with `E_NOT_FOUND` when the layer is not in the store and with
    /// `E_IO` when the record cannot be written.
    pub fn write(&self, manifest: &LayerManifest) -> Result<()> {
        let dir = self.layer_dir(&manifest.id);
        if !dir.is_dir() {
            return Err(Self::missing(&manifest.id));
        }
        replace(&dir.join(MANIFEST), &manifest.to_bytes()?)
    }

    /// Takes the lock of the layer `id`.
    ///
    /// Fails with `E_IN_USE` when another process holds the layer.
    pub fn hold(&self, id: &str) -> Result<LayerLock> {
        let dir = self.layer_dir(id);
        if !dir.is_dir() {
            return Err(Self::missing(id));
        }
        let path = dir.join(LOCK);
        let file = lock_file(&path)?;
        match file.try_lock() {
            Ok(()) => Ok(LayerLock { _file: file }),
            Err(TryLockError::WouldBlock) => Err(Error::new(
                ErrorCode::InUse,
                format!("another process holds the layer {id}; wait until its program ends"),
            )
            .with_detail("id", serde_json::json!(id))),
            Err(TryLockError::Error(error)) => Err(io_error(&path, &error)),
        }
    }

    /// Whether a process holds the lock of the layer `id`.
    #[must_use]
    pub fn is_held(&self, id: &str) -> bool {
        let path = self.layer_dir(id).join(LOCK);
        let Ok(file) = OpenOptions::new().read(true).open(&path) else {
            return false;
        };
        matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock))
    }

    /// The state of the layer of `manifest` as it is now: an active layer
    /// that no process holds is `lost`.
    #[must_use]
    pub fn effective_state(&self, manifest: &LayerManifest) -> LayerState {
        if manifest.state.is_active() && !self.is_held(&manifest.id) {
            LayerState::Lost
        } else {
            manifest.state
        }
    }

    /// Bytes of the files of the layer `id`, without following links.
    #[must_use]
    pub fn size(&self, id: &str) -> u64 {
        tree_size(&self.layer_dir(id))
    }

    /// Removes the layer `id` and returns the bytes it held.
    ///
    /// Fails with `E_NOT_FOUND` when the layer is not in the store and with
    /// `E_IO` or `E_PERMISSION` when it cannot be removed.
    pub fn remove(&self, id: &str) -> Result<u64> {
        let dir = self.layer_dir(id);
        if !dir.is_dir() {
            return Err(Self::missing(id));
        }
        let bytes = tree_size(&dir);
        open_tree(&dir);
        fs::remove_dir_all(&dir).map_err(|error| io_error(&dir, &error))?;
        Ok(bytes)
    }
}

/// Bytes of the regular files under `path`, without following links.
fn tree_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return if meta.is_file() { meta.len() } else { 0 };
    }
    fs::read_dir(path).map_or(0, |entries| {
        entries
            .filter_map(std::result::Result::ok)
            .map(|entry| tree_size(&entry.path()))
            .fold(0_u64, u64::saturating_add)
    })
}

/// Gives the account of the files the rights to read, write and enter every
/// directory under `path`, so that a work directory of an overlay with mode 0000 can be
/// removed.
fn open_tree(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
        if !meta.is_dir() {
            return;
        }
        let mode = meta.permissions().mode();
        if mode & 0o700 != 0o700 {
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o700));
        }
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.filter_map(std::result::Result::ok) {
                open_tree(&entry.path());
            }
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
#[path = "tests/store.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
