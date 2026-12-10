// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/request.rs
// Responsibility:   The three modes of an fs call (sync, callback, promise) and the conversion of replies to values.
// Dependencies:     nurt_js, crate::loop_api, crate::bindings::fs::{ops, codec, stat, errmap}
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The modes of a call of the `fs` binding.
//!
//! A function of the binding runs in one of three modes, chosen by its last
//! argument, as in Node:
//!
//! * **sync**: the last argument is `undefined` (or missing). The work runs
//!   inline and a failure is thrown as an error with `errno`, `code`,
//!   `syscall`, `path` and `dest`.
//! * **callback**: the last argument is an `FSReqCallback`. The work runs on
//!   the thread pool through [`LoopCore::submit_work`]; its outcome returns
//!   to the thread of the loop, which calls `req.oncomplete(err)` or
//!   `req.oncomplete(null, value)`.
//! * **promise**: the last argument is the symbol `kUsePromises`. The call
//!   returns a promise that the loop settles.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use nurt_js::{CallInfo, JsResult, Persistent, Scope, ScopeExt, TypedArrayKind, Value, ValueKind};

use super::codec::{Encoding, encode_bytes, make_buffer};
use super::errmap::{FsFailure, OpResult, named};
use super::ops::Reply;
use super::stat::{STAT_FIELDS, STATFS_FIELDS, fill_array, new_stat_array};
use crate::loop_api::{LoopCore, RequestId, WorkCompletion, WorkOutput};
use crate::uv::UvException;

/// State of the binding shared by its functions.
pub(crate) struct FsState {
    /// The event loop.
    pub loop_core: Rc<dyn LoopCore>,
    /// The symbol `kUsePromises`.
    pub use_promises: Persistent,
    /// `statValues`.
    pub stat_values: Persistent,
    /// `bigintStatValues`.
    pub bigint_stat_values: Persistent,
    /// `statFsValues`.
    pub statfs_values: Persistent,
    /// `bigintStatFsValues`.
    pub bigint_statfs_values: Persistent,
    /// The class `FileHandle`.
    pub file_handle_class: Cell<Option<Persistent>>,
}

/// Mode of a call.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Mode {
    /// Inline, errors are thrown.
    Sync,
    /// The `FSReqCallback` that receives the result.
    Callback(Value),
    /// A promise.
    Promise,
}

/// What the delivery of a reply needs besides the reply.
#[derive(Clone, Debug, Default)]
pub(crate) struct Post {
    /// The stat arrays hold 64-bit integers.
    pub bigint: bool,
    /// A missing entry is not an error: the result is `undefined`.
    pub no_throw_missing: bool,
    /// A path component that is not a directory counts as a missing entry.
    pub notdir_is_missing: bool,
    /// Buffers that a read fills, with the offset of the first byte.
    pub targets: Vec<(Value, usize)>,
}

/// Work of a call: runs inline or on a thread of the pool.
pub(crate) type Job = Box<dyn FnOnce() -> OpResult<Reply> + Send + 'static>;

/// State kept inside an `FSReqCallback` object: the identifier of its
/// request while it is outstanding.
#[derive(Default)]
pub(crate) struct ReqState {
    /// The request that was submitted for the object.
    pub request: Cell<Option<RequestId>>,
}

/// The mode that the argument `value` selects.
pub(crate) fn mode_of(scope: &mut dyn Scope, state: &FsState, value: Value) -> Mode {
    match scope.kind(value) {
        ValueKind::Undefined | ValueKind::Null => Mode::Sync,
        ValueKind::Symbol => {
            let promises = scope.persistent_get(state.use_promises);
            match promises {
                Some(symbol) if scope.strict_equals(symbol, value) => Mode::Promise,
                _ => Mode::Sync,
            }
        }
        ValueKind::Object | ValueKind::Function => Mode::Callback(value),
        _ => Mode::Sync,
    }
}

/// The error object of a failure.
pub(crate) fn error_value(scope: &mut dyn Scope, failure: &FsFailure) -> JsResult<Value> {
    let spec = failure.to_spec();
    scope.new_error(&spec)
}

/// Reports whether the failure means that the path is missing.
fn is_missing(failure: &FsFailure, notdir_counts: bool) -> bool {
    matches!(
        failure.errno(),
        Some(code) if code == named("ENOENT") || (notdir_counts && code == named("ENOTDIR"))
    )
}

/// Converts the names to an array in the encoding.
fn names_array(scope: &mut dyn Scope, names: &[Vec<u8>], encoding: Encoding) -> JsResult<Value> {
    let array = scope.new_array()?;
    for (index, name) in names.iter().enumerate() {
        let handles = scope.handle_scope_open();
        let value = encode_bytes(scope, name, encoding)?;
        let stored = scope.set(array, nurt_js::PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(index)), value);
        scope.handle_scope_close(handles);
        stored?;
    }
    Ok(array)
}

/// Converts the numbers to an array.
fn numbers_array(scope: &mut dyn Scope, numbers: &[u8]) -> JsResult<Value> {
    let items: Vec<Value> = numbers
        .iter()
        .map(|number| scope.number(f64::from(*number)))
        .collect();
    scope.new_array_from(&items)
}

/// Builds a typed array of the kind from the bytes.
fn typed_from_bytes(
    scope: &mut dyn Scope,
    kind: TypedArrayKind,
    bytes: Vec<u8>,
    length: usize,
) -> JsResult<Value> {
    let buffer = scope.new_array_buffer_from_vec(bytes)?;
    scope.new_typed_array(kind, buffer, 0, length)
}

/// Copies `bytes` into the buffer `target` at `offset`.
pub(crate) fn copy_into(scope: &mut dyn Scope, target: Value, offset: usize, bytes: &[u8]) {
    scope.with_bytes(target, &mut |slice: &mut [u8]| {
        if let Some(window) = slice.get_mut(offset..offset + bytes.len()) {
            window.copy_from_slice(bytes);
        }
    });
}

/// Turns a reply into the JavaScript value of the result. `own_arrays` is
/// `true` in promise mode, where stat results are fresh arrays instead of the
/// shared arrays of the binding.
pub(crate) fn deliver(
    scope: &mut dyn Scope,
    state: &FsState,
    reply: Reply,
    post: &Post,
    own_arrays: bool,
) -> JsResult<Value> {
    match reply {
        Reply::Undefined => Ok(scope.undefined()),
        Reply::Null => Ok(scope.null()),
        Reply::Build(builder) => (builder.0)(scope),
        Reply::DirEntries { entries, encoding } => {
            let array = scope.new_array()?;
            for (index, (name, kind)) in entries.iter().enumerate() {
                let handles = scope.handle_scope_open();
                let text = encode_bytes(scope, name, encoding)?;
                let kind = scope.number(f64::from(*kind));
                let first = scope.set(array, nurt_js::PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(index * 2)), text);
                let second = scope.set(
                    array,
                    nurt_js::PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(index * 2 + 1)),
                    kind,
                );
                scope.handle_scope_close(handles);
                first?;
                second?;
            }
            Ok(array)
        }
        Reply::Int(number) => Ok(scope.number(number as f64)),
        Reply::Bool(flag) => Ok(scope.boolean(flag)),
        Reply::Text(text) => scope.string(&text),
        Reply::Named(bytes, encoding) => encode_bytes(scope, &bytes, encoding),
        Reply::Bytes(bytes) => make_buffer(scope, bytes),
        Reply::Stat(record) => {
            let array = if own_arrays {
                new_stat_array(scope, STAT_FIELDS, post.bigint)?
            } else {
                let kept = if post.bigint {
                    state.bigint_stat_values
                } else {
                    state.stat_values
                };
                scope
                    .persistent_get(kept)
                    .ok_or_else(|| crate::errors::invalid_state("the stat array was released"))?
            };
            fill_array(scope, array, 0, &record.fields, post.bigint);
            Ok(array)
        }
        Reply::StatFs(record) => {
            let array = if own_arrays {
                new_stat_array(scope, STATFS_FIELDS, post.bigint)?
            } else {
                let kept = if post.bigint {
                    state.bigint_statfs_values
                } else {
                    state.statfs_values
                };
                scope
                    .persistent_get(kept)
                    .ok_or_else(|| crate::errors::invalid_state("the statfs array was released"))?
            };
            fill_array(scope, array, 0, &record.fields, post.bigint);
            Ok(array)
        }
        Reply::Names {
            names,
            types,
            encoding,
        } => {
            let list = names_array(scope, &names, encoding)?;
            match types {
                Some(kinds) => {
                    let kinds = numbers_array(scope, &kinds)?;
                    scope.new_array_from(&[list, kinds])
                }
                None => Ok(list),
            }
        }
        Reply::Recursive {
            names,
            types,
            counts,
            dirs,
            encoding,
        } => {
            let list = names_array(scope, &names, encoding)?;
            let kinds = typed_from_bytes(
                scope,
                TypedArrayKind::Uint8,
                types.unwrap_or_default(),
                names.len(),
            )?;
            let count_bytes: Vec<u8> = counts
                .iter()
                .flat_map(|count| count.to_le_bytes())
                .collect();
            let totals =
                typed_from_bytes(scope, TypedArrayKind::Uint32, count_bytes, counts.len())?;
            let directories = names_array(scope, &dirs, encoding)?;
            scope.new_array_from(&[list, kinds, totals, directories])
        }
        Reply::ReadInto(bytes) => {
            if let Some((target, offset)) = post.targets.first() {
                copy_into(scope, *target, *offset, &bytes);
            }
            Ok(scope.number(bytes.len() as f64))
        }
        Reply::ReadIntoMany(chunks) => {
            let mut total = 0usize;
            for (chunk, (target, offset)) in chunks.iter().zip(post.targets.iter()) {
                copy_into(scope, *target, *offset, chunk);
                total += chunk.len();
            }
            Ok(scope.number(total as f64))
        }
        Reply::Fd(fd) => Ok(scope.number(f64::from(fd))),
        Reply::FileHandle(fd) => {
            let class = state
                .file_handle_class
                .get()
                .and_then(|kept| scope.persistent_get(kept))
                .ok_or_else(|| crate::errors::invalid_state("FileHandle is not defined"))?;
            let descriptor = scope.number(f64::from(fd));
            scope.construct(class, &[descriptor])
        }
        Reply::Temp { path, encoding, fd } => {
            let name = encode_bytes(scope, &path, encoding)?;
            let descriptor = scope.number(f64::from(fd));
            scope.new_array_from(&[name, descriptor])
        }
        Reply::ReadFile { .. } | Reply::CopySpecial { .. } => Ok(scope.undefined()),
    }
}

/// Converts the completion of the work to an outcome.
fn outcome_of(completion: WorkCompletion, syscall: &'static str) -> OpResult<Reply> {
    match completion {
        WorkCompletion::Done(output) => match output.downcast::<OpResult<Reply>>() {
            Ok(outcome) => *outcome,
            Err(_) => Err(FsFailure::coded(
                "ERR_INTERNAL_ASSERTION",
                "the work of a file system call returned an unexpected result",
            )),
        },
        WorkCompletion::Canceled => {
            Err(FsFailure::Uv(UvException::new(named("ECANCELED"), syscall)))
        }
    }
}

/// Builds the work of the job that runs on a worker.
fn pending_work(job: Job) -> Box<dyn FnOnce() -> WorkOutput + Send> {
    Box::new(move || -> WorkOutput { Box::new(job()) as Box<dyn Any + Send> })
}

/// Builds the arguments of `job.ondone` from the outcome of the work.
pub(crate) type JobFinish = fn(&mut dyn Scope, &FsState, OpResult<Reply>) -> JsResult<Vec<Value>>;

/// Runs the work of a job object (`ReadFileJob`, `WriteFileJob`,
/// `CpDirJob`) on the thread pool and calls `this.ondone(...)` on the thread
/// of the loop with the arguments that `finish` builds.
pub(crate) fn spawn_job(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    this: Value,
    syscall: &'static str,
    job: Job,
    finish: JobFinish,
) -> JsResult<()> {
    let held = scope.persist(this, 1)?;
    let state_for_completion = state.clone();
    let completion = Box::new(
        move |scope: &mut dyn Scope, outcome: WorkCompletion| -> JsResult<()> {
            let object = scope.persistent_get(held);
            scope.persistent_delete(held);
            let Some(object) = object else {
                return Ok(());
            };
            if matches!(outcome, WorkCompletion::Canceled) {
                return Ok(());
            }
            let result = outcome_of(outcome, syscall);
            let arguments = finish(scope, &state_for_completion, result)?;
            let callback = scope.get_named(object, "ondone")?;
            if scope.is_callable(callback) {
                scope.call(callback, object, &arguments)?;
            }
            Ok(())
        },
    );
    state.loop_core.submit_work(pending_work(job), completion);
    Ok(())
}

/// Keeps the targets of the post processing alive.
fn keep_targets(scope: &mut dyn Scope, post: &Post) -> JsResult<Vec<(Persistent, usize)>> {
    let mut kept = Vec::with_capacity(post.targets.len());
    for (value, offset) in &post.targets {
        kept.push((scope.persist(*value, 1)?, *offset));
    }
    Ok(kept)
}

/// Restores the targets of the post processing.
fn restore_post(scope: &mut dyn Scope, post: &Post, kept: &[(Persistent, usize)]) -> Post {
    let mut targets = Vec::with_capacity(kept.len());
    for (handle, offset) in kept {
        if let Some(value) = scope.persistent_get(*handle) {
            targets.push((value, *offset));
        }
        scope.persistent_delete(*handle);
    }
    Post {
        bigint: post.bigint,
        no_throw_missing: post.no_throw_missing,
        notdir_is_missing: post.notdir_is_missing,
        targets,
    }
}

/// Runs a call in the mode that the argument `request_index` selects.
pub(crate) fn run(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
    request_index: usize,
    syscall: &'static str,
    job: Job,
    post: Post,
) -> JsResult<Value> {
    let argument = call.arg(scope, request_index);
    let mode = mode_of(scope, state, argument);
    run_in_mode(scope, state, mode, syscall, job, post)
}

/// Runs a call in the given mode.
pub(crate) fn run_in_mode(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    mode: Mode,
    syscall: &'static str,
    job: Job,
    post: Post,
) -> JsResult<Value> {
    match mode {
        Mode::Sync => match job() {
            Ok(reply) => deliver(scope, state, reply, &post, false),
            Err(failure)
                if post.no_throw_missing && is_missing(&failure, post.notdir_is_missing) =>
            {
                Ok(scope.undefined())
            }
            Err(failure) => Err(failure.into_thrown()),
        },
        Mode::Callback(request) => {
            let held = scope.persist(request, 1)?;
            let kept = keep_targets(scope, &post)?;
            let state_for_completion = state.clone();
            let completion = Box::new(
                move |scope: &mut dyn Scope, outcome: WorkCompletion| -> JsResult<()> {
                    let result = outcome_of(outcome, syscall);
                    let post = restore_post(scope, &post, &kept);
                    let Some(request) = scope.persistent_get(held) else {
                        scope.persistent_delete(held);
                        return Ok(());
                    };
                    scope.persistent_delete(held);
                    if let Ok(Some(data)) = scope.wrapped(request)
                        && let Ok(req_state) = data.downcast::<ReqState>() {
                            req_state.request.set(None);
                        }
                    let callback = scope.get_named(request, "oncomplete")?;
                    if !scope.is_callable(callback) {
                        return Ok(());
                    }
                    match result {
                        Err(failure)
                            if post.no_throw_missing
                                && is_missing(&failure, post.notdir_is_missing) =>
                        {
                            let none = scope.null();
                            scope.call(callback, request, &[none])?;
                        }
                        Err(failure) => {
                            let error = error_value(scope, &failure)?;
                            scope.call(callback, request, &[error])?;
                        }
                        Ok(reply) => {
                            let value = deliver(scope, &state_for_completion, reply, &post, false)?;
                            let none = scope.null();
                            if scope.kind(value) == ValueKind::Undefined {
                                scope.call(callback, request, &[none])?;
                            } else {
                                scope.call(callback, request, &[none, value])?;
                            }
                        }
                    }
                    Ok(())
                },
            );
            let id = state.loop_core.submit_work(pending_work(job), completion);
            if let Ok(Some(data)) = scope.wrapped(request)
                && let Ok(req_state) = data.downcast::<ReqState>() {
                    req_state.request.set(Some(id));
                }
            Ok(scope.undefined())
        }
        Mode::Promise => {
            let capability = scope.new_promise()?;
            let resolve = scope.persist(capability.resolve, 1)?;
            let reject = scope.persist(capability.reject, 1)?;
            let kept = keep_targets(scope, &post)?;
            let state_for_completion = state.clone();
            let completion = Box::new(
                move |scope: &mut dyn Scope, outcome: WorkCompletion| -> JsResult<()> {
                    let result = outcome_of(outcome, syscall);
                    let post = restore_post(scope, &post, &kept);
                    let resolve_function = scope.persistent_get(resolve);
                    let reject_function = scope.persistent_get(reject);
                    scope.persistent_delete(resolve);
                    scope.persistent_delete(reject);
                    let (Some(resolve_function), Some(reject_function)) =
                        (resolve_function, reject_function)
                    else {
                        return Ok(());
                    };
                    let nothing = scope.undefined();
                    match result {
                        Err(failure)
                            if post.no_throw_missing
                                && is_missing(&failure, post.notdir_is_missing) =>
                        {
                            scope.call(resolve_function, nothing, &[nothing])?;
                        }
                        Err(failure) => {
                            let error = error_value(scope, &failure)?;
                            scope.call(reject_function, nothing, &[error])?;
                        }
                        Ok(reply) => {
                            match deliver(scope, &state_for_completion, reply, &post, true) {
                                Ok(value) => {
                                    scope.call(resolve_function, nothing, &[value])?;
                                }
                                Err(_) => {
                                    let failure = FsFailure::coded(
                                        "ERR_FS_DELIVERY_FAILED",
                                        "the result of the file system call could not be created",
                                    );
                                    let error = error_value(scope, &failure)?;
                                    scope.call(reject_function, nothing, &[error])?;
                                }
                            }
                        }
                    }
                    Ok(())
                },
            );
            state.loop_core.submit_work(pending_work(job), completion);
            Ok(capability.promise)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Post, ReqState, is_missing};
    use crate::bindings::fs::errmap::{FsFailure, named, uv_failure};

    /// Covers the case: a post has no targets by default.
    #[test]
    fn a_post_has_no_targets_by_default() {
        let post = Post::default();
        assert!(post.targets.is_empty());
        assert!(!post.bigint);
        assert!(!post.no_throw_missing);
    }

    /// Covers the case: missing entries are enoent and enotdir.
    #[test]
    fn missing_entries_are_enoent_and_enotdir() {
        assert!(is_missing(
            &uv_failure(named("ENOENT"), "stat", "/x"),
            false
        ));
        assert!(is_missing(
            &uv_failure(named("ENOTDIR"), "stat", "/x"),
            true
        ));
        assert!(!is_missing(
            &uv_failure(named("ENOTDIR"), "lstat", "/x"),
            false
        ));
        assert!(!is_missing(
            &uv_failure(named("EACCES"), "stat", "/x"),
            true
        ));
        assert!(!is_missing(&FsFailure::coded("ERR_X", "x"), true));
    }

    /// Covers the case: a request state starts without a request.
    #[test]
    fn a_request_state_starts_without_a_request() {
        assert!(ReqState::default().request.get().is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
