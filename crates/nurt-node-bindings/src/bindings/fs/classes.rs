// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/classes.rs
// Responsibility:   The classes of internalBinding('fs'): FSReqCallback, FileHandle, ReadFileJob, WriteFileJob, CpDirJob.
// Dependencies:     nurt_js, crate::bindings::fs::{request, ops, cp}
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The classes of the `fs` binding.
//!
//! * `FSReqCallback`: the request object of the callback API. `lib/fs.js`
//!   creates one, sets `oncomplete` and passes it as the last argument of a
//!   binding function.
//! * `FileHandle`: the handle that `fs.promises.open` wraps. It owns a
//!   descriptor and closes it with `close()`, `closeSync()` or when the
//!   handle is collected.
//! * `ReadFileJob`, `WriteFileJob`, `CpDirJob`: jobs that do a whole
//!   operation (open, read, close; open, write, close; copy a tree) in one
//!   round trip to the thread pool.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use nurt_js::{ClassSpec, JsResult, MemberSpec, Scope, ScopeExt, Value, native_fn};

use super::codec::{make_buffer, path_at, read_view};
use super::cp::{self, CopyOptions};
use super::errmap::{FsFailure, OpResult};
use super::ops::{self, Reply};
use super::request::{
    FsState, Job, JobFinish, Mode, Post, ReqState, error_value, run_in_mode, spawn_job,
};
use crate::errors;

static NEXT_ASYNC_ID: AtomicU64 = AtomicU64::new(1);

/// State of a `FileHandle` object.
struct HandleState {
    fd: Cell<i32>,
    async_id: u64,
}

/// Returns the state of the handle.
fn handle_state(scope: &mut dyn Scope, this: Value) -> JsResult<Rc<HandleState>> {
    match scope.wrapped(this)? {
        Some(data) => data
            .downcast::<HandleState>()
            .map_err(|_| errors::invalid_this("FileHandle")),
        None => Err(errors::invalid_this("FileHandle")),
    }
}

/// Registers the class of requests.
fn register_request_class(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    exports: Value,
) -> JsResult<()> {
    let constructor = native_fn(|scope, call| {
        scope.wrap(call.this, Rc::new(ReqState::default()))?;
        Ok(call.this)
    });
    let loop_core = state.loop_core.clone();
    let cancel = native_fn(move |scope, call| {
        if let Some(data) = scope.wrapped(call.this)?
            && let Ok(request) = data.downcast::<ReqState>()
                && let Some(id) = request.request.take() {
                    loop_core.cancel_request(id);
                }
        Ok(scope.undefined())
    });
    let class = scope.new_class(
        ClassSpec::new("FSReqCallback", 1, constructor)
            .with_member(MemberSpec::method("cancel", cancel)),
    )?;
    scope.set_named(exports, "FSReqCallback", class)
}

/// Registers the class of file handles.
fn register_file_handle(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    exports: Value,
) -> JsResult<()> {
    let constructor = native_fn(|scope, call| {
        let descriptor = call.arg(scope, 0);
        let fd = match scope.as_number(descriptor) {
            Some(number) if number.is_finite() && number >= 0.0 => num_traits::AsPrimitive::<i32>::as_(number),
            _ => {
                return Err(errors::invalid_arg_type(
                    scope,
                    "fd",
                    &["number"],
                    descriptor,
                ));
            }
        };
        let handle = Rc::new(HandleState {
            fd: Cell::new(fd),
            async_id: NEXT_ASYNC_ID.fetch_add(1, Ordering::Relaxed),
        });
        scope.wrap(call.this, handle.clone())?;
        scope.add_finalizer(
            call.this,
            Box::new(move |_scope: &mut dyn Scope| {
                let fd = handle.fd.replace(-1);
                if fd >= 0 {
                    ops::close_fd(fd).ok();
                }
            }),
        )?;
        Ok(call.this)
    });
    let fd_getter = native_fn(|scope, call| {
        let handle = handle_state(scope, call.this)?;
        Ok(scope.number(f64::from(handle.fd.get())))
    });
    let async_id = native_fn(|scope, call| {
        let handle = handle_state(scope, call.this)?;
        Ok(scope.number(handle.async_id as f64))
    });
    let release = native_fn(|scope, call| {
        let handle = handle_state(scope, call.this)?;
        Ok(scope.number(f64::from(handle.fd.replace(-1))))
    });
    let close_sync = native_fn(|scope, call| {
        let handle = handle_state(scope, call.this)?;
        let fd = handle.fd.replace(-1);
        if fd >= 0 {
            ops::close_fd(fd).map_err(FsFailure::into_thrown)?;
        }
        Ok(scope.undefined())
    });
    let shared = state.clone();
    let close = native_fn(move |scope, call| {
        let handle = handle_state(scope, call.this)?;
        let fd = handle.fd.replace(-1);
        if fd < 0 {
            let nothing = scope.undefined();
            return scope.promise_resolve(nothing);
        }
        let job: Job = Box::new(move || ops::close_fd(fd).map(|()| Reply::Undefined));
        run_in_mode(scope, &shared, Mode::Promise, "close", job, Post::default())
    });
    let class = scope.new_class(
        ClassSpec::new("FileHandle", 1, constructor)
            .with_member(MemberSpec::accessor("fd", Some(fd_getter), None))
            .with_member(MemberSpec::method("getAsyncId", async_id))
            .with_member(MemberSpec::method("releaseFD", release))
            .with_member(MemberSpec::method("closeSync", close_sync))
            .with_member(MemberSpec::method("close", close)),
    )?;
    scope.set_named(exports, "FileHandle", class)?;
    let kept = scope.persist(class, 1)?;
    state.file_handle_class.set(Some(kept));
    Ok(())
}

/// What a job object was built for.
enum JobSpec {
    ReadFile {
        path: PathBuf,
        flags: i32,
        limit: u64,
    },
    WriteFile {
        path: PathBuf,
        flags: i32,
        mode: u32,
        bytes: Vec<u8>,
    },
    CopyDir {
        src: PathBuf,
        dest: PathBuf,
        options: CopyOptions,
    },
}

type JobSlot = RefCell<Option<JobSpec>>;

/// Returns the slot of the job with the name.
fn job_slot(scope: &mut dyn Scope, this: Value, name: &str) -> JsResult<Rc<JobSlot>> {
    match scope.wrapped(this)? {
        Some(data) => data
            .downcast::<JobSlot>()
            .map_err(|_| errors::invalid_this(name)),
        None => Err(errors::invalid_this(name)),
    }
}

/// Takes the specification of the job with the name.
fn take_spec(scope: &mut dyn Scope, this: Value, name: &str) -> JsResult<JobSpec> {
    let slot = job_slot(scope, this, name)?;
    let taken = slot.borrow_mut().take();
    taken.ok_or_else(|| errors::invalid_state("the job was started already"))
}

/// Returns the error of the failure, or null when there is none.
fn error_or_null(scope: &mut dyn Scope, failure: Option<&FsFailure>) -> JsResult<Value> {
    match failure {
        Some(failure) => error_value(scope, failure),
        None => Ok(scope.null()),
    }
}

/// Finishes the job that reads a file.
fn finish_read_file(
    scope: &mut dyn Scope,
    _state: &FsState,
    outcome: OpResult<Reply>,
) -> JsResult<Vec<Value>> {
    let nothing = scope.undefined();
    let none_fd = scope.number(-1.0);
    match outcome {
        Err(failure) => {
            let error = error_or_null(scope, Some(&failure))?;
            Ok(vec![error, nothing, none_fd, nothing, nothing])
        }
        Ok(Reply::ReadFile {
            buffer,
            fd,
            size,
            close_error,
        }) => {
            let null = scope.null();
            let mut buffer_value = nothing;
            let mut fd_value = none_fd;
            let mut size_value = nothing;
            let mut close_value = nothing;
            match buffer {
                Some(bytes) => {
                    buffer_value = make_buffer(scope, bytes)?;
                    if let Some(exception) = close_error {
                        close_value = error_value(scope, &FsFailure::Uv(exception))?;
                    }
                }
                None => {
                    fd_value = scope.number(f64::from(fd));
                    size_value = scope.number(size as f64);
                }
            }
            Ok(vec![null, buffer_value, fd_value, size_value, close_value])
        }
        Ok(_) => {
            let null = scope.null();
            Ok(vec![null, nothing, none_fd, nothing, nothing])
        }
    }
}

/// Finishes the job that writes a file.
fn finish_write_file(
    scope: &mut dyn Scope,
    _state: &FsState,
    outcome: OpResult<Reply>,
) -> JsResult<Vec<Value>> {
    let error = match outcome {
        Err(failure) => error_or_null(scope, Some(&failure))?,
        Ok(_) => scope.null(),
    };
    Ok(vec![error])
}

/// Finishes the job that copies a directory.
fn finish_copy_dir(
    scope: &mut dyn Scope,
    _state: &FsState,
    outcome: OpResult<Reply>,
) -> JsResult<Vec<Value>> {
    match outcome {
        Err(failure) => {
            let error = error_or_null(scope, Some(&failure))?;
            Ok(vec![error])
        }
        Ok(Reply::CopySpecial { kind, path }) => {
            let null = scope.null();
            let kind = scope.string(kind)?;
            let path = scope.string(&path)?;
            Ok(vec![null, kind, path])
        }
        Ok(_) => Ok(vec![scope.null()]),
    }
}

/// Starts the job.
fn start_job(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    this: Value,
    name: &str,
    syscall: &'static str,
    finish: JobFinish,
) -> JsResult<()> {
    let spec = take_spec(scope, this, name)?;
    let job: Job = match spec {
        JobSpec::ReadFile { path, flags, limit } => {
            Box::new(move || ops::read_file_job(&path, flags, limit))
        }
        JobSpec::WriteFile {
            path,
            flags,
            mode,
            bytes,
        } => {
            Box::new(move || ops::write_path(&path, bytes, flags, mode).map(|()| Reply::Undefined))
        }
        JobSpec::CopyDir { src, dest, options } => {
            Box::new(move || cp::copy_tree(&src, &dest, &options))
        }
    };
    spawn_job(scope, state, this, syscall, job, finish)
}

/// Registers the jobs of the file system.
fn register_jobs(scope: &mut dyn Scope, state: &Rc<FsState>, exports: Value) -> JsResult<()> {
    let read_constructor = native_fn(|scope, call| {
        let path = path_at(scope, call, 0, "path")?.path;
        let flags = num_traits::AsPrimitive::<i32>::as_(super::codec::int_at(scope, call, 1, "flags")?);
        let limit = num_traits::AsPrimitive::<u64>::as_(super::codec::int_or(scope, call, 2, 0).max(0));
        let spec = JobSpec::ReadFile { path, flags, limit };
        scope.wrap(call.this, Rc::new(RefCell::new(Some(spec))))?;
        Ok(call.this)
    });
    let shared = state.clone();
    let read_run = native_fn(move |scope, call| {
        start_job(
            scope,
            &shared,
            call.this,
            "ReadFileJob",
            "read",
            finish_read_file,
        )?;
        Ok(scope.undefined())
    });
    let class = scope.new_class(
        ClassSpec::new("ReadFileJob", 4, read_constructor)
            .with_member(MemberSpec::method("run", read_run)),
    )?;
    scope.set_named(exports, "ReadFileJob", class)?;

    let write_constructor = native_fn(|scope, call| {
        let path = path_at(scope, call, 0, "path")?.path;
        let flags = num_traits::AsPrimitive::<i32>::as_(super::codec::int_at(scope, call, 1, "flags")?);
        let mode = num_traits::AsPrimitive::<u32>::as_(super::codec::int_or(scope, call, 2, 0o666));
        let data = call.arg(scope, 3);
        let Some(bytes) = read_view(scope, data) else {
            return Err(errors::invalid_arg_type(
                scope,
                "data",
                &["Buffer", "TypedArray", "DataView"],
                data,
            ));
        };
        let spec = JobSpec::WriteFile {
            path,
            flags,
            mode,
            bytes,
        };
        scope.wrap(call.this, Rc::new(RefCell::new(Some(spec))))?;
        Ok(call.this)
    });
    let shared = state.clone();
    let write_run = native_fn(move |scope, call| {
        start_job(
            scope,
            &shared,
            call.this,
            "WriteFileJob",
            "write",
            finish_write_file,
        )?;
        Ok(scope.undefined())
    });
    let class = scope.new_class(
        ClassSpec::new("WriteFileJob", 4, write_constructor)
            .with_member(MemberSpec::method("run", write_run)),
    )?;
    scope.set_named(exports, "WriteFileJob", class)?;

    let copy_constructor = native_fn(|scope, call| {
        let src = path_at(scope, call, 0, "src")?.path;
        let dest = path_at(scope, call, 1, "dest")?.path;
        let options = CopyOptions {
            force: super::codec::flag_at(scope, call, 2),
            dereference: super::codec::flag_at(scope, call, 3),
            error_on_exist: super::codec::flag_at(scope, call, 4),
            verbatim_symlinks: super::codec::flag_at(scope, call, 5),
            preserve_timestamps: super::codec::flag_at(scope, call, 6),
            fresh_destination: true,
            copyfile_flags: num_traits::AsPrimitive::<i32>::as_(super::codec::int_or(scope, call, 7, 0)),
        };
        let spec = JobSpec::CopyDir { src, dest, options };
        scope.wrap(call.this, Rc::new(RefCell::new(Some(spec))))?;
        Ok(call.this)
    });
    let shared = state.clone();
    let copy_run = native_fn(move |scope, call| {
        start_job(scope, &shared, call.this, "CpDirJob", "cp", finish_copy_dir)?;
        Ok(scope.undefined())
    });
    let class = scope.new_class(
        ClassSpec::new("CpDirJob", 8, copy_constructor)
            .with_member(MemberSpec::method("run", copy_run)),
    )?;
    scope.set_named(exports, "CpDirJob", class)
}

/// Defines the classes of the binding on `exports`.
pub(super) fn register_classes(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    exports: Value,
) -> JsResult<()> {
    register_request_class(scope, state, exports)?;
    register_file_handle(scope, state, exports)?;
    register_jobs(scope, state, exports)
}

#[cfg(test)]
mod tests {
    use super::NEXT_ASYNC_ID;
    use std::sync::atomic::Ordering;

    /// Covers the case: async identifiers grow.
    #[test]
    fn async_identifiers_grow() {
        let first = NEXT_ASYNC_ID.fetch_add(1, Ordering::Relaxed);
        let second = NEXT_ASYNC_ID.fetch_add(1, Ordering::Relaxed);
        assert!(second > first);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
