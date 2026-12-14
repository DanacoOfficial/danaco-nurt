// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/tcp_wrap.rs
// Responsibility:   The internalBinding('tcp_wrap') binding: TCP connections and servers as stream handles.
// Dependencies:     nurt_js, crate::bindings::stream_wrap, crate::environment, crate::loop_api, crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `tcp_wrap` binding.
//!
//! `new TCP(type)` creates a stream handle (`constants.SOCKET` or `SERVER`)
//! with the members of `stream_wrap` and the TCP methods of `lib/net.js`:
//!
//! * `bind(address, port)`, `bind6(address, port, flags)`: keep the local
//!   address for `listen`;
//! * `listen(backlog)`: opens the listener; a thread accepts connections and
//!   calls `onconnection(status, clientHandle)` on the loop with a new `TCP`
//!   handle;
//! * `connect(req, address, port)`, `connect6(...)`: connects on the thread
//!   pool and calls `req.oncomplete(status, handle, req, true, true)`;
//! * `getsockname(out)`, `getpeername(out)`: fill `address`, `family` and
//!   `port`;
//! * `setNoDelay`, `setKeepAlive`, `setTypeOfService`, `reset`.
//!
//! * `open(fd)` (Unix): takes over a socket descriptor, as `uv_tcp_open`
//!   does: a listening socket is the listener of the next `listen`, a
//!   connected socket is the stream of the handle (`new net.Socket({ fd })`,
//!   `server.listen({ fd })`). A descriptor that is not a stream socket gives
//!   `UV_ENOTSOCK` or `UV_EINVAL`. On Windows `open` returns `UV_ENOTSUP`.

use std::cell::{Cell, RefCell};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nurt_js::{CallInfo, ClassSpec, JsResult, MemberSpec, Persistent, PropertyKey, Scope, ScopeExt, Value, ValueKind, native_fn};

use crate::bindings::stream_wrap::{Endpoint, StreamState, close_stream, stream_class, stream_of};
use crate::environment::Environment;
use crate::loop_api::{HandleCallback, HandleId, HandleKind, WorkCompletion};
use crate::uv;

/// Host data key of the `TCP` class.
const CLASS_KEY: &str = "tcp.class";

/// The server side of a `TCP` handle.
#[derive(Default)]
struct ServerState {
    bound: RefCell<Option<SocketAddr>>,
    local: RefCell<Option<SocketAddr>>,
    stop: RefCell<Option<Arc<AtomicBool>>>,
    loop_handle: Cell<Option<HandleId>>,
    /// A listening socket given to `open`, taken by the next `listen`.
    #[cfg(unix)]
    opened: Cell<Option<i32>>,
    /// The descriptor of the listener while the handle listens.
    #[cfg(unix)]
    listening: Cell<Option<i32>>,
}

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    for (name, value) in [("SOCKET", 0.0), ("SERVER", 1.0), ("UV_TCP_IPV6ONLY", 1.0)] {
        scope.set_number(constants, name, value)?;
    }
    scope.set_named(exports, "constants", constants)?;
    let ok = || native_fn(|scope, _call| Ok(scope.number(0.0)));
    let class = scope.new_class(
        stream_class("TCP", native_fn(construct))
            .with_member(MemberSpec::method("open", native_fn(open)))
            .with_member(MemberSpec::method("bind", native_fn(bind)))
            .with_member(MemberSpec::method("bind6", native_fn(bind)))
            .with_member(MemberSpec::method("listen", native_fn(listen)))
            .with_member(MemberSpec::method("connect", native_fn(connect)))
            .with_member(MemberSpec::method("connect6", native_fn(connect)))
            .with_member(MemberSpec::method("getsockname", native_fn(|scope, call| address_of(scope, call, true))))
            .with_member(MemberSpec::method("getpeername", native_fn(|scope, call| address_of(scope, call, false))))
            .with_member(MemberSpec::method("setNoDelay", native_fn(set_no_delay)))
            .with_member(MemberSpec::method("setKeepAlive", ok()))
            .with_member(MemberSpec::method("setTypeOfService", ok()))
            .with_member(MemberSpec::method("getTypeOfService", ok()))
            .with_member(MemberSpec::method("setSimultaneousAccepts", ok()))
            .with_member(MemberSpec::method("reset", native_fn(reset)))
            .with_member(MemberSpec::method("close", native_fn(close_tcp))),
    )?;
    let kept = scope.persist(class, 1)?;
    scope.store_host_data(CLASS_KEY, kept);
    scope.set_named(exports, "TCP", class)?;
    let connect_wrap = scope.new_class(ClassSpec::new("TCPConnectWrap", 0, native_fn(|_scope, call| Ok(call.this))))?;
    scope.set_named(exports, "TCPConnectWrap", connect_wrap)
}

/// The descriptor of the listening socket of the `TCP` handle `handle`, for
/// the handle to be sent over an IPC channel.
pub(crate) fn listener_fd(scope: &mut dyn Scope, handle: Value) -> Option<i32> {
    #[cfg(unix)]
    {
        let server = server_of(scope, handle).ok()?;
        server.server.listening.get()
    }
    #[cfg(not(unix))]
    {
        let _ = (scope, handle);
        None
    }
}

/// The server state kept next to the stream state of a `TCP` handle.
struct TcpHandle {
    server: ServerState,
}

/// Constructs a TCP handle.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(call.this, Rc::new(StreamState::new()))?;
    let marker = scope.new_object()?;
    scope.wrap(marker, Rc::new(TcpHandle { server: ServerState::default() }))?;
    let key = scope.symbol_for("nurt.tcp.server")?;
    scope.set(call.this, PropertyKey::Value(key), marker)?;
    Ok(call.this)
}

/// Returns the TCP handle wrapped in the given value.
fn server_of(scope: &mut dyn Scope, this: Value) -> JsResult<Rc<TcpHandle>> {
    let key = scope.symbol_for("nurt.tcp.server")?;
    let marker = scope.get(this, PropertyKey::Value(key))?;
    if !matches!(scope.kind(marker), ValueKind::Object) {
        return Err(crate::errors::invalid_this("TCP"));
    }
    scope
        .wrapped(marker)?
        .and_then(|data| data.downcast::<TcpHandle>().ok())
        .ok_or_else(|| crate::errors::invalid_this("TCP"))
}

/// Returns the numeric code of the error with the given name.
fn error_number(scope: &mut dyn Scope, name: &str) -> Value {
    scope.number(f64::from(uv::code_of_name(name).unwrap_or(uv::UV_UNKNOWN)))
}

/// Reads the socket address from the arguments of the call starting at the given index.
fn socket_address(scope: &mut dyn Scope, call: &CallInfo<'_>, first: usize) -> JsResult<Option<SocketAddr>> {
    let address = call.arg(scope, first);
    let address = scope.to_rust_string(address)?;
    let port = call.arg(scope, first + 1);
    let port = num_traits::AsPrimitive::<u16>::as_(scope.to_number(port)?);
    let ip: std::net::IpAddr = match address.parse() {
        Ok(ip) => ip,
        Err(_) => return Ok(None),
    };
    Ok(Some(SocketAddr::new(ip, port)))
}

/// Binds the TCP handle to the address given in the arguments.
fn bind(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = server_of(scope, call.this)?;
    match socket_address(scope, call, 0)? {
        Some(address) => {
            *handle.server.bound.borrow_mut() = Some(address);
            Ok(scope.number(0.0))
        }
        None => Ok(error_number(scope, "EINVAL")),
    }
}

/// The role of a socket descriptor: `Ok(true)` for a listening stream
/// socket, `Ok(false)` for another stream socket. A system without the option
/// `SO_ACCEPTCONN` for `getsockopt` (macOS answers `ENOPROTOOPT`) is asked for
/// the peer instead: a listening socket has none.
#[cfg(unix)]
fn socket_role(fd: i32) -> std::io::Result<bool> {
    let read_option = |option: libc::c_int| -> std::io::Result<libc::c_int> {
        let mut value: libc::c_int = 0;
        let mut length = num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<libc::c_int>());
        // SAFETY: `value` and `length` are valid for writes of the size given.
        #[allow(unsafe_code, reason = "getsockopt on a descriptor given by the script")]
        let result = unsafe {
            libc::getsockopt(fd, libc::SOL_SOCKET, option, (&raw mut value).cast(), &raw mut length)
        };
        if result == 0 { Ok(value) } else { Err(std::io::Error::last_os_error()) }
    };
    if read_option(libc::SO_TYPE)? != libc::SOCK_STREAM {
        return Err(std::io::Error::from_raw_os_error(libc::EINVAL));
    }
    match read_option(libc::SO_ACCEPTCONN) {
        Ok(listening) => Ok(listening != 0),
        Err(error) if error.raw_os_error() == Some(libc::ENOPROTOOPT) => without_peer(fd),
        Err(error) => Err(error),
    }
}

/// Whether the stream socket `fd` has no peer, which for a socket that came
/// over the channel of a parent means that it listens.
#[cfg(unix)]
fn without_peer(fd: i32) -> std::io::Result<bool> {
    // SAFETY: an all-zero `sockaddr_storage` is a valid buffer for any address.
    #[allow(unsafe_code, reason = "getpeername on a descriptor given by the script")]
    let mut address: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let mut length = num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<libc::sockaddr_storage>());
    // SAFETY: `address` and `length` are valid for writes of the size given.
    #[allow(unsafe_code, reason = "getpeername on a descriptor given by the script")]
    let result = unsafe { libc::getpeername(fd, (&raw mut address).cast(), &raw mut length) };
    if result == 0 {
        return Ok(false);
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ENOTCONN) {
        Ok(true)
    } else {
        Err(error)
    }
}

/// `open(fd)`: takes over a socket descriptor, as `uv_tcp_open` does.
#[cfg(unix)]
fn open(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    use std::os::fd::FromRawFd as _;
    let handle = server_of(scope, call.this)?;
    let state = stream_of(scope, call.this)?;
    let fd = call.arg(scope, 0);
    let fd = num_traits::AsPrimitive::<i32>::as_(scope.to_number(fd)?);
    match socket_role(fd) {
        Err(error) => Ok(scope.number(f64::from(uv::from_io_error(&error)))),
        Ok(true) => {
            handle.server.opened.set(Some(fd));
            Ok(scope.number(0.0))
        }
        Ok(false) => {
            // SAFETY: the script gives the descriptor to the handle, which
            // owns it from now on, as with `uv_tcp_open`.
            #[allow(unsafe_code, reason = "the handle takes over the descriptor, as uv_tcp_open does")]
            let stream = unsafe { TcpStream::from_raw_fd(fd) };
            if let Err(error) = stream.set_nonblocking(false) {
                return Ok(scope.number(f64::from(uv::from_io_error(&error))));
            }
            *state.endpoint.borrow_mut() = Some(Endpoint::Tcp(stream));
            Ok(scope.number(0.0))
        }
    }
}

/// `open(fd)` is not available on Windows.
#[cfg(not(unix))]
fn open(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(error_number(scope, "ENOTSUP"))
}

/// The listener of `listen`: the socket given to `open`, or a new socket on
/// the bound address.
fn listener_of(handle: &TcpHandle) -> std::io::Result<TcpListener> {
    #[cfg(unix)]
    if let Some(fd) = handle.server.opened.take() {
        use std::os::fd::FromRawFd as _;
        // SAFETY: `open` checked that the descriptor is a listening stream
        // socket and gave its ownership to the handle; it is taken once.
        #[allow(unsafe_code, reason = "the listening descriptor given to open becomes the listener")]
        let listener = unsafe { TcpListener::from_raw_fd(fd) };
        return Ok(listener);
    }
    let address = handle
        .server
        .bound
        .borrow()
        .unwrap_or_else(|| SocketAddr::from(([0, 0, 0, 0], 0)));
    TcpListener::bind(address)
}

/// `listen(backlog)`: starts the thread that accepts connections on the
/// listener; returns 0 or the error number of the failure.
fn listen(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = server_of(scope, call.this)?;
    let listener = match listener_of(&handle) {
        Ok(listener) => listener,
        Err(error) => return Ok(scope.number(f64::from(uv::from_io_error(&error)))),
    };
    #[cfg(unix)]
    handle.server.listening.set(Some(std::os::fd::AsRawFd::as_raw_fd(&listener)));
    if let Err(error) = listener.set_nonblocking(true) {
        return Ok(scope.number(f64::from(uv::from_io_error(&error))));
    }
    *handle.server.local.borrow_mut() = listener.local_addr().ok();
    let stop = Arc::new(AtomicBool::new(false));
    *handle.server.stop.borrow_mut() = Some(stop.clone());
    let environment = Environment::from_scope(scope)?;
    let core = environment.loop_core().clone();
    let idle: HandleCallback = Rc::new(|_scope: &mut dyn Scope| Ok(()));
    let id = core.create_handle(HandleKind::Generic, idle);
    core.handle_start(id);
    handle.server.loop_handle.set(Some(id));
    let target_id = scope.persist(call.this, 1)?.id();
    let remote = core.remote();
    let spawned = std::thread::Builder::new()
        .name("nurt-tcp-accept".to_owned())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        stream.set_nonblocking(false).ok();
                        if !remote.post(Box::new(move |scope: &mut dyn Scope| deliver_connection(scope, Persistent::from_raw(target_id), Ok(stream)))) {
                            return;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => {
                        let code = uv::from_io_error(&error);
                        if !remote.post(Box::new(move |scope: &mut dyn Scope| deliver_connection(scope, Persistent::from_raw(target_id), Err(code)))) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            }
        });
    if let Err(error) = spawned {
        return Ok(scope.number(f64::from(uv::from_io_error(&error))));
    }
    Ok(scope.number(0.0))
}

/// A new `TCP` handle over an accepted or connected stream.
fn new_handle(scope: &mut dyn Scope, stream: TcpStream) -> JsResult<Value> {
    let Some(kept) = scope.host_data_as::<Persistent>(CLASS_KEY) else {
        return Err(crate::errors::invalid_state("the TCP class is not registered"));
    };
    let Some(class) = scope.persistent_get(*kept) else {
        return Err(crate::errors::invalid_state("the TCP class is not registered"));
    };
    let kind = scope.number(0.0);
    let handle = scope.construct(class, &[kind])?;
    let state = stream_of(scope, handle)?;
    *state.endpoint.borrow_mut() = Some(Endpoint::Tcp(stream));
    Ok(handle)
}

/// Delivers the result of a connection attempt to the target callback.
fn deliver_connection(scope: &mut dyn Scope, target: Persistent, result: Result<TcpStream, i32>) -> JsResult<()> {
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

/// Connects the TCP handle to the address given in the arguments.
fn connect(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    stream_of(scope, call.this)?;
    let Some(address) = socket_address(scope, call, 1)? else {
        return Ok(error_number(scope, "EINVAL"));
    };
    let request = call.arg(scope, 0);
    let request = scope.persist(request, 1)?;
    let target = scope.persist(call.this, 1)?;
    let environment = Environment::from_scope(scope)?;
    let core = environment.loop_core().clone();
    core.submit_work(
        Box::new(move || -> crate::loop_api::WorkOutput {
            Box::new(TcpStream::connect(address).map_err(|error| uv::from_io_error(&error)))
        }),
        Box::new(move |scope: &mut dyn Scope, completion: WorkCompletion| {
            let outcome = match completion {
                WorkCompletion::Done(output) => output
                    .downcast::<Result<TcpStream, i32>>()
                    .map(|boxed| *boxed)
                    .unwrap_or(Err(uv::UV_UNKNOWN)),
                WorkCompletion::Canceled => Err(uv::code_of_name("ECANCELED").unwrap_or(uv::UV_UNKNOWN)),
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
                        *state.endpoint.borrow_mut() = Some(Endpoint::Tcp(stream));
                    }
                    0
                }
                Err(code) => code,
            };
            let callback = scope.get(request_value, PropertyKey::Name("oncomplete"))?;
            if scope.is_callable(callback) {
                let status = scope.number(f64::from(status));
                let yes = scope.boolean(true);
                scope.call(callback, request_value, &[status, handle, request_value, yes, yes])?;
            }
            Ok(())
        }),
    );
    Ok(scope.number(0.0))
}

/// Writes the given socket address into the output object.
fn fill_address(scope: &mut dyn Scope, out: Value, address: SocketAddr) -> JsResult<()> {
    scope.set_string(out, "address", &address.ip().to_string())?;
    scope.set_string(out, "family", if address.is_ipv4() { "IPv4" } else { "IPv6" })?;
    scope.set_number(out, "port", f64::from(address.port()))
}

/// Fills the output object with the local or the remote address of the handle.
fn address_of(scope: &mut dyn Scope, call: &CallInfo<'_>, local: bool) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let from_stream = match state.endpoint.borrow().as_ref() {
        Some(Endpoint::Tcp(stream)) => if local { stream.local_addr().ok() } else { stream.peer_addr().ok() },
        _ => None,
    };
    let address = match from_stream {
        Some(address) => Some(address),
        None if local => *server_of(scope, call.this)?.server.local.borrow(),
        None => None,
    };
    let out = call.arg(scope, 0);
    match address {
        Some(address) if matches!(scope.kind(out), ValueKind::Object) => {
            fill_address(scope, out, address)?;
            Ok(scope.number(0.0))
        }
        _ => Ok(error_number(scope, "ENOTCONN")),
    }
}

/// Enables or disables the delay of small packets on the connection.
fn set_no_delay(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let enable = call.arg(scope, 0);
    let enable = scope.to_boolean(enable);
    if let Some(Endpoint::Tcp(stream)) = state.endpoint.borrow().as_ref() {
        stream.set_nodelay(enable).ok();
    }
    Ok(scope.number(0.0))
}

/// Stops the listener of a server handle.
fn stop_server(scope: &mut dyn Scope, this: Value) -> JsResult<()> {
    let Ok(handle) = server_of(scope, this) else {
        return Ok(());
    };
    if let Some(stop) = handle.server.stop.borrow_mut().take() {
        stop.store(true, Ordering::Relaxed);
    }
    #[cfg(unix)]
    handle.server.listening.set(None);
    if let Some(id) = handle.server.loop_handle.take() {
        let environment = Environment::from_scope(scope)?;
        environment.loop_core().handle_close(id, None);
    }
    Ok(())
}

/// Resets the connection.
fn reset(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    stop_server(scope, call.this)?;
    let callback = call.arg(scope, 0);
    close_stream(scope, &state, callback, call.this)?;
    Ok(scope.number(0.0))
}

/// Shuts a connected socket down in both directions, unless a duplicate of it
/// was sent to another process, which keeps the connection. The reading thread holds
/// a duplicate of the descriptor and blocks in `read`, so dropping the
/// endpoint alone would leave the connection open for the peer.
fn hang_up_tcp(state: &StreamState) {
    if state.shared.get() {
        return;
    }
    if let Some(Endpoint::Tcp(stream)) = state.endpoint.borrow().as_ref() {
        stream.shutdown(std::net::Shutdown::Both).ok();
    }
}

/// Closes a `TCP` handle: the listener of a server and the stream.
fn close_tcp(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    stop_server(scope, call.this)?;
    let state = stream_of(scope, call.this)?;
    hang_up_tcp(&state);
    let callback = call.arg(scope, 0);
    close_stream(scope, &state, callback, call.this)?;
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
