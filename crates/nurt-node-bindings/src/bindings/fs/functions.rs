// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/functions.rs
// Responsibility:   The functions of internalBinding('fs'): argument reading and dispatch to the operations.
// Dependencies:     nurt_js, crate::bindings::fs::{ops, request, codec, cp, plan}
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The functions of the `fs` binding.
//!
//! Each function reads its arguments on the thread of the loop into owned
//! values, builds the work as a closure over them and gives it to
//! [`request::run`](super::request::run), which runs it in the mode that the
//! call asks for.

use std::path::PathBuf;
use std::rc::Rc;

use nurt_js::{CallInfo, JsResult, PropertyKey, Scope, ScopeExt, Value, ValueKind};

#[cfg_attr(windows, allow(unused_imports))]
use super::codec::path_from_bytes;
use super::codec::{
    Encoding, PathArg, encoding_arg, fd_at, flag_at, int_at, int_or, path_arg, path_at,
    position_of, read_view,
};
use super::cp::{self, CopyOptions};
use super::errmap::FsFailure;
use super::fdio::flags as open_flags;
use super::ops::{self, Reply};
use super::request::{FsState, Job, Mode, Post, run, run_in_mode};
use crate::errors;

type Handler = fn(&mut dyn Scope, &Rc<FsState>, &CallInfo<'_>) -> JsResult<Value>;

/// Defines the function in the exports.
fn define(
    scope: &mut dyn Scope,
    exports: Value,
    state: &Rc<FsState>,
    name: &str,
    length: u32,
    handler: Handler,
) -> JsResult<()> {
    let state = state.clone();
    scope.set_method(exports, name, length, move |scope, call| {
        handler(scope, &state, call)
    })
}

/// Converts the result to a unit result.
fn unit(result: super::errmap::OpResult<()>) -> super::errmap::OpResult<Reply> {
    result.map(|()| Reply::Undefined)
}

/// Returns the mode argument at the index.
fn mode_arg(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize, default: u32) -> u32 {
    num_traits::AsPrimitive::<u32>::as_(int_or(scope, call, index, i64::from(default)))
}

/// Returns the length of the view of the value.
fn view_length(scope: &mut dyn Scope, value: Value) -> Option<usize> {
    scope.view_info(value).map(|info| info.byte_length)
}

/// Copies the range of the value into the buffer.
fn copy_range(
    scope: &mut dyn Scope,
    value: Value,
    offset: usize,
    length: usize,
) -> Option<Vec<u8>> {
    let mut copied = None;
    scope.with_bytes(value, &mut |bytes: &mut [u8]| {
        copied = bytes
            .get(offset..offset.saturating_add(length))
            .map(<[u8]>::to_vec);
    });
    copied
}

/// Returns the buffer argument after checking its bounds.
fn buffer_checked(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    index: usize,
    offset: usize,
    length: usize,
) -> JsResult<Value> {
    let buffer = call.arg(scope, index);
    let Some(size) = view_length(scope, buffer) else {
        return Err(errors::invalid_arg_type(
            scope,
            "buffer",
            &["Buffer", "TypedArray", "DataView"],
            buffer,
        ));
    };
    if offset > size || length > size - offset {
        return Err(errors::node_error(
            nurt_js::ErrorKind::RangeError,
            errors::codes::ERR_BUFFER_OUT_OF_BOUNDS,
            "\"length\" is outside of buffer bounds",
        ));
    }
    Ok(buffer)
}

/// Returns the items of the array.
fn array_items(scope: &mut dyn Scope, array: Value, name: &str) -> JsResult<Vec<Value>> {
    if !scope.is_array(array) {
        return Err(errors::invalid_arg_type(scope, name, &["Array"], array));
    }
    let length = scope.array_length(array)?;
    let mut items = Vec::with_capacity(length as usize);
    for index in 0..length {
        items.push(scope.get(array, PropertyKey::Index(index))?);
    }
    Ok(items)
}

/// Reports that the function can only run synchronously.
fn sync_only(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    syscall: &'static str,
    job: Job,
) -> JsResult<Value> {
    run_in_mode(scope, state, Mode::Sync, syscall, job, Post::default())
}

/// Sets the context of the failure.
fn set_context(scope: &mut dyn Scope, context: Value, failure: &FsFailure) -> JsResult<()> {
    let errno = failure.errno().map_or(0.0, f64::from);
    scope.set_number(context, "errno", errno)?;
    scope.set_string(context, "code", &failure.code())?;
    let syscall = match failure {
        FsFailure::Uv(exception) => exception.syscall.clone(),
        FsFailure::Coded { .. } => String::from("write"),
    };
    scope.set_string(context, "syscall", &syscall)
}

/// Runs a write whose synchronous form reports a failure in the context
/// object that the caller passes instead of throwing.
fn run_write(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
    request_index: usize,
    context_index: usize,
    job: Job,
) -> JsResult<Value> {
    let request = call.arg(scope, request_index);
    let mode = super::request::mode_of(scope, state, request);
    let context = call.arg(scope, context_index);
    if let (Mode::Sync, ValueKind::Object) = (mode, scope.kind(context)) {
        return match job() {
            Ok(reply) => super::request::deliver(scope, state, reply, &Post::default(), false),
            Err(failure) => {
                set_context(scope, context, &failure)?;
                Ok(scope.undefined())
            }
        };
    }
    run_in_mode(scope, state, mode, "write", job, Post::default())
}

// ----- access, stat ----------------------------------------------------------

/// Checks the access to the path.
fn access(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let mode = num_traits::AsPrimitive::<i32>::as_(int_or(scope, call, 1, 0));
    run(
        scope,
        state,
        call,
        2,
        "access",
        Box::new(move || unit(ops::access_path(&path, mode))),
        Post::default(),
    )
}

/// Reports whether the path exists.
fn exists_sync(
    scope: &mut dyn Scope,
    _state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let exists = match path_arg(scope, value, "path") {
        Ok(path) => ops::exists_path(&path.path),
        Err(_) => false,
    };
    Ok(scope.boolean(exists))
}

/// Returns the status of the path for the internal module loader.
fn internal_module_stat(
    scope: &mut dyn Scope,
    _state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let last = call.args.len().saturating_sub(1);
    let path = path_at(scope, call, last, "path")?.path;
    Ok(scope.number(ops::module_stat(&path) as f64))
}

/// Returns the status of the path with the function.
fn stat_with(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
    follow: bool,
) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let bigint = flag_at(scope, call, 1);
    let throw_flag = call.arg(scope, 3);
    let no_throw = scope.as_bool(throw_flag) == Some(false);
    let syscall = if follow { "stat" } else { "lstat" };
    run(
        scope,
        state,
        call,
        2,
        syscall,
        Box::new(move || ops::stat_path(&path, follow).map(Reply::Stat)),
        Post {
            bigint,
            no_throw_missing: no_throw,
            notdir_is_missing: follow,
            targets: Vec::new(),
        },
    )
}

/// Returns the status of the path.
fn stat(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    stat_with(scope, state, call, true)
}

/// Returns the status of the path without following links.
fn lstat(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    stat_with(scope, state, call, false)
}

/// Returns the status of the descriptor.
fn fstat(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let bigint = flag_at(scope, call, 1);
    run(
        scope,
        state,
        call,
        2,
        "fstat",
        Box::new(move || ops::stat_fd(fd).map(Reply::Stat)),
        Post {
            bigint,
            ..Post::default()
        },
    )
}

/// Returns the status of the file system.
fn statfs(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let bigint = flag_at(scope, call, 1);
    run(
        scope,
        state,
        call,
        2,
        "statfs",
        Box::new(move || ops::statfs_path(&path).map(Reply::StatFs)),
        Post {
            bigint,
            ..Post::default()
        },
    )
}

// ----- descriptors -----------------------------------------------------------

/// Closes the descriptor.
fn close(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    run(
        scope,
        state,
        call,
        1,
        "close",
        Box::new(move || unit(ops::close_fd(fd))),
        Post::default(),
    )
}

/// Opens the file and returns its descriptor.
fn open(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let flags = num_traits::AsPrimitive::<i32>::as_(int_at(scope, call, 1, "flags")?);
    let mode = mode_arg(scope, call, 2, 0o666);
    run(
        scope,
        state,
        call,
        3,
        "open",
        Box::new(move || ops::open_file(&path, flags, mode).map(Reply::Fd)),
        Post::default(),
    )
}

/// Opens the file and returns its handle.
fn open_file_handle(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let flags = num_traits::AsPrimitive::<i32>::as_(int_at(scope, call, 1, "flags")?);
    let mode = mode_arg(scope, call, 2, 0o666);
    run(
        scope,
        state,
        call,
        3,
        "open",
        Box::new(move || ops::open_file(&path, flags, mode).map(Reply::FileHandle)),
        Post::default(),
    )
}

/// Reads from the descriptor into the buffer.
fn read(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let offset = num_traits::AsPrimitive::<usize>::as_(int_at(scope, call, 2, "offset")?.max(0));
    let length = num_traits::AsPrimitive::<usize>::as_(int_at(scope, call, 3, "length")?.max(0));
    let buffer = buffer_checked(scope, call, 1, offset, length)?;
    let position_value = call.arg(scope, 4);
    let position = position_of(scope, position_value);
    run(
        scope,
        state,
        call,
        5,
        "read",
        Box::new(move || ops::read_fd(fd, length, position).map(Reply::ReadInto)),
        Post {
            targets: vec![(buffer, offset)],
            ..Post::default()
        },
    )
}

/// Reads from the descriptor into several buffers.
fn read_buffers(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let array = call.arg(scope, 1);
    let items = array_items(scope, array, "buffers")?;
    let mut sizes = Vec::with_capacity(items.len());
    let mut targets = Vec::with_capacity(items.len());
    for item in items {
        let Some(size) = view_length(scope, item) else {
            return Err(errors::invalid_arg_type(
                scope,
                "buffers",
                &["Buffer", "TypedArray", "DataView"],
                item,
            ));
        };
        sizes.push(size);
        targets.push((item, 0usize));
    }
    let position_value = call.arg(scope, 2);
    let position = position_of(scope, position_value);
    run(
        scope,
        state,
        call,
        3,
        "read",
        Box::new(move || ops::read_fd_many(fd, &sizes, position).map(Reply::ReadIntoMany)),
        Post {
            targets,
            ..Post::default()
        },
    )
}

/// Writes the buffer to the descriptor.
fn write_buffer(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let offset = num_traits::AsPrimitive::<usize>::as_(int_at(scope, call, 2, "offset")?.max(0));
    let length = num_traits::AsPrimitive::<usize>::as_(int_at(scope, call, 3, "length")?.max(0));
    let buffer = buffer_checked(scope, call, 1, offset, length)?;
    let bytes = copy_range(scope, buffer, offset, length).unwrap_or_default();
    let position_value = call.arg(scope, 4);
    let position = position_of(scope, position_value);
    run_write(
        scope,
        state,
        call,
        5,
        6,
        Box::new(move || ops::write_fd(fd, &bytes, position).map(|count| Reply::Int(num_traits::AsPrimitive::<i64>::as_(count)))),
    )
}

/// Writes several buffers to the descriptor.
fn write_buffers(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let array = call.arg(scope, 1);
    let items = array_items(scope, array, "buffers")?;
    let mut chunks = Vec::with_capacity(items.len());
    for item in items {
        let Some(bytes) = read_view(scope, item) else {
            return Err(errors::invalid_arg_type(
                scope,
                "buffers",
                &["Buffer", "TypedArray", "DataView"],
                item,
            ));
        };
        chunks.push(bytes);
    }
    let position_value = call.arg(scope, 2);
    let position = position_of(scope, position_value);
    run(
        scope,
        state,
        call,
        3,
        "write",
        Box::new(move || {
            ops::write_fd_many(fd, &chunks, position).map(|count| Reply::Int(num_traits::AsPrimitive::<i64>::as_(count)))
        }),
        Post::default(),
    )
}

/// Writes the string to the descriptor.
fn write_string(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let text = call.arg(scope, 1);
    let position_value = call.arg(scope, 2);
    let position = position_of(scope, position_value);
    let encoding_value = call.arg(scope, 3);
    let encoding = encoding_arg(scope, encoding_value);
    let bytes = super::codec::decode_string(scope, text, encoding)?;
    run_write(
        scope,
        state,
        call,
        4,
        5,
        Box::new(move || ops::write_fd(fd, &bytes, position).map(|count| Reply::Int(num_traits::AsPrimitive::<i64>::as_(count)))),
    )
}

/// Reads the file as UTF-8 text.
fn read_file_utf8(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let first = call.arg(scope, 0);
    let flags = num_traits::AsPrimitive::<i32>::as_(int_or(scope, call, 1, 0));
    if scope.kind(first) == ValueKind::Number {
        let fd = fd_at(scope, call, 0)?;
        return sync_only(
            scope,
            state,
            "read",
            Box::new(move || {
                ops::read_fd_to_end(fd)
                    .map(|bytes| Reply::Text(String::from_utf8_lossy(&bytes).into_owned()))
            }),
        );
    }
    let path = path_arg(scope, first, "path")?.path;
    sync_only(
        scope,
        state,
        "open",
        Box::new(move || {
            ops::read_path_to_end(&path, flags)
                .map(|bytes| Reply::Text(String::from_utf8_lossy(&bytes).into_owned()))
        }),
    )
}

/// Writes the UTF-8 text to the file.
fn write_file_utf8(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let first = call.arg(scope, 0);
    let data = call.arg(scope, 1);
    let bytes = match scope.as_string(data) {
        Some(text) => text.into_bytes(),
        None => scope.to_rust_string(data)?.into_bytes(),
    };
    let default_flags = open_flags::O_WRONLY | open_flags::O_CREAT | open_flags::O_TRUNC;
    let flags = num_traits::AsPrimitive::<i32>::as_(int_or(scope, call, 2, i64::from(default_flags)));
    let mode = mode_arg(scope, call, 3, 0o666);
    if scope.kind(first) == ValueKind::Number {
        let fd = fd_at(scope, call, 0)?;
        return sync_only(
            scope,
            state,
            "write",
            Box::new(move || unit(ops::write_fd_all(fd, &bytes))),
        );
    }
    let path = path_arg(scope, first, "path")?.path;
    sync_only(
        scope,
        state,
        "open",
        Box::new(move || unit(ops::write_path(&path, bytes, flags, mode))),
    )
}

/// Truncates the file of the descriptor.
fn ftruncate(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let length = num_traits::AsPrimitive::<u64>::as_(int_or(scope, call, 1, 0).max(0));
    run(
        scope,
        state,
        call,
        2,
        "ftruncate",
        Box::new(move || unit(ops::truncate_fd(fd, length))),
        Post::default(),
    )
}

/// Flushes the data and the metadata of the file.
fn fsync(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    run(
        scope,
        state,
        call,
        1,
        "fsync",
        Box::new(move || unit(ops::sync_fd(fd))),
        Post::default(),
    )
}

/// Flushes the data of the file.
fn fdatasync(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    run(
        scope,
        state,
        call,
        1,
        "fdatasync",
        Box::new(move || unit(ops::data_sync_fd(fd))),
        Post::default(),
    )
}

/// Changes the mode of the file of the descriptor.
fn fchmod(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let mode = mode_arg(scope, call, 1, 0o666);
    run(
        scope,
        state,
        call,
        2,
        "fchmod",
        Box::new(move || unit(ops::chmod_fd(fd, mode))),
        Post::default(),
    )
}

/// Changes the owner of the file of the descriptor.
fn fchown(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let uid = num_traits::AsPrimitive::<u32>::as_(int_or(scope, call, 1, 0));
    let gid = num_traits::AsPrimitive::<u32>::as_(int_or(scope, call, 2, 0));
    run(
        scope,
        state,
        call,
        3,
        "fchown",
        Box::new(move || unit(ops::chown_fd(fd, uid, gid))),
        Post::default(),
    )
}

/// Returns the number argument at the index.
fn number_arg(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize) -> f64 {
    let value = call.arg(scope, index);
    scope.as_number(value).unwrap_or(0.0)
}

/// Changes the times of the file of the descriptor.
fn futimes(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = fd_at(scope, call, 0)?;
    let atime = number_arg(scope, call, 1);
    let mtime = number_arg(scope, call, 2);
    run(
        scope,
        state,
        call,
        3,
        "futime",
        Box::new(move || unit(ops::utimes_fd(fd, atime, mtime))),
        Post::default(),
    )
}

// ----- paths -----------------------------------------------------------------

/// Renames the path.
fn rename(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let from = path_at(scope, call, 0, "oldPath")?.path;
    let to = path_at(scope, call, 1, "newPath")?.path;
    run(
        scope,
        state,
        call,
        2,
        "rename",
        Box::new(move || unit(ops::rename_path(&from, &to))),
        Post::default(),
    )
}

/// Removes the directory.
fn rmdir(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    run(
        scope,
        state,
        call,
        1,
        "rmdir",
        Box::new(move || unit(ops::remove_dir(&path))),
        Post::default(),
    )
}

/// Removes the path synchronously.
fn rm_sync(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let retries = num_traits::AsPrimitive::<u32>::as_(int_or(scope, call, 1, 0).max(0));
    let recursive = flag_at(scope, call, 2);
    let delay = num_traits::AsPrimitive::<u64>::as_(int_or(scope, call, 3, 100).max(0));
    sync_only(
        scope,
        state,
        "rm",
        Box::new(move || unit(ops::remove_tree(&path, retries, recursive, delay))),
    )
}

/// Removes the file.
fn unlink(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    run(
        scope,
        state,
        call,
        1,
        "unlink",
        Box::new(move || unit(ops::remove_file(&path))),
        Post::default(),
    )
}

/// Creates the directory.
fn mkdir(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let mode = mode_arg(scope, call, 1, 0o777);
    let recursive = flag_at(scope, call, 2);
    run(
        scope,
        state,
        call,
        3,
        "mkdir",
        Box::new(move || {
            if recursive {
                ops::mkdir_all(&path, mode).map(|first| match first {
                    Some(created) => Reply::Text(ops::text_of(&created)),
                    None => Reply::Undefined,
                })
            } else {
                unit(ops::mkdir_one(&path, mode))
            }
        }),
        Post::default(),
    )
}

/// Returns the encoding argument at the index.
fn encoding_at(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize) -> Encoding {
    let value = call.arg(scope, index);
    encoding_arg(scope, value)
}

/// Lists the entries of the directory.
fn readdir(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let encoding = encoding_at(scope, call, 1);
    let with_types = flag_at(scope, call, 2);
    run(
        scope,
        state,
        call,
        3,
        "scandir",
        Box::new(move || ops::read_dir(&path, encoding, with_types)),
        Post::default(),
    )
}

/// Lists the entries of the directory recursively.
fn readdir_recursive(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let encoding = encoding_at(scope, call, 1);
    let with_types = flag_at(scope, call, 2);
    run(
        scope,
        state,
        call,
        3,
        "scandir",
        Box::new(move || ops::read_dir_recursive(&path, encoding, with_types)),
        Post::default(),
    )
}

/// Creates a hard link.
fn link(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let existing = path_at(scope, call, 0, "existingPath")?.path;
    let new = path_at(scope, call, 1, "newPath")?.path;
    run(
        scope,
        state,
        call,
        2,
        "link",
        Box::new(move || unit(ops::hard_link_path(&existing, &new))),
        Post::default(),
    )
}

/// Creates a symbolic link.
fn symlink(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = path_at(scope, call, 0, "target")?.path;
    let link = path_at(scope, call, 1, "path")?.path;
    let flags = num_traits::AsPrimitive::<i32>::as_(int_or(scope, call, 2, 0));
    run(
        scope,
        state,
        call,
        3,
        "symlink",
        Box::new(move || unit(ops::symlink_path(&target, &link, flags))),
        Post::default(),
    )
}

/// Returns the target of the symbolic link.
fn readlink(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let encoding = encoding_at(scope, call, 1);
    run(
        scope,
        state,
        call,
        2,
        "readlink",
        Box::new(move || ops::read_link_path(&path, encoding)),
        Post::default(),
    )
}

/// Returns the canonical path.
fn realpath(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let encoding = encoding_at(scope, call, 1);
    run(
        scope,
        state,
        call,
        2,
        "realpath",
        Box::new(move || ops::real_path(&path, encoding)),
        Post::default(),
    )
}

/// Copies the file.
fn copy_file(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let src = path_at(scope, call, 0, "src")?.path;
    let dest = path_at(scope, call, 1, "dest")?.path;
    let mode = num_traits::AsPrimitive::<i32>::as_(int_or(scope, call, 2, 0));
    run(
        scope,
        state,
        call,
        3,
        "copyfile",
        Box::new(move || unit(ops::copy_file(&src, &dest, mode))),
        Post::default(),
    )
}

/// Changes the mode of the path.
fn chmod(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let mode = mode_arg(scope, call, 1, 0o666);
    run(
        scope,
        state,
        call,
        2,
        "chmod",
        Box::new(move || unit(ops::chmod_path(&path, mode))),
        Post::default(),
    )
}

/// Changes the owner of the path with the function.
fn chown_with(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
    follow: bool,
) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let uid = num_traits::AsPrimitive::<u32>::as_(int_or(scope, call, 1, 0));
    let gid = num_traits::AsPrimitive::<u32>::as_(int_or(scope, call, 2, 0));
    run(
        scope,
        state,
        call,
        3,
        if follow { "chown" } else { "lchown" },
        Box::new(move || unit(ops::chown_path(&path, uid, gid, follow))),
        Post::default(),
    )
}

/// Changes the owner of the path.
fn chown(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    chown_with(scope, state, call, true)
}

/// Changes the owner of the link itself.
fn lchown(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    chown_with(scope, state, call, false)
}

/// Changes the times of the path with the function.
fn utimes_with(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
    follow: bool,
) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    let atime = number_arg(scope, call, 1);
    let mtime = number_arg(scope, call, 2);
    run(
        scope,
        state,
        call,
        3,
        if follow { "utime" } else { "lutime" },
        Box::new(move || unit(ops::utimes_path(&path, atime, mtime, follow))),
        Post::default(),
    )
}

/// Changes the times of the path.
fn utimes(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    utimes_with(scope, state, call, true)
}

/// Changes the times of the link itself.
fn lutimes(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    utimes_with(scope, state, call, false)
}

/// Creates a unique temporary directory.
fn mkdtemp(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let prefix = path_at(scope, call, 0, "prefix")?.path;
    let encoding = encoding_at(scope, call, 1);
    run(
        scope,
        state,
        call,
        2,
        "mkdtemp",
        Box::new(move || ops::make_temp_dir(&prefix, encoding)),
        Post::default(),
    )
}

/// Creates a unique temporary file.
fn mkstemp(scope: &mut dyn Scope, state: &Rc<FsState>, call: &CallInfo<'_>) -> JsResult<Value> {
    let prefix = path_at(scope, call, 0, "prefix")?.path;
    let encoding = encoding_at(scope, call, 1);
    run(
        scope,
        state,
        call,
        2,
        "mkstemp",
        Box::new(move || ops::make_temp_file(&prefix, encoding)),
        Post::default(),
    )
}

// ----- copy, module resolution -------------------------------------------------

/// Checks the paths of a synchronous copy.
fn cp_sync_check_paths(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let src = path_at(scope, call, 0, "src")?.path;
    let dest = path_at(scope, call, 1, "dest")?.path;
    let dereference = flag_at(scope, call, 2);
    let recursive = flag_at(scope, call, 3);
    sync_only(
        scope,
        state,
        "cp",
        Box::new(move || unit(cp::check_paths(&src, &dest, dereference, recursive))),
    )
}

/// Overrides the destination file in a synchronous copy.
fn cp_sync_override_file(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let src = path_at(scope, call, 0, "src")?.path;
    let dest = path_at(scope, call, 1, "dest")?.path;
    let mode = num_traits::AsPrimitive::<i32>::as_(int_or(scope, call, 2, 0));
    let preserve = flag_at(scope, call, 3);
    sync_only(
        scope,
        state,
        "cp",
        Box::new(move || unit(cp::override_file(&src, &dest, mode, preserve))),
    )
}

/// Copies a directory synchronously.
fn cp_sync_copy_dir(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let src = path_at(scope, call, 0, "src")?.path;
    let dest = path_at(scope, call, 1, "dest")?.path;
    let options = CopyOptions {
        force: flag_at(scope, call, 2),
        dereference: flag_at(scope, call, 3),
        error_on_exist: flag_at(scope, call, 4),
        verbatim_symlinks: flag_at(scope, call, 5),
        preserve_timestamps: flag_at(scope, call, 6),
        fresh_destination: false,
        copyfile_flags: 0,
    };
    sync_only(
        scope,
        state,
        "cp",
        Box::new(move || cp::copy_tree(&src, &dest, &options)),
    )
}

/// Returns the format of a file without an extension.
fn extensionless_format(
    scope: &mut dyn Scope,
    _state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let path = path_at(scope, call, 0, "path")?.path;
    Ok(scope.number(ops::extensionless_format(&path) as f64))
}

/// Path of a `file:` URL given as a string; `None` for any other text.
fn file_url_to_path(text: &str) -> Option<PathBuf> {
    let rest = text.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let mut bytes = Vec::with_capacity(rest.len());
    let source = rest.as_bytes();
    let mut index = 0;
    while let Some(&byte) = source.get(index) {
        if byte == b'%' && index + 2 < source.len() {
            let pair = std::str::from_utf8(source.get(index + 1..index + 3)?).ok()?;
            bytes.push(u8::from_str_radix(pair, 16).ok()?);
            index += 3;
        } else {
            bytes.push(byte);
            index += 1;
        }
    }
    #[cfg(windows)]
    let path = {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let trimmed = text.strip_prefix('/').unwrap_or(&text);
        PathBuf::from(trimmed.replace('/', "\\"))
    };
    #[cfg(not(windows))]
    let path = path_from_bytes(bytes);
    Some(path)
}

/// Resolves the main entry of a package in the legacy way.
fn legacy_main_resolve(
    scope: &mut dyn Scope,
    _state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let package: PathArg = path_at(scope, call, 0, "packageJSONUrl")?;
    let main_value = call.arg(scope, 1);
    let main = scope.as_string(main_value);
    if let Some(index) = ops::legacy_main_resolve(&package.path, main.as_deref()) {
        return Ok(scope.number(index as f64));
    }
    let base_value = call.arg(scope, 2);
    let Some(base_text) = scope.as_string(base_value) else {
        return Err(errors::invalid_arg_type(
            scope,
            "base",
            &["string", "URL"],
            base_value,
        ));
    };
    let base = file_url_to_path(&base_text)
        .map(|path| ops::text_of(&path))
        .unwrap_or(base_text);
    let initial = match &main {
        Some(main) => ops::text_of(&package.path.join(main)),
        None => format!("{}.js", ops::text_of(&package.path.join("index"))),
    };
    Err(errors::node_error(
        nurt_js::ErrorKind::Error,
        "ERR_MODULE_NOT_FOUND",
        format!("Cannot find package '{initial}' imported from {base}"),
    ))
}

/// `handleToFd(handle, flags)`: the descriptor of a `HANDLE` given as a
/// bigint by `windowsHandle` of `fs.createReadStream` and
/// `fs.createWriteStream`. The descriptor owns the handle, as with
/// `_open_osfhandle`; `flags` is not needed by the table of descriptors.
#[cfg(windows)]
fn handle_to_fd(
    scope: &mut dyn Scope,
    _state: &Rc<FsState>,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let Some((handle, _exact)) = scope.as_bigint_i64(value) else {
        return Err(errors::invalid_arg_type(scope, "handle", &["bigint"], value));
    };
    match super::fdio::adopt_handle(handle as isize) {
        Ok(fd) => Ok(scope.number(f64::from(fd))),
        Err(error) => Err(errors::node_error(
            nurt_js::ErrorKind::Error,
            "EBADF",
            format!("EBADF: bad file descriptor, handleToFd ({error})"),
        )),
    }
}

/// Defines the functions on `exports`.
pub(super) fn register_functions(
    scope: &mut dyn Scope,
    state: &Rc<FsState>,
    exports: Value,
) -> JsResult<()> {
    let table: &[(&str, u32, Handler)] = &[
        ("getFormatOfExtensionlessFile", 1, extensionless_format),
        ("access", 3, access),
        ("close", 2, close),
        ("existsSync", 1, exists_sync),
        ("open", 4, open),
        ("openFileHandle", 4, open_file_handle),
        ("read", 6, read),
        ("readFileUtf8", 2, read_file_utf8),
        ("readBuffers", 4, read_buffers),
        ("fdatasync", 2, fdatasync),
        ("fsync", 2, fsync),
        ("rename", 3, rename),
        ("ftruncate", 3, ftruncate),
        ("rmdir", 2, rmdir),
        ("rmSync", 4, rm_sync),
        ("mkdir", 4, mkdir),
        ("readdir", 4, readdir),
        ("readdirRecursive", 4, readdir_recursive),
        ("internalModuleStat", 1, internal_module_stat),
        ("stat", 4, stat),
        ("lstat", 4, lstat),
        ("fstat", 4, fstat),
        ("statfs", 3, statfs),
        ("link", 3, link),
        ("symlink", 4, symlink),
        ("readlink", 3, readlink),
        ("unlink", 2, unlink),
        ("writeBuffer", 7, write_buffer),
        ("writeBuffers", 4, write_buffers),
        ("writeString", 6, write_string),
        ("writeFileUtf8", 4, write_file_utf8),
        ("realpath", 3, realpath),
        ("copyFile", 4, copy_file),
        ("chmod", 3, chmod),
        ("fchmod", 3, fchmod),
        ("chown", 4, chown),
        ("fchown", 4, fchown),
        ("lchown", 4, lchown),
        ("utimes", 4, utimes),
        ("futimes", 4, futimes),
        ("lutimes", 4, lutimes),
        ("mkdtemp", 3, mkdtemp),
        ("mkstemp", 3, mkstemp),
        ("cpSyncCheckPaths", 4, cp_sync_check_paths),
        ("cpSyncOverrideFile", 4, cp_sync_override_file),
        ("cpSyncCopyDir", 7, cp_sync_copy_dir),
        ("legacyMainResolve", 3, legacy_main_resolve),
    ];
    for (name, length, handler) in table {
        define(scope, exports, state, name, *length, *handler)?;
    }
    #[cfg(windows)]
    define(scope, exports, state, "handleToFd", 2, handle_to_fd)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Covers the case: file urls become paths.
    #[test]
    #[cfg(not(windows))]
    fn file_urls_become_paths() {
        use super::file_url_to_path;

        assert_eq!(
            file_url_to_path("file:///tmp/a%20b/c.js"),
            Some(std::path::PathBuf::from("/tmp/a b/c.js"))
        );
        assert_eq!(file_url_to_path("https://example.com/x"), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
