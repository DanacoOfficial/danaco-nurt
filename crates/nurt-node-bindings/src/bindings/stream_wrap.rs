// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/stream_wrap.rs
// Responsibility:   The internalBinding('stream_wrap') binding and the stream core shared by TTY, Pipe and TCP handles.
// Dependencies:     nurt_js, crate::environment, crate::loop_api, crate::uv, crate::bindings::buffer
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `stream_wrap` binding and the stream handles.
//!
//! `lib/internal/stream_base_commons.js` drives a stream handle through the
//! methods of `StreamBase` of Node and the shared `Int32Array`
//! `streamBaseState`:
//!
//! | Index | Field |
//! |---|---|
//! | 0 `kReadBytesOrError` | bytes of the chunk passed to `onread`, or a negative error code (`UV_EOF` at the end) |
//! | 1 `kArrayBufferOffset` | offset of the chunk in its `ArrayBuffer` (always 0) |
//! | 2 `kBytesWritten` | bytes of the last write |
//! | 3 `kLastWriteErr` | error of the last write, 0 on success |
//! | 4 `kLastWriteWasAsync` | whether the last write is still pending (always 0) |
//!
//! Writes complete synchronously: a write method returns 0 or a negative error
//! code and never a `WriteWrap`, which `afterWriteDispatched` accepts. Reading
//! runs on a thread per handle that blocks on the descriptor and posts every
//! chunk to the loop; while the handle reads, a loop handle keeps the loop
//! alive, and chunks that arrive after `readStop` wait for the next
//! `readStart`. `shutdown` ends the writing side and returns 1 (done
//! synchronously). `close(callback)` calls the callback in the pending phase.
//!
//! The write methods accept the optional third argument of `Pipe` handles of
//! the IPC kind, a handle to send over the channel; `ipc_handle` sends its
//! descriptor with the message on Unix and receives it on the reading side,
//! which stores the new handle in `pendingHandle` before `onread`. On Windows
//! a write with a handle fails.
//! On Unix a socket (the channel of a forked child) is an `Endpoint::Unix`;
//! closing it shuts both directions down, so the reading thread and the peer
//! see the end of the stream even while a duplicate of the descriptor lives.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, JsResult, MemberSpec, NativeFn, Persistent, PropertyKey, Scope, ScopeExt,
    TypedArrayKind, Value, ValueKind, native_fn,
};

use crate::bindings::buffer::{EncodingId, encode_units};
use crate::bindings::ipc_handle::{self, Received};
use crate::environment::Environment;
use crate::loop_api::{HandleCallback, HandleId, HandleKind};
use crate::uv;

/// Host data key of `streamBaseState`.
const STATE_KEY: &str = "stream.state";
pub(crate) const READ_BYTES_OR_ERROR: usize = 0;
pub(crate) const ARRAY_BUFFER_OFFSET: usize = 1;
pub(crate) const BYTES_WRITTEN: usize = 2;
pub(crate) const LAST_WRITE_ERROR: usize = 3;
pub(crate) const LAST_WRITE_WAS_ASYNC: usize = 4;
const STATE_FIELDS: usize = 5;
/// Size of one read.
const READ_CHUNK: usize = 64 * 1024;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let state = state_array(scope)?;
    scope.set_named(exports, "streamBaseState", state)?;
    scope.set_number(exports, "kReadBytesOrError", READ_BYTES_OR_ERROR as f64)?;
    scope.set_number(exports, "kArrayBufferOffset", ARRAY_BUFFER_OFFSET as f64)?;
    scope.set_number(exports, "kBytesWritten", BYTES_WRITTEN as f64)?;
    scope.set_number(exports, "kLastWriteErr", LAST_WRITE_ERROR as f64)?;
    scope.set_number(exports, "kLastWriteWasAsync", LAST_WRITE_WAS_ASYNC as f64)?;
    for name in ["ShutdownWrap", "WriteWrap"] {
        let class = scope.new_class(ClassSpec::new(name, 0, native_fn(|_scope, call| Ok(call.this))))?;
        scope.set_named(exports, name, class)?;
    }
    let base = scope.new_class(stream_class("LibuvStreamWrap", native_fn(|_scope, _call| {
        Err(crate::errors::node_error(
            nurt_js::ErrorKind::TypeError,
            "ERR_ILLEGAL_CONSTRUCTOR",
            "Illegal constructor",
        ))
    })))?;
    scope.set_named(exports, "LibuvStreamWrap", base)?;
    Ok(())
}

/// The shared `streamBaseState` array, created on first use.
pub(crate) fn state_array(scope: &mut dyn Scope) -> JsResult<Value> {
    if let Some(kept) = scope.host_data_as::<Persistent>(STATE_KEY)
        && let Some(array) = scope.persistent_get(*kept)
    {
        return Ok(array);
    }
    let storage = scope.new_array_buffer(STATE_FIELDS * 4)?;
    let array = scope.new_typed_array(TypedArrayKind::Int32, storage, 0, STATE_FIELDS)?;
    let kept = scope.persist(array, 1)?;
    scope.store_host_data(STATE_KEY, kept);
    Ok(array)
}

/// Stores the given value at the given index of the shared state array.
fn set_state(scope: &mut dyn Scope, index: usize, value: i32) -> JsResult<()> {
    let array = state_array(scope)?;
    scope.with_bytes(array, &mut |bytes: &mut [u8]| {
        if let Some(slot) = bytes.get_mut(index * 4..index * 4 + 4) {
            slot.copy_from_slice(&value.to_ne_bytes());
        }
    });
    Ok(())
}

/// A readable and writable endpoint of a stream handle.
pub(crate) enum Endpoint {
    /// A descriptor or handle of the system: a terminal, a pipe, a file.
    File(std::fs::File),
    /// A TCP connection.
    Tcp(std::net::TcpStream),
    /// A Unix domain socket: the channel between a process and its child.
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
    /// A Windows named pipe opened for overlapped I/O; clones share the pipe.
    #[cfg(windows)]
    Pipe(std::sync::Arc<crate::windows_pipe::Pipe>),
    /// A standard stream of the process (0, 1 or 2) through the standard
    /// library, which writes Unicode to a Windows console.
    Standard(i32),
}

impl Endpoint {
    /// The descriptor number of the endpoint, when it has one.
    pub(crate) fn raw_fd(&self) -> Option<i32> {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd as _;
            match self {
                Endpoint::File(file) => Some(file.as_raw_fd()),
                Endpoint::Tcp(stream) => Some(stream.as_raw_fd()),
                Endpoint::Unix(stream) => Some(stream.as_raw_fd()),
                Endpoint::Standard(fd) => Some(*fd),
            }
        }
        #[cfg(not(unix))]
        {
            None
        }
    }

    /// Writes `data` and, when `handle` is a descriptor, sends it with the
    /// first bytes; only a Unix socket can carry a descriptor.
    fn write_message(&mut self, data: &[u8], handle: Option<i32>) -> std::io::Result<()> {
        let Some(fd) = handle else {
            return self.write_all(data);
        };
        #[cfg(unix)]
        if let Endpoint::Unix(stream) = self {
            return ipc_handle::send(stream, data, fd);
        }
        let _ = fd;
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
    }

    /// Reads into `buffer` and returns the count with a descriptor that came
    /// with the bytes over a Unix socket.
    fn read_message(&mut self, buffer: &mut [u8]) -> std::io::Result<(usize, Option<Received>)> {
        #[cfg(unix)]
        if let Endpoint::Unix(stream) = self {
            return ipc_handle::receive(stream, buffer);
        }
        self.read(buffer).map(|count| (count, None))
    }

    /// Duplicates the endpoint by cloning its underlying handle.
    fn try_clone(&self) -> std::io::Result<Endpoint> {
        Ok(match self {
            Endpoint::File(file) => Endpoint::File(file.try_clone()?),
            Endpoint::Tcp(stream) => Endpoint::Tcp(stream.try_clone()?),
            #[cfg(unix)]
            Endpoint::Unix(stream) => Endpoint::Unix(stream.try_clone()?),
            #[cfg(windows)]
            Endpoint::Pipe(pipe) => Endpoint::Pipe(pipe.clone()),
            Endpoint::Standard(fd) => Endpoint::Standard(*fd),
        })
    }

    /// Reads bytes from the endpoint into the buffer and returns their number.
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Endpoint::File(file) => file.read(buffer),
            Endpoint::Tcp(stream) => stream.read(buffer),
            #[cfg(unix)]
            Endpoint::Unix(stream) => stream.read(buffer),
            #[cfg(windows)]
            Endpoint::Pipe(pipe) => pipe.read(buffer),
            Endpoint::Standard(0) => std::io::stdin().read(buffer),
            Endpoint::Standard(_) => Ok(0),
        }
    }

    /// Writes the whole data to the endpoint.
    fn write_all(&mut self, data: &[u8]) -> std::io::Result<()> {
        match self {
            Endpoint::File(file) => {
                file.write_all(data)?;
                file.flush()
            }
            Endpoint::Tcp(stream) => stream.write_all(data),
            #[cfg(unix)]
            Endpoint::Unix(stream) => stream.write_all(data),
            #[cfg(windows)]
            Endpoint::Pipe(pipe) => pipe.write_all(data),
            Endpoint::Standard(2) => {
                let mut stream = std::io::stderr().lock();
                stream.write_all(data)?;
                stream.flush()
            }
            Endpoint::Standard(_) => {
                let mut stream = std::io::stdout().lock();
                stream.write_all(data)?;
                stream.flush()
            }
        }
    }

    /// Shuts down the endpoint.
    fn shutdown(&mut self) {
        match self {
            Endpoint::Tcp(stream) => {
                stream.shutdown(std::net::Shutdown::Write).ok();
            }
            #[cfg(unix)]
            Endpoint::Unix(stream) => {
                stream.shutdown(std::net::Shutdown::Write).ok();
            }
            #[cfg(windows)]
            Endpoint::Pipe(pipe) => pipe.shutdown(),
            _ => {}
        }
    }

    /// Ends both directions of a Unix socket, which wakes a thread blocked in
    /// a read and lets the peer see the end of the stream; cancels the
    /// operations of a Windows named pipe.
    #[cfg_attr(not(any(unix, windows)), allow(clippy::unused_self, reason = "only sockets and pipes are shut down on close"))]
    fn hang_up(&self) {
        #[cfg(unix)]
        if let Endpoint::Unix(stream) = self {
            stream.shutdown(std::net::Shutdown::Both).ok();
        }
        #[cfg(windows)]
        if let Endpoint::Pipe(pipe) = self {
            pipe.hang_up();
        }
    }
}

/// An event that a reading thread posts.
enum ReadEvent {
    /// Bytes, with the handle that the peer sent along with them.
    Data(Vec<u8>, Option<Received>),
    End,
    Error(i32),
}

/// The state of a stream handle object.
pub(crate) struct StreamState {
    /// The endpoint; `None` before `open` and after `close`.
    pub(crate) endpoint: RefCell<Option<Endpoint>>,
    /// The descriptor number reported by `fd`, -1 when unknown.
    pub(crate) fd: Cell<i32>,
    reading: Cell<bool>,
    reader_started: Cell<bool>,
    queue: RefCell<VecDeque<ReadEvent>>,
    loop_handle: Cell<Option<HandleId>>,
    referenced: Cell<bool>,
    target: Cell<Option<Persistent>>,
    bytes_read: Cell<f64>,
    bytes_written: Cell<f64>,
    closed: Cell<bool>,
    /// Data specific to the kind of the handle (the mode of a TTY).
    pub(crate) extra: Cell<i32>,
    /// Whether a duplicate of the descriptor was sent to another process, so
    /// that closing the handle must not shut the connection down.
    pub(crate) shared: Cell<bool>,
}

impl StreamState {
    /// A stream state without an endpoint.
    pub(crate) fn new() -> StreamState {
        StreamState {
            endpoint: RefCell::new(None),
            fd: Cell::new(-1),
            reading: Cell::new(false),
            reader_started: Cell::new(false),
            queue: RefCell::new(VecDeque::new()),
            loop_handle: Cell::new(None),
            referenced: Cell::new(true),
            target: Cell::new(None),
            bytes_read: Cell::new(0.0),
            bytes_written: Cell::new(0.0),
            closed: Cell::new(false),
            extra: Cell::new(0),
            shared: Cell::new(false),
        }
    }
}

/// The stream state behind `this` of a call.
pub(crate) fn stream_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<StreamState>> {
    if !matches!(scope.kind(value), ValueKind::Object) {
        return Err(crate::errors::invalid_this("StreamBase"));
    }
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<StreamState>().ok())
        .ok_or_else(|| crate::errors::invalid_this("StreamBase"))
}

/// The endpoint of the descriptor `fd`: the standard streams through the
/// standard library, other descriptors through a duplicate.
pub(crate) fn endpoint_for(fd: i32) -> std::io::Result<Endpoint> {
    if (0..=2).contains(&fd) {
        Ok(Endpoint::Standard(fd))
    } else {
        endpoint_of_fd(fd)
    }
}

/// An endpoint over a duplicate of the descriptor `fd` of the process.
#[cfg(unix)]
#[allow(unsafe_code, reason = "the descriptor number comes from JavaScript and is borrowed only to duplicate it")]
pub(crate) fn endpoint_of_fd(fd: i32) -> std::io::Result<Endpoint> {
    use std::os::fd::BorrowedFd;
    if fd < 0 {
        return Err(std::io::Error::from_raw_os_error(libc::EBADF));
    }
    // SAFETY: the descriptor is only borrowed for the duplication below; a
    // closed descriptor makes the duplication fail with EBADF.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    let owned = borrowed.try_clone_to_owned()?;
    Ok(Endpoint::File(std::fs::File::from(owned)))
}

/// An endpoint over a duplicate of the standard handle `fd` (0, 1 or 2).
#[cfg(windows)]
pub(crate) fn endpoint_of_fd(fd: i32) -> std::io::Result<Endpoint> {
    use std::os::windows::io::AsHandle;
    let owned = match fd {
        0 => std::io::stdin().as_handle().try_clone_to_owned()?,
        1 => std::io::stdout().as_handle().try_clone_to_owned()?,
        2 => std::io::stderr().as_handle().try_clone_to_owned()?,
        _ => return Err(std::io::Error::from(std::io::ErrorKind::Unsupported)),
    };
    Ok(Endpoint::File(std::fs::File::from(owned)))
}

/// Delivers the read event to the target callback.
fn post_event(scope: &mut dyn Scope, target: Persistent, event: ReadEvent) -> JsResult<()> {
    let Some(this) = scope.persistent_get(target) else {
        return Ok(());
    };
    let Ok(state) = stream_of(scope, this) else {
        return Ok(());
    };
    if state.closed.get() {
        return Ok(());
    }
    if !state.reading.get() {
        state.queue.borrow_mut().push_back(event);
        return Ok(());
    }
    emit(scope, this, &state, event)
}

/// Passes a chunk, an end or an error to `onread` of the handle, after it has
/// stored the handle that came with the chunk in `pendingHandle`.
fn emit(scope: &mut dyn Scope, this: Value, state: &StreamState, event: ReadEvent) -> JsResult<()> {
    let callback = scope.get(this, PropertyKey::Name("onread"))?;
    if !scope.is_callable(callback) {
        return Ok(());
    }
    match event {
        ReadEvent::Data(bytes, received) => {
            if let Some(received) = received {
                let pending = ipc_handle::adopt(scope, received)?;
                scope.set(this, PropertyKey::Name("pendingHandle"), pending)?;
            }
            state.bytes_read.set(state.bytes_read.get() + bytes.len() as f64);
            set_state(scope, READ_BYTES_OR_ERROR, num_traits::AsPrimitive::<i32>::as_(bytes.len()))?;
            set_state(scope, ARRAY_BUFFER_OFFSET, 0)?;
            let buffer = scope.new_array_buffer_from_vec(bytes)?;
            scope.call(callback, this, &[buffer])?;
        }
        ReadEvent::End | ReadEvent::Error(_) => {
            let code = match event {
                ReadEvent::Error(code) => code,
                _ => uv::UV_EOF,
            };
            stop_loop_handle(scope, state)?;
            set_state(scope, READ_BYTES_OR_ERROR, code)?;
            let undefined = scope.undefined();
            scope.call(callback, this, &[undefined])?;
        }
    }
    Ok(())
}

/// Ensures that the stream has a handle that keeps the event loop alive.
fn ensure_loop_handle(scope: &mut dyn Scope, state: &StreamState) -> JsResult<()> {
    let environment = Environment::from_scope(scope)?;
    let core = environment.loop_core();
    let id = match state.loop_handle.get() {
        Some(id) => id,
        None => {
            let idle: HandleCallback = Rc::new(|_scope: &mut dyn Scope| Ok(()));
            let id = core.create_handle(HandleKind::Generic, idle);
            state.loop_handle.set(Some(id));
            id
        }
    };
    core.handle_start(id);
    if state.referenced.get() {
        core.handle_ref(id);
    } else {
        core.handle_unref(id);
    }
    Ok(())
}

/// Releases the loop handle of the stream when it exists.
fn stop_loop_handle(scope: &mut dyn Scope, state: &StreamState) -> JsResult<()> {
    if let Some(id) = state.loop_handle.get() {
        let environment = Environment::from_scope(scope)?;
        environment.loop_core().handle_stop(id);
    }
    Ok(())
}

/// Starts the thread that reads the endpoint and posts every chunk to the loop;
/// returns 0, or the error number of a failure to start it.
fn start_reader(scope: &mut dyn Scope, this: Value, state: &StreamState) -> JsResult<i32> {
    if state.reader_started.get() {
        return Ok(0);
    }
    let reader = match state.endpoint.borrow().as_ref().map(Endpoint::try_clone) {
        Some(Ok(reader)) => reader,
        Some(Err(error)) => return Ok(uv::from_io_error(&error)),
        None => return Ok(uv::code_of_name("EBADF").unwrap_or(uv::UV_UNKNOWN)),
    };
    let target = match state.target.get() {
        Some(target) => target,
        None => {
            let target = scope.persist(this, 1)?;
            state.target.set(Some(target));
            target
        }
    };
    let target_id = target.id();
    let environment = Environment::from_scope(scope)?;
    let remote = environment.loop_core().remote();
    state.reader_started.set(true);
    let spawned = std::thread::Builder::new()
        .name("nurt-stream-read".to_owned())
        .spawn(move || {
            let mut reader = reader;
            let mut buffer = vec![0_u8; READ_CHUNK];
            loop {
                let event = match reader.read_message(&mut buffer) {
                    Ok((0, None)) => ReadEvent::End,
                    Ok((count, received)) => ReadEvent::Data(buffer.get(..count).unwrap_or_default().to_vec(), received),
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => ReadEvent::End,
                    Err(error) => ReadEvent::Error(uv::from_io_error(&error)),
                };
                let last = !matches!(event, ReadEvent::Data(..));
                if !remote.post(Box::new(move |scope: &mut dyn Scope| post_event(scope, Persistent::from_raw(target_id), event))) {
                    return;
                }
                if last {
                    return;
                }
            }
        });
    match spawned {
        Ok(_) => Ok(0),
        Err(error) => {
            state.reader_started.set(false);
            Ok(uv::from_io_error(&error))
        }
    }
}

/// Starts reading from the stream and delivering the data to the callback.
fn read_start(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    if state.closed.get() {
        return Ok(scope.number(f64::from(uv::code_of_name("EINVAL").unwrap_or(uv::UV_UNKNOWN))));
    }
    state.reading.set(true);
    ensure_loop_handle(scope, &state)?;
    let code = start_reader(scope, call.this, &state)?;
    if code != 0 {
        state.reading.set(false);
        stop_loop_handle(scope, &state)?;
        return Ok(scope.number(f64::from(code)));
    }
    let queued: Vec<ReadEvent> = state.queue.borrow_mut().drain(..).collect();
    if !queued.is_empty()
        && let Some(target) = state.target.get()
    {
        let environment = Environment::from_scope(scope)?;
        environment.loop_core().post_pending(Box::new(move |scope: &mut dyn Scope| {
            for event in queued {
                post_event(scope, target, event)?;
            }
            Ok(())
        }));
    }
    Ok(scope.number(0.0))
}

/// Stops reading from the stream.
fn read_stop(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    state.reading.set(false);
    stop_loop_handle(scope, &state)?;
    Ok(scope.number(0.0))
}

/// Writes `data`; the result protocol of the write methods.
fn write_bytes(scope: &mut dyn Scope, state: &StreamState, data: &[u8], handle: Option<i32>) -> JsResult<Value> {
    let result = match state.endpoint.borrow_mut().as_mut() {
        Some(endpoint) => endpoint.write_message(data, handle).map_err(|error| uv::from_io_error(&error)),
        None => Err(uv::code_of_name("EBADF").unwrap_or(uv::UV_UNKNOWN)),
    };
    match result {
        Ok(()) => {
            state.bytes_written.set(state.bytes_written.get() + data.len() as f64);
            set_state(scope, BYTES_WRITTEN, num_traits::AsPrimitive::<i32>::as_(data.len()))?;
            set_state(scope, LAST_WRITE_ERROR, 0)?;
            Ok(scope.number(0.0))
        }
        Err(code) => {
            set_state(scope, BYTES_WRITTEN, 0)?;
            set_state(scope, LAST_WRITE_ERROR, code)?;
            Ok(scope.number(f64::from(code)))
        }
    }
}

/// Returns the bytes of the given typed array or buffer view.
fn view_bytes(scope: &mut dyn Scope, value: Value) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    scope
        .with_bytes(value, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes))
        .then_some(out)
}

/// Encodes the given string value into bytes using the given encoding.
fn string_bytes(scope: &mut dyn Scope, value: Value, encoding: EncodingId) -> JsResult<Vec<u8>> {
    let units = match scope.as_utf16(value) {
        Some(units) => units,
        None => {
            let text = scope.to_string(value)?;
            scope.as_utf16(text).unwrap_or_default()
        }
    };
    Ok(encode_units(&units, encoding))
}

/// Returns the encoding identifier for the given encoding name.
fn encoding_named(name: &str) -> EncodingId {
    match name.to_ascii_lowercase().as_str() {
        "latin1" | "binary" | "ascii" => EncodingId::Latin1,
        "ucs2" | "ucs-2" | "utf16le" | "utf-16le" => EncodingId::Ucs2,
        "hex" => EncodingId::Hex,
        "base64" => EncodingId::Base64,
        "base64url" => EncodingId::Base64Url,
        _ => EncodingId::Utf8,
    }
}

/// The descriptor of the handle that a write sends over an IPC channel (the
/// third argument), if it passes one.
fn send_handle(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Option<i32>> {
    let handle = call.arg(scope, 2);
    if !matches!(scope.kind(handle), ValueKind::Object) {
        return Ok(None);
    }
    ipc_handle::descriptor(scope, handle).map(Some)
}

/// `writeBuffer(req, buffer, handle)`: writes a view, sending the handle with it
/// when the third argument is one.
fn write_buffer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let handle = send_handle(scope, call)?;
    let data = call.arg(scope, 1);
    let Some(bytes) = view_bytes(scope, data) else {
        return Err(crate::errors::invalid_arg_type(scope, "buffer", &["Buffer", "TypedArray", "DataView"], data));
    };
    write_bytes(scope, &state, &bytes, handle)
}

/// `write<Encoding>String(req, string, handle)`: writes a string in the encoding,
/// sending the handle with it when the third argument is one.
fn write_string(scope: &mut dyn Scope, call: &CallInfo<'_>, encoding: EncodingId) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let handle = send_handle(scope, call)?;
    let data = call.arg(scope, 1);
    let bytes = string_bytes(scope, data, encoding)?;
    write_bytes(scope, &state, &bytes, handle)
}

/// `writev(req, chunks, allBuffers)`: writes the chunks in one piece.
fn writev(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let chunks = call.arg(scope, 1);
    let all_buffers = call.arg(scope, 2);
    let all_buffers = scope.to_boolean(all_buffers);
    let count = scope.array_length(chunks)?;
    let mut bytes = Vec::new();
    if all_buffers {
        for index in 0..count {
            let chunk = scope.get(chunks, PropertyKey::Index(index))?;
            if let Some(part) = view_bytes(scope, chunk) {
                bytes.extend_from_slice(&part);
            }
        }
    } else {
        let mut index = 0;
        while index < count {
            let chunk = scope.get(chunks, PropertyKey::Index(index))?;
            let encoding = scope.get(chunks, PropertyKey::Index(index + 1))?;
            if let Some(part) = view_bytes(scope, chunk) {
                bytes.extend_from_slice(&part);
            } else {
                let name = scope.to_rust_string(encoding).unwrap_or_default();
                let part = string_bytes(scope, chunk, encoding_named(&name))?;
                bytes.extend_from_slice(&part);
            }
            index += 2;
        }
    }
    write_bytes(scope, &state, &bytes, None)
}

/// Shuts down the writing side of the stream.
fn shutdown(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    if let Some(endpoint) = state.endpoint.borrow_mut().as_mut() {
        endpoint.shutdown();
    }
    Ok(scope.number(1.0))
}

/// Closes the stream of `state`: stops reading, releases the endpoint and the
/// loop handle, and calls `callback` in the pending phase.
pub(crate) fn close_stream(scope: &mut dyn Scope, state: &StreamState, callback: Value, this: Value) -> JsResult<()> {
    if state.closed.replace(true) {
        return Ok(());
    }
    state.reading.set(false);
    if let Some(endpoint) = state.endpoint.borrow_mut().take()
        && !state.shared.get()
    {
        endpoint.hang_up();
    }
    state.queue.borrow_mut().clear();
    let environment = Environment::from_scope(scope)?;
    let core = environment.loop_core().clone();
    if let Some(id) = state.loop_handle.take() {
        core.handle_close(id, None);
    }
    if let Some(target) = state.target.take() {
        scope.persistent_delete(target);
    }
    if scope.is_callable(callback) {
        let callback = scope.persist(callback, 1)?;
        let this = scope.persist(this, 1)?;
        core.post_pending(Box::new(move |scope: &mut dyn Scope| {
            let function = scope.persistent_get(callback);
            let receiver = scope.persistent_get(this);
            scope.persistent_delete(callback);
            scope.persistent_delete(this);
            if let (Some(function), Some(receiver)) = (function, receiver) {
                scope.call(function, receiver, &[])?;
            }
            Ok(())
        }));
    }
    Ok(())
}

/// Closes the stream.
fn close(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let callback = call.arg(scope, 0);
    close_stream(scope, &state, callback, call.this)?;
    Ok(scope.undefined())
}

/// Sets whether the stream keeps the event loop alive.
pub(crate) fn set_referenced(scope: &mut dyn Scope, call: &CallInfo<'_>, referenced: bool) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    state.referenced.set(referenced);
    if let Some(id) = state.loop_handle.get() {
        let environment = Environment::from_scope(scope)?;
        if referenced {
            environment.loop_core().handle_ref(id);
        } else {
            environment.loop_core().handle_unref(id);
        }
    }
    Ok(scope.undefined())
}

/// The members of every stream handle class: reading, writing, closing,
/// references and the counters.
pub(crate) fn stream_members() -> Vec<MemberSpec> {
    vec![
        MemberSpec::method("readStart", native_fn(read_start)),
        MemberSpec::method("readStop", native_fn(read_stop)),
        MemberSpec::method("shutdown", native_fn(shutdown)),
        MemberSpec::method("writeBuffer", native_fn(write_buffer)),
        MemberSpec::method("writev", native_fn(writev)),
        MemberSpec::method("writeUtf8String", native_fn(|scope, call| write_string(scope, call, EncodingId::Utf8))),
        MemberSpec::method("writeAsciiString", native_fn(|scope, call| write_string(scope, call, EncodingId::Latin1))),
        MemberSpec::method("writeLatin1String", native_fn(|scope, call| write_string(scope, call, EncodingId::Latin1))),
        MemberSpec::method("writeUcs2String", native_fn(|scope, call| write_string(scope, call, EncodingId::Ucs2))),
        MemberSpec::method("useUserBuffer", native_fn(|scope, _call| Ok(scope.undefined()))),
        MemberSpec::method("close", native_fn(close)),
        MemberSpec::method("ref", native_fn(|scope, call| set_referenced(scope, call, true))),
        MemberSpec::method("unref", native_fn(|scope, call| set_referenced(scope, call, false))),
        MemberSpec::method("hasRef", native_fn(|scope, call| {
            let state = stream_of(scope, call.this)?;
            Ok(scope.boolean(state.referenced.get()))
        })),
        MemberSpec::method("getAsyncId", native_fn(|scope, call| {
            let state = stream_of(scope, call.this)?;
            let id = state.loop_handle.get().map_or(-1.0, |id| id.raw() as f64);
            Ok(scope.number(id))
        })),
        MemberSpec::method("getProviderType", native_fn(|scope, _call| Ok(scope.number(0.0)))),
        MemberSpec::method("setBlocking", native_fn(|scope, _call| Ok(scope.number(0.0)))),
        MemberSpec::accessor("fd", Some(native_fn(|scope, call| {
            let state = stream_of(scope, call.this)?;
            Ok(scope.number(f64::from(state.fd.get())))
        })), None),
        MemberSpec::accessor("bytesRead", Some(native_fn(|scope, call| {
            let state = stream_of(scope, call.this)?;
            Ok(scope.number(state.bytes_read.get()))
        })), None),
        MemberSpec::accessor("bytesWritten", Some(native_fn(|scope, call| {
            let state = stream_of(scope, call.this)?;
            Ok(scope.number(state.bytes_written.get()))
        })), None),
        MemberSpec::accessor("writeQueueSize", Some(native_fn(|scope, _call| Ok(scope.number(0.0)))), None),
        MemberSpec::accessor("isStreamBase", Some(native_fn(|scope, _call| Ok(scope.boolean(true)))), None),
    ]
}

/// A class spec of a stream handle with the shared members.
pub(crate) fn stream_class(name: &str, constructor: NativeFn) -> ClassSpec {
    stream_members()
        .into_iter()
        .fold(ClassSpec::new(name, 1, constructor), ClassSpec::with_member)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
