// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/local_socket.rs
// Responsibility:   Local sockets of Pipe handles: Unix domain sockets and Windows named pipes (bind, listen, accept, connect, mode, close).
// Dependencies:     nurt_js, crate::bindings::stream_wrap, crate::sockets, crate::windows_pipe, crate::environment, crate::loop_api, crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Local sockets of `Pipe` handles.
//!
//! `net.createServer().listen('/path.sock')` and `net.connect({ path })` use
//! the methods of `Pipe` that this module implements; `pipe_wrap` registers
//! them on the class. On Unix the path names a Unix domain socket, on Windows
//! it names a pipe (`\\.\pipe\name`, see [`crate::windows_pipe`]).
//!
//! * `bind(path)`: creates the socket and binds it to the path (Unix: a path
//!   that starts with a NUL byte is an abstract name of Linux, and the handle
//!   reports the descriptor as `fd`; Windows: creates the first instance of
//!   the pipe, which fails with `UV_EADDRINUSE` when the name is taken);
//! * `listen(backlog)`: starts listening; a thread waits for connections and
//!   posts every accepted stream to the loop, which calls
//!   `onconnection(status, clientHandle)` with a new `Pipe` handle. While the
//!   handle listens, a loop handle keeps the loop alive unless the handle is
//!   unreferenced;
//! * `connect(req, path)`: connects on the thread pool and calls
//!   `req.oncomplete(status, handle, req, true, true)`; a handle that was
//!   bound first (`net.BoundSocket`, Unix) connects from its bound socket;
//! * `fchmod(mode)`: adds read (`UV_READABLE`) or write (`UV_WRITABLE`)
//!   permission for everybody to the socket file, as `uv_pipe_chmod` does
//!   (Unix; Windows returns `UV_ENOTSUP`);
//! * `setPendingInstances(count)`: has no effect, because a pipe server takes
//!   as many instances as clients connect;
//! * `close(callback)`: stops the listener, removes the socket file that the
//!   handle created and closes the stream;
//! * `ref()`, `unref()`: also apply to the loop handle of a listener.
//!
//! The state of a handle lives in an object under a symbol property, so the
//! stream state of `stream_wrap` stays unchanged.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nurt_js::{CallInfo, JsResult, Persistent, PropertyKey, Scope, ScopeExt, Value, ValueKind};

use crate::bindings::stream_wrap::{
    Endpoint, StreamState, close_stream, set_referenced, stream_of,
};
use crate::environment::Environment;
use crate::loop_api::{
    HandleCallback, HandleId, HandleKind, LoopRemote, WorkCompletion, WorkFn, WorkOutput,
};
use crate::uv;

#[cfg(unix)]
use std::os::fd::{AsRawFd, OwnedFd};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

/// Host data key of the `Pipe` class, used to create the handles of accepted
/// connections.
const CLASS_KEY: &str = "pipe.class";
/// Name of the symbol under which a handle keeps its [`LocalState`].
const STATE_SYMBOL: &str = "nurt.pipe.local";
/// `uv_pipe_chmod` flag: readable by everybody.
const UV_READABLE: i32 = 1;
/// `uv_pipe_chmod` flag: writable by everybody.
const UV_WRITABLE: i32 = 2;
/// How long the accepting thread waits before it looks at the stop flag.
#[cfg(unix)]
const ACCEPT_POLL_MS: i32 = 50;
/// How long the accepting thread rests after a failure.
const ACCEPT_REST: Duration = Duration::from_millis(50);

/// The socket that `bind` created.
#[cfg(unix)]
struct Bound {
    fd: OwnedFd,
    path: String,
}

/// The name of the pipe that `bind` took and its first instance, which
/// `listen` hands to the accepting thread.
#[cfg(windows)]
struct Bound {
    name: String,
    first: Option<crate::windows_pipe::Pipe>,
}

/// The stream of a connection.
#[cfg(unix)]
type Stream = UnixStream;
/// The stream of a connection.
#[cfg(windows)]
type Stream = crate::windows_pipe::Pipe;

/// The listener that `listen` started.
struct Listener {
    stop: Arc<AtomicBool>,
    handle: HandleId,
    target: Persistent,
}

/// What a `Pipe` handle owns besides its stream.
#[derive(Default)]
struct LocalState {
    bound: RefCell<Option<Bound>>,
    listener: RefCell<Option<Listener>>,
    unreferenced: Cell<bool>,
}

/// Remembers the `Pipe` class for the handles of accepted connections.
pub(crate) fn remember_class(scope: &mut dyn Scope, class: Value) -> JsResult<()> {
    let kept = scope.persist(class, 1)?;
    scope.store_host_data(CLASS_KEY, kept);
    Ok(())
}

/// Returns the numeric code of the error with the given name.
fn error_value(scope: &mut dyn Scope, name: &str) -> Value {
    scope.number(f64::from(uv::code_of_name(name).unwrap_or(uv::UV_UNKNOWN)))
}

/// Returns the given error code as a number value.
fn code_value(scope: &mut dyn Scope, code: i32) -> Value {
    scope.number(f64::from(code))
}

/// Returns the numeric code of the error with the given name, or the unknown code.
fn code_of(name: &str) -> i32 {
    uv::code_of_name(name).unwrap_or(uv::UV_UNKNOWN)
}

/// The state of the handle `this`; `create` makes it when it is missing.
fn local_state(
    scope: &mut dyn Scope,
    this: Value,
    create: bool,
) -> JsResult<Option<Rc<LocalState>>> {
    let key = scope.symbol_for(STATE_SYMBOL)?;
    let marker = scope.get(this, PropertyKey::Value(key))?;
    if matches!(scope.kind(marker), ValueKind::Object) {
        return Ok(scope
            .wrapped(marker)?
            .and_then(|data| data.downcast::<LocalState>().ok()));
    }
    if !create {
        return Ok(None);
    }
    let marker = scope.new_object()?;
    let state = Rc::new(LocalState::default());
    scope.wrap(marker, state.clone())?;
    scope.set(this, PropertyKey::Value(key), marker)?;
    Ok(Some(state))
}

/// `bind(path)`: 0 or a libuv error code.
pub(crate) fn bind(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let stream = stream_of(scope, call.this)?;
    let path = call.arg(scope, 0);
    let path = scope.to_rust_string(path)?;
    let Some(local) = local_state(scope, call.this, true)? else {
        return Ok(error_value(scope, "EINVAL"));
    };
    let status = bind_path(&local, &stream, &path);
    Ok(code_value(scope, status))
}

/// Binds the listener to the path and returns the error code.
#[cfg(unix)]
fn bind_path(local: &LocalState, stream: &StreamState, path: &str) -> i32 {
    if local.bound.borrow().is_some() {
        return code_of("EINVAL");
    }
    let created = crate::sockets::unix_socket()
        .and_then(|fd| crate::sockets::unix_bind(fd.as_raw_fd(), path).map(|()| fd));
    match created {
        Ok(fd) => {
            stream.fd.set(fd.as_raw_fd());
            *local.bound.borrow_mut() = Some(Bound {
                fd,
                path: path.to_owned(),
            });
            0
        }
        Err(error) => uv::from_io_error(&error),
    }
}

/// Binds the listener to the path and returns the error code.
#[cfg(windows)]
fn bind_path(local: &LocalState, _stream: &StreamState, path: &str) -> i32 {
    if local.bound.borrow().is_some() {
        return code_of("EINVAL");
    }
    match crate::windows_pipe::create_instance(path, true) {
        Ok(first) => {
            *local.bound.borrow_mut() = Some(Bound {
                name: path.to_owned(),
                first: Some(first),
            });
            0
        }
        Err(error) => uv::from_io_error(&error),
    }
}

/// `listen(backlog)`: 0 or a libuv error code.
pub(crate) fn listen(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    stream_of(scope, call.this)?;
    let backlog = call.arg(scope, 0);
    let backlog = num_traits::AsPrimitive::<i32>::as_(scope.as_number(backlog).unwrap_or(511.0));
    let Some(local) = local_state(scope, call.this, false)? else {
        return Ok(error_value(scope, "EINVAL"));
    };
    if local.listener.borrow().is_some() {
        return Ok(scope.number(0.0));
    }
    let Some(accepting) = prepare_accepting(&local, backlog) else {
        return Ok(error_value(scope, "EINVAL"));
    };
    let accepting = match accepting {
        Ok(accepting) => accepting,
        Err(code) => return Ok(code_value(scope, code)),
    };
    let started = begin_listener(scope, call.this, &local)?;
    let target_id = started.target.id();
    let thread_stop = started.stop.clone();
    let remote = started.remote.clone();
    let spawned = std::thread::Builder::new()
        .name("nurt-pipe-accept".to_owned())
        .spawn(move || accept_loop(accepting, &thread_stop, &remote, target_id));
    if let Err(error) = spawned {
        Environment::from_scope(scope)?
            .loop_core()
            .handle_close(started.handle, None);
        scope.persistent_delete(started.target);
        return Ok(code_value(scope, uv::from_io_error(&error)));
    }
    *local.listener.borrow_mut() = Some(Listener {
        stop: started.stop,
        handle: started.handle,
        target: started.target,
    });
    Ok(scope.number(0.0))
}

/// What the accepting thread owns.
#[cfg(unix)]
type Accepting = UnixListener;
/// What the accepting thread owns: the name and the first instance.
#[cfg(windows)]
type Accepting = (String, Option<crate::windows_pipe::Pipe>);

/// Starts listening and returns what the accepting thread needs; `None` when
/// the handle is not bound.
#[cfg(unix)]
fn prepare_accepting(local: &LocalState, backlog: i32) -> Option<Result<Accepting, i32>> {
    let bound = local.bound.borrow();
    let bound = bound.as_ref()?;
    let prepared = crate::sockets::unix_listen(bound.fd.as_raw_fd(), backlog)
        .and_then(|()| bound.fd.try_clone())
        .map(UnixListener::from)
        .and_then(|listener| listener.set_nonblocking(true).map(|()| listener));
    Some(prepared.map_err(|error| uv::from_io_error(&error)))
}

/// Prepares the listener for accepting connections with the given backlog.
#[cfg(windows)]
fn prepare_accepting(local: &LocalState, _backlog: i32) -> Option<Result<Accepting, i32>> {
    let mut bound = local.bound.borrow_mut();
    let bound = bound.as_mut()?;
    Some(Ok((bound.name.clone(), bound.first.take())))
}

/// The loop handle, the persistent reference and the stop flag of a listener.
struct Started {
    stop: Arc<AtomicBool>,
    handle: HandleId,
    target: Persistent,
    remote: LoopRemote,
}

/// Starts the listener thread and returns its state.
fn begin_listener(scope: &mut dyn Scope, this: Value, local: &LocalState) -> JsResult<Started> {
    let core = Environment::from_scope(scope)?.loop_core().clone();
    let idle: HandleCallback = Rc::new(|_scope: &mut dyn Scope| Ok(()));
    let handle = core.create_handle(HandleKind::Generic, idle);
    core.handle_start(handle);
    if local.unreferenced.get() {
        core.handle_unref(handle);
    }
    let target = scope.persist(this, 1)?;
    Ok(Started {
        stop: Arc::new(AtomicBool::new(false)),
        handle,
        target,
        remote: core.remote(),
    })
}

/// Accepts connections until `stop` is set; every result goes to the loop.
#[cfg(unix)]
fn accept_loop(listener: Accepting, stop: &AtomicBool, remote: &LoopRemote, target_id: u64) {
    while !stop.load(Ordering::Relaxed) {
        match crate::sockets::wait_readable(&listener, ACCEPT_POLL_MS) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(_) => {
                std::thread::sleep(ACCEPT_REST);
                continue;
            }
        }
        let result = match listener.accept() {
            Ok((stream, _)) => {
                // A socket that BSD systems accept from a nonblocking listener is nonblocking too.
                stream.set_nonblocking(false).ok();
                Ok(stream)
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(error) => Err(uv::from_io_error(&error)),
        };
        if !post_connection(remote, target_id, result, stop) {
            return;
        }
    }
}

/// Accepts connections until the stop flag is set and posts each one to the loop.
#[cfg(windows)]
fn accept_loop(accepting: Accepting, stop: &AtomicBool, remote: &LoopRemote, target_id: u64) {
    let (name, mut next) = accepting;
    while !stop.load(Ordering::Relaxed) {
        let instance = match next.take() {
            Some(instance) => instance,
            None => match crate::windows_pipe::create_instance(&name, false) {
                Ok(instance) => instance,
                Err(error) => {
                    if !post_connection(remote, target_id, Err(uv::from_io_error(&error)), stop) {
                        return;
                    }
                    continue;
                }
            },
        };
        let result = match instance.wait_for_client(stop) {
            Ok(true) => Ok(instance),
            Ok(false) => return,
            Err(error) => Err(uv::from_io_error(&error)),
        };
        if !post_connection(remote, target_id, result, stop) {
            return;
        }
    }
}

/// Posts one accepted stream or failure to the loop; `false` when the loop is
/// gone. A failure makes the thread rest before it tries again.
fn post_connection(
    remote: &LoopRemote,
    target_id: u64,
    result: Result<Stream, i32>,
    stop: &AtomicBool,
) -> bool {
    let failed = result.is_err();
    let posted = remote.post(Box::new(move |scope: &mut dyn Scope| {
        deliver(scope, Persistent::from_raw(target_id), result)
    }));
    if posted && failed && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(ACCEPT_REST);
    }
    posted
}

/// Gives the stream to a handle.
#[cfg(unix)]
fn attach_stream(state: &StreamState, stream: Stream) {
    state.fd.set(stream.as_raw_fd());
    *state.endpoint.borrow_mut() = Some(Endpoint::Unix(stream));
}

/// Attaches the accepted stream to the endpoint of the stream state.
#[cfg(windows)]
fn attach_stream(state: &StreamState, stream: Stream) {
    *state.endpoint.borrow_mut() = Some(Endpoint::Pipe(Arc::new(stream)));
}

/// A new `Pipe` handle over an accepted or connected stream.
fn new_handle(scope: &mut dyn Scope, stream: Stream) -> JsResult<Value> {
    let Some(kept) = scope.host_data_as::<Persistent>(CLASS_KEY) else {
        return Err(crate::errors::invalid_state(
            "the Pipe class is not registered",
        ));
    };
    let Some(class) = scope.persistent_get(*kept) else {
        return Err(crate::errors::invalid_state(
            "the Pipe class is not registered",
        ));
    };
    let kind = scope.number(0.0);
    let handle = scope.construct(class, &[kind])?;
    let state = stream_of(scope, handle)?;
    attach_stream(&state, stream);
    Ok(handle)
}

/// Calls `onconnection(status, client)` of the server with an accepted stream.
fn deliver(scope: &mut dyn Scope, target: Persistent, result: Result<Stream, i32>) -> JsResult<()> {
    let Some(server) = scope.persistent_get(target) else {
        return Ok(());
    };
    let callback = scope.get(server, PropertyKey::Name("onconnection"))?;
    if !scope.is_callable(callback) {
        return Ok(());
    }
    match result {
        Ok(stream) => {
            let client = new_handle(scope, stream)?;
            let status = scope.number(0.0);
            scope.call(callback, server, &[status, client])?;
        }
        Err(code) => {
            let status = scope.number(f64::from(code));
            let undefined = scope.undefined();
            scope.call(callback, server, &[status, undefined])?;
        }
    }
    Ok(())
}

/// The work of a connect: the connected stream to `path`.
#[cfg(unix)]
fn connect_work(local: Option<&LocalState>, path: String) -> WorkFn {
    let bound = local.and_then(|local| {
        local
            .bound
            .borrow()
            .as_ref()
            .and_then(|bound| bound.fd.try_clone().ok())
    });
    Box::new(move || -> WorkOutput {
        let connected: Result<Stream, i32> = (|| {
            let fd = match bound {
                Some(fd) => fd,
                None => crate::sockets::unix_socket().map_err(|error| uv::from_io_error(&error))?,
            };
            crate::sockets::unix_connect(fd.as_raw_fd(), &path)
                .map_err(|error| uv::from_io_error(&error))?;
            Ok(UnixStream::from(fd))
        })();
        Box::new(connected)
    })
}

/// Returns the work that connects to the path.
#[cfg(windows)]
fn connect_work(_local: Option<&LocalState>, path: String) -> WorkFn {
    Box::new(move || -> WorkOutput {
        let connected: Result<Stream, i32> =
            crate::windows_pipe::connect(&path).map_err(|error| uv::from_io_error(&error));
        Box::new(connected)
    })
}

/// `connect(req, path)`: starts the connect and returns 0.
pub(crate) fn connect(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    stream_of(scope, call.this)?;
    let request = call.arg(scope, 0);
    let path = call.arg(scope, 1);
    let path = scope.to_rust_string(path)?;
    let local = local_state(scope, call.this, false)?;
    let request = scope.persist(request, 1)?;
    let target = scope.persist(call.this, 1)?;
    let work = connect_work(local.as_deref(), path);
    let core = Environment::from_scope(scope)?.loop_core().clone();
    core.submit_work(
        work,
        Box::new(move |scope: &mut dyn Scope, completion: WorkCompletion| {
            let outcome = match completion {
                WorkCompletion::Done(output) => output
                    .downcast::<Result<Stream, i32>>()
                    .map(|boxed| *boxed)
                    .unwrap_or(Err(uv::UV_UNKNOWN)),
                WorkCompletion::Canceled => Err(code_of("ECANCELED")),
            };
            let handle = scope.persistent_get(target);
            let request_value = scope.persistent_get(request);
            scope.persistent_delete(target);
            scope.persistent_delete(request);
            let (Some(handle), Some(request_value)) = (handle, request_value) else {
                return Ok(());
            };
            let status = match outcome {
                Ok(stream) => {
                    if let Ok(state) = stream_of(scope, handle) {
                        attach_stream(&state, stream);
                    }
                    0
                }
                Err(code) => code,
            };
            let callback = scope.get(request_value, PropertyKey::Name("oncomplete"))?;
            if scope.is_callable(callback) {
                let status = scope.number(f64::from(status));
                let yes = scope.boolean(true);
                scope.call(
                    callback,
                    request_value,
                    &[status, handle, request_value, yes, yes],
                )?;
            }
            Ok(())
        }),
    );
    Ok(scope.number(0.0))
}

/// `fchmod(mode)`: the permission flags `UV_READABLE` and `UV_WRITABLE`.
pub(crate) fn fchmod(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let mode = call.arg(scope, 0);
    let mode = num_traits::AsPrimitive::<i32>::as_(scope.to_number(mode)?);
    if mode != UV_READABLE && mode != UV_WRITABLE && mode != (UV_READABLE | UV_WRITABLE) {
        return Ok(error_value(scope, "EINVAL"));
    }
    let local = local_state(scope, call.this, false)?;
    let status = match local {
        Some(local) => change_mode(&local, mode),
        None => code_of("EBADF"),
    };
    Ok(code_value(scope, status))
}

/// Changes the permissions of the socket file to the given mode and returns the error code.
#[cfg(unix)]
fn change_mode(local: &LocalState, mode: i32) -> i32 {
    use std::os::unix::fs::PermissionsExt;
    let bound = local.bound.borrow();
    let Some(bound) = bound.as_ref() else {
        return code_of("EBADF");
    };
    let mut wanted = 0;
    if mode & UV_READABLE != 0 {
        wanted |= 0o444;
    }
    if mode & UV_WRITABLE != 0 {
        wanted |= 0o222;
    }
    let outcome = std::fs::metadata(&bound.path).and_then(|metadata| {
        let current = metadata.permissions().mode();
        if current & wanted == wanted {
            Ok(())
        } else {
            std::fs::set_permissions(
                &bound.path,
                std::fs::Permissions::from_mode(current | wanted),
            )
        }
    });
    match outcome {
        Ok(()) => 0,
        Err(error) => uv::from_io_error(&error),
    }
}

/// Returns the code of the error that reports an unsupported operation.
#[cfg(windows)]
fn change_mode(_local: &LocalState, _mode: i32) -> i32 {
    code_of("ENOTSUP")
}

/// `setPendingInstances(count)`: a pipe server takes as many instances as
/// clients connect, so the call has no effect.
pub(crate) fn set_pending_instances(
    scope: &mut dyn Scope,
    _call: &CallInfo<'_>,
) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Stops the listener of the handle and removes its socket file.
fn release(scope: &mut dyn Scope, this: Value) -> JsResult<()> {
    let Some(local) = local_state(scope, this, false)? else {
        return Ok(());
    };
    let listener = local.listener.borrow_mut().take();
    if let Some(listener) = listener {
        listener.stop.store(true, Ordering::Relaxed);
        Environment::from_scope(scope)?
            .loop_core()
            .handle_close(listener.handle, None);
        scope.persistent_delete(listener.target);
    }
    let bound = local.bound.borrow_mut().take();
    #[cfg(unix)]
    if let Some(bound) = bound
        && !crate::sockets::is_abstract(&bound.path)
    {
        std::fs::remove_file(&bound.path).ok();
    }
    #[cfg(windows)]
    drop(bound);
    Ok(())
}

/// `close(callback)`: releases the listener and closes the stream.
pub(crate) fn close(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    release(scope, call.this)?;
    let state = stream_of(scope, call.this)?;
    let callback = call.arg(scope, 0);
    close_stream(scope, &state, callback, call.this)?;
    Ok(scope.undefined())
}

/// `ref()` and `unref()`: the listener and the stream follow the same flag.
pub(crate) fn reference(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    referenced: bool,
) -> JsResult<Value> {
    if let Some(local) = local_state(scope, call.this, false)? {
        local.unreferenced.set(!referenced);
        if let Some(listener) = local.listener.borrow().as_ref() {
            let core = Environment::from_scope(scope)?.loop_core().clone();
            if referenced {
                core.handle_ref(listener.handle);
            } else {
                core.handle_unref(listener.handle);
            }
        }
    }
    set_referenced(scope, call, referenced)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
