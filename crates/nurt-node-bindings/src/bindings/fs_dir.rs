// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs_dir.rs
// Responsibility:   The internalBinding('fs_dir') binding: opendir and the DirHandle class.
// Dependencies:     nurt_js, crate::bindings::fs
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `fs_dir` binding behind `fs.opendir` and `fs.Dir`.
//!
//! `opendir(path, encoding, req)` and `opendirSync(path)` return a
//! `DirHandle`. `handle.read(encoding, bufferSize, req)` returns up to
//! `bufferSize` entries as a flat array of name and type pairs, or `null` when
//! the directory is exhausted. `handle.close(req)` releases the directory.
//! The functions run in the modes of the `fs` binding: inline without a
//! request, on the thread pool with an `FSReqCallback`.

use std::fs::ReadDir;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use nurt_js::{ClassSpec, JsResult, MemberSpec, Scope, ScopeExt, Value, native_fn};

use super::fs::codec::{Encoding, encoding_arg, int_or, path_at};
use super::fs::errmap::{FsFailure, OpResult, uv_failure};
use super::fs::ops::{Builder, Reply, dirent_type, text_of};
use super::fs::request::{FsState, Job, Mode, Post, run, run_in_mode};
use crate::environment::Environment;
use crate::errors;
use crate::uv;

/// The directory behind a handle, shared with the thread pool.
struct DirShared {
    reader: Mutex<Option<ReadDir>>,
}

/// State of a `DirHandle` object.
struct DirHandleState {
    shared: Arc<DirShared>,
}

/// Returns the state of the directory handle.
fn handle_state(scope: &mut dyn Scope, this: Value) -> JsResult<Rc<DirHandleState>> {
    match scope.wrapped(this)? {
        Some(data) => data
            .downcast::<DirHandleState>()
            .map_err(|_| errors::invalid_this("DirHandle")),
        None => Err(errors::invalid_this("DirHandle")),
    }
}

/// Opens the directory.
fn open_directory(path: &Path) -> OpResult<Arc<DirShared>> {
    match std::fs::read_dir(path) {
        Ok(reader) => Ok(Arc::new(DirShared {
            reader: Mutex::new(Some(reader)),
        })),
        Err(error) => Err(uv_failure(
            uv::from_io_error(&error),
            "opendir",
            &text_of(path),
        )),
    }
}

/// Reads the entries of the directory up to the limit.
fn read_entries(shared: &DirShared, encoding: Encoding, limit: usize) -> OpResult<Reply> {
    let mut guard = shared.reader.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(reader) = guard.as_mut() else {
        return Err(FsFailure::coded(
            "ERR_DIR_CLOSED",
            "Directory handle was closed",
        ));
    };
    let mut entries = Vec::new();
    while entries.len() < limit.max(1) {
        match reader.next() {
            None => break,
            Some(Err(error)) => {
                return Err(FsFailure::Uv(crate::uv::UvException::from_io(
                    &error, "scandir",
                )));
            }
            Some(Ok(entry)) => {
                let kind = entry
                    .file_type()
                    .map(|kind| dirent_type(&kind))
                    .unwrap_or(0);
                let name = super::fs::codec::path_bytes(Path::new(&entry.file_name()));
                entries.push((name, kind));
            }
        }
    }
    if entries.is_empty() {
        Ok(Reply::Null)
    } else {
        Ok(Reply::DirEntries { entries, encoding })
    }
}

/// Reply that builds the `DirHandle` for a directory that was opened.
fn handle_reply(class_id: u64, shared: Arc<DirShared>) -> Reply {
    Reply::Build(Builder(Box::new(move |scope: &mut dyn Scope| {
        let class = nurt_js::Persistent::from_raw(class_id);
        let constructor = scope
            .persistent_get(class)
            .ok_or_else(|| errors::invalid_state("DirHandle is not defined"))?;
        let handle = scope.construct(constructor, &[])?;
        scope.wrap(handle, Rc::new(DirHandleState { shared }))?;
        Ok(handle)
    })))
}

/// Fills the exports object of the `fs_dir` binding.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let state: Rc<FsState> = super::fs::make_state(scope, environment, None)?;

    let constructor = native_fn(|_scope, call| Ok(call.this));

    let shared_state = state.clone();
    let read = native_fn(move |scope, call| {
        let handle = handle_state(scope, call.this)?;
        let encoding_value = call.arg(scope, 0);
        let encoding = encoding_arg(scope, encoding_value);
        let size = num_traits::AsPrimitive::<usize>::as_(int_or(scope, call, 1, 32).max(1));
        let directory = handle.shared.clone();
        run(
            scope,
            &shared_state,
            call,
            2,
            "scandir",
            Box::new(move || read_entries(&directory, encoding, size)),
            Post::default(),
        )
    });

    let shared_state = state.clone();
    let close = native_fn(move |scope, call| {
        let handle = handle_state(scope, call.this)?;
        let directory = handle.shared.clone();
        run(
            scope,
            &shared_state,
            call,
            0,
            "closedir",
            Box::new(move || {
                directory
                    .reader
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                Ok(Reply::Undefined)
            }),
            Post::default(),
        )
    });

    let class_value = scope.new_class(
        ClassSpec::new("DirHandle", 0, constructor)
            .with_member(MemberSpec::method("read", read))
            .with_member(MemberSpec::method("close", close)),
    )?;
    let class_id = scope.persist(class_value, 1)?.id();

    let shared_state = state.clone();
    scope.set_method(exports, "opendir", 3, move |scope, call| {
        let path = path_at(scope, call, 0, "path")?.path;
        run(
            scope,
            &shared_state,
            call,
            2,
            "opendir",
            Box::new(move || open_directory(&path).map(|shared| handle_reply(class_id, shared))),
            Post::default(),
        )
    })?;

    let shared_state = state;
    scope.set_method(exports, "opendirSync", 1, move |scope, call| {
        let path = path_at(scope, call, 0, "path")?.path;
        let job: Job =
            Box::new(move || open_directory(&path).map(|shared| handle_reply(class_id, shared)));
        run_in_mode(
            scope,
            &shared_state,
            Mode::Sync,
            "opendir",
            job,
            Post::default(),
        )
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{open_directory, read_entries};
    use crate::bindings::fs::codec::Encoding;
    use crate::bindings::fs::ops::Reply;

    /// Covers the case: a directory is read in batches until it is exhausted.
    #[test]
    fn a_directory_is_read_in_batches_until_it_is_exhausted() {
        let root = tempfile::tempdir().expect("temporary directory");
        for name in ["a", "b", "c"] {
            std::fs::write(root.path().join(name), b"x").expect("file");
        }
        let shared = open_directory(root.path()).expect("open");
        let first = read_entries(&shared, Encoding::Utf8, 2).expect("first batch");
        let Reply::DirEntries { entries, .. } = first else {
            panic!("entries expected");
        };
        assert_eq!(entries.len(), 2);
        let second = read_entries(&shared, Encoding::Utf8, 2).expect("second batch");
        assert!(matches!(second, Reply::DirEntries { .. }));
        let done = read_entries(&shared, Encoding::Utf8, 2).expect("end");
        assert!(matches!(done, Reply::Null));
    }

    /// Covers the case: a missing directory reports enoent.
    #[test]
    fn a_missing_directory_reports_enoent() {
        let root = tempfile::tempdir().expect("temporary directory");
        let failure = open_directory(&root.path().join("missing"))
            .err()
            .expect("failure");
        assert_eq!(failure.code(), "ENOENT");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
