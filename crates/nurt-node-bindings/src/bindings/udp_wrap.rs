// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/udp_wrap.rs
// Responsibility:   The internalBinding('udp_wrap') binding: UDP sockets for dgram on the poller of the event loop.
// Dependencies:     nurt_js, mio, crate::environment, crate::loop_api, crate::sockets, crate::uv, crate::bindings::fs::codec
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `udp_wrap` binding.
//!
//! `new UDP()` creates a datagram socket handle for the `dgram` module. The
//! socket is a nonblocking `mio` socket registered with the poller of the
//! event loop, so receiving and sending run on the loop thread without helper
//! threads:
//!
//! * `bind(address, port, flags)` and `bind6`: create the socket of the
//!   family of the address, apply `UV_UDP_REUSEADDR`, `UV_UDP_REUSEPORT` and
//!   `UV_UDP_IPV6ONLY` before the bind, and return 0 or a libuv error code.
//!   On Windows `UV_UDP_REUSEADDR` sets `SO_REUSEADDR`, `UV_UDP_REUSEPORT`
//!   returns `UV_ENOTSUP` as libuv does, `UV_UDP_IPV6ONLY` on an IPv4 address
//!   returns `UV_EINVAL`, and an IPv6 socket is dual-stack unless
//!   `UV_UDP_IPV6ONLY` is given;
//! * `connect(address, port)`, `connect6` and `disconnect()`: fix the peer
//!   of the socket, or dissolve it again (on Windows by a connect to an
//!   address of the family `AF_UNSPEC`);
//! * `send(req, list, count, port, address, hasCallback)` and `send6`, or
//!   `send(req, list, count, hasCallback)` for a connected socket: send the
//!   buffers of `list` as one datagram. A datagram that the system accepts at
//!   once makes the call return its length plus one; a datagram that has to
//!   wait for room is queued, keeps the loop alive, and calls
//!   `req.oncomplete(status, length)` when it leaves;
//! * `recvStart()` and `recvStop()`: while receiving, the handle keeps the
//!   loop alive unless it is unreferenced, and every datagram calls
//!   `handle.onmessage(length, handle, buffer, rinfo)`; a receive error calls
//!   it with a negative length;
//! * `getsockname(out)` and `getpeername(out)` fill `address`, `family` and
//!   `port`;
//! * `setBroadcast`, `setTTL`, `setMulticastTTL`, `setMulticastLoopback`,
//!   `setMulticastInterface`, `addMembership` and `dropMembership` set the
//!   options of the socket; `addSourceSpecificMembership` and
//!   `dropSourceSpecificMembership` (IPv4, Linux) join or leave a group for one
//!   source and return `UV_ENOTSUP` elsewhere;
//! * `bufferSize(size, isRecv, ctx)`: reads (size 0) or sets the buffer of
//!   the socket and returns its size, or fills `ctx` and returns `undefined`;
//! * `open(fd)` adopts a datagram socket descriptor (Unix);
//! * `close(callback)`, `ref()`, `unref()`, `hasRef()`, `fd`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::rc::Rc;

use mio::Interest;
use mio::net::UdpSocket;
use nurt_js::{CallInfo, ClassSpec, JsResult, MemberSpec, Persistent, PropertyKey, Scope, ScopeExt, Value, ValueKind, native_fn};

use crate::environment::Environment;
use crate::loop_api::{HandleId, IoCallback, Readiness, RequestId};
use crate::uv;

/// Largest datagram that a receive reads.
const RECEIVE_BUFFER: usize = 64 * 1024;
/// Datagrams that one readiness event delivers before the loop gets control back.
const DRAIN_LIMIT: usize = 256;

/// A method of the `UDP` class.
type Method = fn(&mut dyn Scope, &CallInfo<'_>) -> JsResult<Value>;

/// A datagram that waits for room in the send buffer of the system.
struct Pending {
    data: Vec<u8>,
    to: Option<SocketAddr>,
    request: Option<Persistent>,
    id: RequestId,
}

/// The state of a `UDP` handle.
struct UdpState {
    socket: RefCell<Option<UdpSocket>>,
    handle: Cell<Option<HandleId>>,
    target: Cell<Option<Persistent>>,
    receiving: Cell<bool>,
    referenced: Cell<bool>,
    closed: Cell<bool>,
    connected: Cell<bool>,
    queue: RefCell<VecDeque<Pending>>,
    queued_bytes: Cell<usize>,
}

impl UdpState {
    /// Creates an empty UDP state with no socket and no handle.
    fn new() -> UdpState {
        UdpState {
            socket: RefCell::new(None),
            handle: Cell::new(None),
            target: Cell::new(None),
            receiving: Cell::new(false),
            referenced: Cell::new(true),
            closed: Cell::new(false),
            connected: Cell::new(false),
            queue: RefCell::new(VecDeque::new()),
            queued_bytes: Cell::new(0),
        }
    }
}

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    scope.set_number(constants, "UV_UDP_IPV6ONLY", 1.0)?;
    scope.set_number(constants, "UV_UDP_REUSEADDR", 4.0)?;
    scope.set_number(constants, "UV_UDP_REUSEPORT", 8.0)?;
    scope.set_named(exports, "constants", constants)?;
    let methods: [(&str, Method); 31] = [
        ("open", open),
        ("bind", bind),
        ("bind6", bind),
        ("connect", connect),
        ("connect6", connect),
        ("disconnect", disconnect),
        ("send", send),
        ("send6", send),
        ("recvStart", recv_start),
        ("recvStop", recv_stop),
        ("getsockname", |scope, call| address_of(scope, call, true)),
        ("getpeername", |scope, call| address_of(scope, call, false)),
        ("addMembership", |scope, call| membership(scope, call, true)),
        ("dropMembership", |scope, call| membership(scope, call, false)),
        ("addSourceSpecificMembership", |scope, call| source_membership(scope, call, true)),
        ("dropSourceSpecificMembership", |scope, call| source_membership(scope, call, false)),
        ("setMulticastInterface", set_multicast_interface),
        ("setMulticastTTL", set_multicast_ttl),
        ("setMulticastLoopback", set_multicast_loopback),
        ("setBroadcast", set_broadcast),
        ("setTTL", set_ttl),
        ("bufferSize", buffer_size),
        ("getSendQueueSize", |scope, call| {
            let state = udp_of(scope, call.this)?;
            Ok(scope.number(state.queued_bytes.get() as f64))
        }),
        ("getSendQueueCount", |scope, call| {
            let state = udp_of(scope, call.this)?;
            Ok(scope.number(state.queue.borrow().len() as f64))
        }),
        ("close", close),
        ("ref", |scope, call| set_referenced(scope, call, true)),
        ("unref", |scope, call| set_referenced(scope, call, false)),
        ("hasRef", |scope, call| {
            let state = udp_of(scope, call.this)?;
            Ok(scope.boolean(state.referenced.get()))
        }),
        ("getAsyncId", |scope, _call| Ok(scope.number(-1.0))),
        ("getProviderType", |scope, _call| Ok(scope.number(0.0))),
        ("useUserBuffer", |scope, _call| Ok(scope.undefined())),
    ];
    let mut udp = ClassSpec::new("UDP", 0, native_fn(construct));
    for (name, function) in methods {
        udp = udp.with_member(MemberSpec::method(name, native_fn(function)));
    }
    udp = udp.with_member(MemberSpec::accessor(
        "fd",
        Some(native_fn(|scope, call| {
            let state = udp_of(scope, call.this)?;
            let fd = state.socket.borrow().as_ref().map_or(-1, raw_descriptor);
            Ok(scope.number(f64::from(fd)))
        })),
        None,
    ));
    let udp = scope.new_class(udp)?;
    scope.set_named(exports, "UDP", udp)?;
    let send = scope.new_class(ClassSpec::new("SendWrap", 0, native_fn(|_scope, call| Ok(call.this))))?;
    scope.set_named(exports, "SendWrap", send)
}

/// Returns the raw descriptor of the socket.
#[cfg(unix)]
fn raw_descriptor(socket: &UdpSocket) -> i32 {
    std::os::fd::AsRawFd::as_raw_fd(socket)
}

/// Returns minus one because the platform has no raw descriptors.
#[cfg(not(unix))]
fn raw_descriptor(_socket: &UdpSocket) -> i32 {
    -1
}

/// Constructs a UDP handle.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(call.this, Rc::new(UdpState::new()))?;
    Ok(call.this)
}

/// Returns the UDP state wrapped in the given value.
fn udp_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<UdpState>> {
    if !matches!(scope.kind(value), ValueKind::Object) {
        return Err(crate::errors::invalid_this("UDP"));
    }
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<UdpState>().ok())
        .ok_or_else(|| crate::errors::invalid_this("UDP"))
}

/// Returns the numeric code of the error with the given name.
fn code_value(scope: &mut dyn Scope, name: &str) -> Value {
    scope.number(f64::from(uv::code_of_name(name).unwrap_or(uv::UV_UNKNOWN)))
}

/// Returns the numeric code that corresponds to the given input and output error.
fn io_code(scope: &mut dyn Scope, error: &io::Error) -> Value {
    scope.number(f64::from(uv::from_io_error(error)))
}

/// Returns the code of the error that reports an unsupported operation.
#[cfg(not(unix))]
fn not_supported(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(code_value(scope, "ENOTSUP"))
}

/// The IP address and the scope of an address given as text.
fn parse_ip(text: &str) -> Option<(IpAddr, u32)> {
    #[cfg(unix)]
    {
        crate::sockets::parse_address(text)
    }
    #[cfg(not(unix))]
    {
        text.parse::<IpAddr>().ok().map(|ip| (ip, 0))
    }
}

/// Builds the socket address from the given IP address, scope and port.
fn socket_address(ip: IpAddr, scope: u32, port: u16) -> SocketAddr {
    match ip {
        IpAddr::V4(v4) => SocketAddr::V4(SocketAddrV4::new(v4, port)),
        IpAddr::V6(v6) => SocketAddr::V6(SocketAddrV6::new(v6, port, 0, scope)),
    }
}

/// Returns the wildcard address of the same family as the given address.
fn wildcard_of(address: &SocketAddr) -> SocketAddr {
    match address {
        SocketAddr::V4(_) => SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
        SocketAddr::V6(_) => SocketAddr::new(IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED), 0),
    }
}

/// The address given as the arguments `first` (text) and `first + 1` (port).
fn address_arg(scope: &mut dyn Scope, call: &CallInfo<'_>, first: usize) -> JsResult<Option<SocketAddr>> {
    let text = call.arg(scope, first);
    let text = scope.to_rust_string(text)?;
    let port = call.arg(scope, first + 1);
    let port = num_traits::AsPrimitive::<u16>::as_(scope.to_number(port)?);
    Ok(parse_ip(&text).map(|(ip, zone)| socket_address(ip, zone, port)))
}

/// Creates the socket of the family of `address` with the `UV_UDP_*` flags.
fn create_socket(address: &SocketAddr, flags: u32) -> io::Result<UdpSocket> {
    #[cfg(unix)]
    let socket = crate::sockets::udp_socket(address, flags)?;
    #[cfg(windows)]
    let socket = windows_udp_socket(address, flags)?;
    #[cfg(not(any(unix, windows)))]
    let socket = {
        let _ = flags;
        let socket = std::net::UdpSocket::bind(address)?;
        socket.set_nonblocking(true)?;
        socket
    };
    Ok(UdpSocket::from_std(socket))
}

/// Registers the socket with the loop; the handle is created stopped, so a
/// socket that does not receive does not keep the loop alive.
fn attach(scope: &mut dyn Scope, this: Value, state: &Rc<UdpState>) -> JsResult<i32> {
    if state.handle.get().is_some() {
        return Ok(0);
    }
    let core = Environment::from_scope(scope)?.loop_core().clone();
    let target = scope.persist(this, 1)?;
    let callback_state = state.clone();
    let callback: IoCallback = Rc::new(move |scope: &mut dyn Scope, readiness: Readiness| on_ready(scope, &callback_state, readiness));
    let mut guard = state.socket.borrow_mut();
    let Some(socket) = guard.as_mut() else {
        scope.persistent_delete(target);
        return Ok(uv::code_of_name("EBADF").unwrap_or(uv::UV_UNKNOWN));
    };
    match core.io_register(socket, Interest::READABLE | Interest::WRITABLE, callback) {
        Ok(id) => {
            state.handle.set(Some(id));
            state.target.set(Some(target));
            if state.referenced.get() {
                core.handle_ref(id);
            } else {
                core.handle_unref(id);
            }
            if !state.receiving.get() && state.queue.borrow().is_empty() {
                core.handle_stop(id);
            }
            Ok(0)
        }
        Err(error) => {
            scope.persistent_delete(target);
            Ok(uv::from_io_error(&error))
        }
    }
}

/// Creates the socket of the family of `family_of` bound to the wildcard
/// address when the handle has none yet.
fn ensure_socket(scope: &mut dyn Scope, this: Value, state: &Rc<UdpState>, family_of: &SocketAddr) -> JsResult<i32> {
    if state.socket.borrow().is_some() {
        return Ok(0);
    }
    match create_socket(&wildcard_of(family_of), 0) {
        Ok(socket) => {
            *state.socket.borrow_mut() = Some(socket);
            attach(scope, this, state)
        }
        Err(error) => Ok(uv::from_io_error(&error)),
    }
}

/// Binds the UDP socket to the address given in the arguments.
fn bind(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    if state.closed.get() {
        return Ok(code_value(scope, "EBADF"));
    }
    let Some(address) = address_arg(scope, call, 0)? else {
        return Ok(code_value(scope, "EINVAL"));
    };
    let flags = call.arg(scope, 2);
    let flags = num_traits::AsPrimitive::<u32>::as_(scope.as_number(flags).unwrap_or(0.0));
    if state.socket.borrow().is_some() {
        return Ok(code_value(scope, "EINVAL"));
    }
    match create_socket(&address, flags) {
        Ok(socket) => {
            *state.socket.borrow_mut() = Some(socket);
            let status = attach(scope, call.this, &state)?;
            Ok(scope.number(f64::from(status)))
        }
        Err(error) => Ok(io_code(scope, &error)),
    }
}

/// Opens the UDP handle on the descriptor given as the first argument.
fn open(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    #[cfg(unix)]
    {
        let state = udp_of(scope, call.this)?;
        let fd = call.arg(scope, 0);
        let fd = num_traits::AsPrimitive::<i32>::as_(scope.to_number(fd)?);
        if state.socket.borrow().is_some() {
            return Ok(code_value(scope, "EINVAL"));
        }
        match crate::sockets::adopt_udp(fd) {
            Ok(socket) => {
                *state.socket.borrow_mut() = Some(UdpSocket::from_std(socket));
                let status = attach(scope, call.this, &state)?;
                Ok(scope.number(f64::from(status)))
            }
            Err(error) => Ok(io_code(scope, &error)),
        }
    }
    #[cfg(not(unix))]
    {
        not_supported(scope, call)
    }
}

/// Connects the UDP socket to the address given in the arguments.
fn connect(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    if state.closed.get() {
        return Ok(code_value(scope, "EBADF"));
    }
    let Some(address) = address_arg(scope, call, 0)? else {
        return Ok(code_value(scope, "EINVAL"));
    };
    let status = ensure_socket(scope, call.this, &state, &address)?;
    if status != 0 {
        return Ok(scope.number(f64::from(status)));
    }
    let result = state.socket.borrow().as_ref().map(|socket| socket.connect(address));
    match result {
        Some(Ok(())) => {
            state.connected.set(true);
            Ok(scope.number(0.0))
        }
        Some(Err(error)) => Ok(io_code(scope, &error)),
        None => Ok(code_value(scope, "EBADF")),
    }
}

/// Disconnects the UDP socket from its remote address.
fn disconnect(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    if !state.connected.get() {
        return Ok(code_value(scope, "ENOTCONN"));
    }
    #[cfg(any(unix, windows))]
    {
        let result = state.socket.borrow().as_ref().map(disconnect_socket);
        match result {
            Some(Ok(())) => {
                state.connected.set(false);
                Ok(scope.number(0.0))
            }
            Some(Err(error)) => Ok(io_code(scope, &error)),
            None => Ok(code_value(scope, "EBADF")),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        Ok(code_value(scope, "ENOTSUP"))
    }
}

/// Dissolves the association of a connected datagram socket with its peer.
#[cfg(any(unix, windows))]
fn disconnect_socket(socket: &UdpSocket) -> io::Result<()> {
    #[cfg(unix)]
    {
        crate::sockets::udp_disconnect(std::os::fd::AsRawFd::as_raw_fd(socket))
    }
    #[cfg(windows)]
    {
        windows_disconnect(socket)
    }
}

/// The bytes of the buffers in `list`.
fn joined_bytes(scope: &mut dyn Scope, list: Value) -> JsResult<Vec<u8>> {
    let count = scope.array_length(list)?;
    let mut out = Vec::new();
    for index in 0..count {
        let chunk = scope.get(list, PropertyKey::Index(index))?;
        scope.with_bytes(chunk, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes));
    }
    Ok(out)
}

/// The destination of `send(req, list, count, port, address, hasCallback)`;
/// `Ok(None)` for the form without an address (connected sockets), `Err(())`
/// for an address that does not parse.
fn destination_arg(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Result<Option<SocketAddr>, ()>> {
    if call.len() < 6 {
        return Ok(Ok(None));
    }
    let port = call.arg(scope, 3);
    let port = num_traits::AsPrimitive::<u16>::as_(scope.to_number(port)?);
    let text = call.arg(scope, 4);
    let text = scope.to_rust_string(text)?;
    Ok(parse_ip(&text).map(|(ip, zone)| Some(socket_address(ip, zone, port))).ok_or(()))
}

/// Sends one datagram at once.
fn send_now(state: &UdpState, data: &[u8], to: Option<SocketAddr>) -> io::Result<usize> {
    let guard = state.socket.borrow();
    match (guard.as_ref(), to) {
        (Some(socket), Some(to)) => socket.send_to(data, to),
        (Some(socket), None) => socket.send(data),
        (None, _) => Err(io::Error::from(io::ErrorKind::NotConnected)),
    }
}

/// Queues a datagram that has to wait for room in the send buffer; the queue
/// keeps the loop alive until the datagram leaves.
fn enqueue(scope: &mut dyn Scope, state: &UdpState, data: Vec<u8>, to: Option<SocketAddr>, request: Option<Value>) -> JsResult<()> {
    let request = match request {
        Some(request) => Some(scope.persist(request, 1)?),
        None => None,
    };
    let core = Environment::from_scope(scope)?.loop_core().clone();
    let id = core.request_begin();
    state.queued_bytes.set(state.queued_bytes.get() + data.len());
    state.queue.borrow_mut().push_back(Pending { data, to, request, id });
    if let Some(handle) = state.handle.get() {
        core.handle_start(handle);
    }
    Ok(())
}

/// Sends the data given in the arguments through the UDP socket.
fn send(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    if state.closed.get() {
        return Ok(code_value(scope, "EBADF"));
    }
    let Ok(destination) = destination_arg(scope, call)? else {
        return Ok(code_value(scope, "EINVAL"));
    };
    let request = call.arg(scope, 0);
    let list = call.arg(scope, 1);
    let last = call.arg(scope, call.len().saturating_sub(1));
    let wants_callback = scope.to_boolean(last);
    let data = joined_bytes(scope, list)?;
    let family = destination.unwrap_or_else(|| SocketAddr::from(([0, 0, 0, 0], 0)));
    let status = ensure_socket(scope, call.this, &state, &family)?;
    if status != 0 {
        return Ok(scope.number(f64::from(status)));
    }
    // A datagram never overtakes the ones that wait in the queue.
    let attempt = if state.queue.borrow().is_empty() {
        send_now(&state, &data, destination)
    } else {
        Err(io::Error::from(io::ErrorKind::WouldBlock))
    };
    match attempt {
        Ok(sent) => Ok(scope.number(sent as f64 + 1.0)),
        Err(error) if error.kind() != io::ErrorKind::WouldBlock => Ok(io_code(scope, &error)),
        Err(_) => {
            enqueue(scope, &state, data, destination, wants_callback.then_some(request))?;
            Ok(scope.number(0.0))
        }
    }
}

/// Sends the queued datagrams as far as the system accepts them.
fn flush(scope: &mut dyn Scope, state: &Rc<UdpState>) -> JsResult<()> {
    loop {
        let Some(pending) = state.queue.borrow_mut().pop_front() else {
            break;
        };
        match send_now(state, &pending.data, pending.to) {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                state.queue.borrow_mut().push_front(pending);
                return Ok(());
            }
            Ok(sent) => finish_send(scope, state, pending, Ok(sent))?,
            Err(error) => finish_send(scope, state, pending, Err(uv::from_io_error(&error)))?,
        }
    }
    if !state.receiving.get()
        && !state.closed.get()
        && let Some(handle) = state.handle.get()
    {
        Environment::from_scope(scope)?.loop_core().handle_stop(handle);
    }
    Ok(())
}

/// Ends a queued send: releases the request of the loop and calls
/// `req.oncomplete(status, length)` when the program asked for it.
fn finish_send(scope: &mut dyn Scope, state: &UdpState, pending: Pending, outcome: Result<usize, i32>) -> JsResult<()> {
    state.queued_bytes.set(state.queued_bytes.get().saturating_sub(pending.data.len()));
    Environment::from_scope(scope)?.loop_core().request_end(pending.id);
    let Some(request) = pending.request else {
        return Ok(());
    };
    let found = scope.persistent_get(request);
    scope.persistent_delete(request);
    let Some(request) = found else {
        return Ok(());
    };
    let callback = scope.get(request, PropertyKey::Name("oncomplete"))?;
    if scope.is_callable(callback) {
        let (status, sent) = match outcome {
            Ok(sent) => (0.0, sent as f64),
            Err(code) => (f64::from(code), 0.0),
        };
        let status = scope.number(status);
        let sent = scope.number(sent);
        scope.call(callback, request, &[status, sent])?;
    }
    Ok(())
}

/// Handles the readiness of the UDP socket by receiving the pending datagrams.
fn on_ready(scope: &mut dyn Scope, state: &Rc<UdpState>, readiness: Readiness) -> JsResult<()> {
    if state.closed.get() {
        return Ok(());
    }
    if readiness.writable && !state.queue.borrow().is_empty() {
        flush(scope, state)?;
    }
    if readiness.readable || readiness.error || readiness.read_closed {
        drain(scope, state)?;
    }
    Ok(())
}

/// Delivers the datagrams that wait in the receive buffer.
fn drain(scope: &mut dyn Scope, state: &Rc<UdpState>) -> JsResult<()> {
    let mut buffer = vec![0_u8; RECEIVE_BUFFER];
    for _ in 0..DRAIN_LIMIT {
        if !state.receiving.get() || state.closed.get() {
            return Ok(());
        }
        let received = match state.socket.borrow().as_ref() {
            Some(socket) => socket.recv_from(&mut buffer),
            None => return Ok(()),
        };
        match received {
            Ok((length, from)) => deliver(scope, state, Ok((buffer.get(..length).unwrap_or_default(), from)))?,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            // Windows reports an earlier failed send (an ICMP port unreachable message) as a
            // reset on the next receive; libuv skips WSAECONNRESET and WSAENETRESET there.
            #[cfg(windows)]
            Err(error) if matches!(error.raw_os_error(), Some(WINDOWS_ECONNRESET | WINDOWS_ENETRESET)) => {}
            Err(error) => {
                let refused = error.kind() == io::ErrorKind::ConnectionRefused;
                deliver(scope, state, Err(uv::from_io_error(&error)))?;
                if !refused {
                    return Ok(());
                }
            }
        }
    }
    let state = state.clone();
    Environment::from_scope(scope)?
        .loop_core()
        .post_pending(Box::new(move |scope: &mut dyn Scope| drain(scope, &state)));
    Ok(())
}

/// Writes the given socket address into the output object.
fn fill_address(scope: &mut dyn Scope, out: Value, address: SocketAddr) -> JsResult<()> {
    scope.set_string(out, "address", &address.ip().to_string())?;
    scope.set_string(out, "family", if address.is_ipv4() { "IPv4" } else { "IPv6" })?;
    scope.set_number(out, "port", f64::from(address.port()))
}

/// Calls `handle.onmessage(length, handle, buffer, rinfo)`.
fn deliver(scope: &mut dyn Scope, state: &UdpState, outcome: Result<(&[u8], SocketAddr), i32>) -> JsResult<()> {
    let Some(this) = state.target.get().and_then(|target| scope.persistent_get(target)) else {
        return Ok(());
    };
    let callback = scope.get(this, PropertyKey::Name("onmessage"))?;
    if !scope.is_callable(callback) {
        return Ok(());
    }
    match outcome {
        Ok((bytes, from)) => {
            let length = scope.number(bytes.len() as f64);
            let buffer = crate::bindings::fs::codec::make_buffer(scope, bytes.to_vec())?;
            let info = scope.new_object()?;
            fill_address(scope, info, from)?;
            scope.call(callback, this, &[length, this, buffer, info])?;
        }
        Err(code) => {
            let length = scope.number(f64::from(code));
            let undefined = scope.undefined();
            scope.call(callback, this, &[length, this, undefined, undefined])?;
        }
    }
    Ok(())
}

/// Starts receiving datagrams on the UDP socket.
fn recv_start(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    if state.closed.get() {
        return Ok(code_value(scope, "EBADF"));
    }
    if state.receiving.get() {
        return Ok(code_value(scope, "EALREADY"));
    }
    let status = ensure_socket(scope, call.this, &state, &SocketAddr::from(([0, 0, 0, 0], 0)))?;
    if status != 0 {
        return Ok(scope.number(f64::from(status)));
    }
    state.receiving.set(true);
    let core = Environment::from_scope(scope)?.loop_core().clone();
    if let Some(handle) = state.handle.get() {
        core.handle_start(handle);
    }
    let pending = state.clone();
    core.post_pending(Box::new(move |scope: &mut dyn Scope| drain(scope, &pending)));
    Ok(scope.number(0.0))
}

/// Stops receiving datagrams on the UDP socket.
fn recv_stop(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    state.receiving.set(false);
    if state.queue.borrow().is_empty()
        && let Some(handle) = state.handle.get()
    {
        Environment::from_scope(scope)?.loop_core().handle_stop(handle);
    }
    Ok(scope.number(0.0))
}

/// Fills the output object with the local or the remote address of the socket.
fn address_of(scope: &mut dyn Scope, call: &CallInfo<'_>, local: bool) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    let out = call.arg(scope, 0);
    let found = state.socket.borrow().as_ref().map(|socket| if local { socket.local_addr() } else { socket.peer_addr() });
    match found {
        None => Ok(code_value(scope, "EBADF")),
        Some(Err(error)) if local => Ok(io_code(scope, &error)),
        Some(Err(_)) => Ok(code_value(scope, "ENOTCONN")),
        Some(Ok(address)) => {
            if matches!(scope.kind(out), ValueKind::Object) {
                fill_address(scope, out, address)?;
            }
            Ok(scope.number(0.0))
        }
    }
}

/// Runs `action` on the socket and turns its result into the return value of
/// a method: 0, or the libuv code of the failure.
fn with_socket(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    action: impl FnOnce(&UdpSocket) -> io::Result<()>,
) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    let result = state.socket.borrow().as_ref().map(action);
    match result {
        Some(Ok(())) => Ok(scope.number(0.0)),
        Some(Err(error)) => Ok(io_code(scope, &error)),
        None => Ok(code_value(scope, "EBADF")),
    }
}

/// Enables or disables the permission to send broadcast datagrams.
fn set_broadcast(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let flag = call.arg(scope, 0);
    let flag = scope.to_boolean(flag);
    with_socket(scope, call, |socket| socket.set_broadcast(flag))
}

/// The number of the argument 0 when it is a lifetime in `1..=255`.
fn hop_limit(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Option<u32>> {
    let value = call.arg(scope, 0);
    let value = scope.to_number(value)?;
    Ok((1.0..=255.0).contains(&value).then_some(num_traits::AsPrimitive::<u32>::as_(value)))
}

/// Returns whether the socket is bound to an IPv6 address.
fn is_ipv6(socket: &UdpSocket) -> bool {
    socket.local_addr().is_ok_and(|address| address.is_ipv6())
}

/// Sets the time to live of the datagrams sent by the socket.
fn set_ttl(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(ttl) = hop_limit(scope, call)? else {
        return Ok(code_value(scope, "EINVAL"));
    };
    with_socket(scope, call, |socket| {
        if is_ipv6(socket) {
            ipv6_hops(socket, ttl, false)
        } else {
            socket.set_ttl(ttl)
        }
    })
}

/// Sets the time to live of the multicast datagrams sent by the socket.
fn set_multicast_ttl(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(ttl) = hop_limit(scope, call)? else {
        return Ok(code_value(scope, "EINVAL"));
    };
    with_socket(scope, call, |socket| {
        if is_ipv6(socket) {
            ipv6_hops(socket, ttl, true)
        } else {
            socket.set_multicast_ttl_v4(ttl)
        }
    })
}

/// Enables or disables the loopback of the multicast datagrams.
fn set_multicast_loopback(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let flag = call.arg(scope, 0);
    let flag = scope.to_boolean(flag);
    with_socket(scope, call, |socket| {
        if is_ipv6(socket) {
            socket.set_multicast_loop_v6(flag)
        } else {
            socket.set_multicast_loop_v4(flag)
        }
    })
}

/// Sets `IPV6_UNICAST_HOPS` or, with `multicast`, `IPV6_MULTICAST_HOPS`.
#[cfg(unix)]
fn ipv6_hops(socket: &UdpSocket, hops: u32, multicast: bool) -> io::Result<()> {
    let name = if multicast { libc::IPV6_MULTICAST_HOPS } else { libc::IPV6_UNICAST_HOPS };
    crate::sockets::set_int_option(std::os::fd::AsRawFd::as_raw_fd(socket), libc::IPPROTO_IPV6, name, num_traits::AsPrimitive::<i32>::as_(hops))
}

/// Returns an error because the platform does not support setting the hop limit.
#[cfg(not(unix))]
fn ipv6_hops(_socket: &UdpSocket, _hops: u32, _multicast: bool) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Sets the interface used for the multicast datagrams.
fn set_multicast_interface(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let text = call.arg(scope, 0);
    let text = scope.to_rust_string(text)?;
    let Some((ip, zone)) = parse_ip(&text) else {
        return Ok(code_value(scope, "EINVAL"));
    };
    with_socket(scope, call, |socket| multicast_interface(socket, ip, zone))
}

/// Sets the multicast interface of the socket to the given address and zone.
#[cfg(unix)]
fn multicast_interface(socket: &UdpSocket, ip: IpAddr, zone: u32) -> io::Result<()> {
    let fd = std::os::fd::AsRawFd::as_raw_fd(socket);
    match ip {
        IpAddr::V4(v4) => crate::sockets::set_ipv4_option(fd, libc::IPPROTO_IP, libc::IP_MULTICAST_IF, v4),
        IpAddr::V6(_) => crate::sockets::set_int_option(fd, libc::IPPROTO_IPV6, libc::IPV6_MULTICAST_IF, num_traits::AsPrimitive::<i32>::as_(zone)),
    }
}

/// Returns an error because the platform does not support setting the multicast interface.
#[cfg(not(unix))]
fn multicast_interface(_socket: &UdpSocket, _ip: IpAddr, _zone: u32) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// `addMembership` and `dropMembership`: `(multicastAddress, interfaceAddress)`.
fn membership(scope: &mut dyn Scope, call: &CallInfo<'_>, join: bool) -> JsResult<Value> {
    let group = call.arg(scope, 0);
    let group = scope.to_rust_string(group)?;
    let interface = call.arg(scope, 1);
    let interface = if scope.as_string(interface).is_some() { Some(scope.to_rust_string(interface)?) } else { None };
    let Some((group, _)) = parse_ip(&group) else {
        return Ok(code_value(scope, "EINVAL"));
    };
    let interface = match interface.as_deref() {
        None => None,
        Some(text) => match parse_ip(text) {
            Some(found) => Some(found),
            None => return Ok(code_value(scope, "EINVAL")),
        },
    };
    with_socket(scope, call, |socket| match group {
        IpAddr::V4(group) => {
            let interface = match interface {
                Some((IpAddr::V4(address), _)) => address,
                None => Ipv4Addr::UNSPECIFIED,
                Some(_) => return Err(io::Error::from(io::ErrorKind::InvalidInput)),
            };
            if join { socket.join_multicast_v4(&group, &interface) } else { socket.leave_multicast_v4(&group, &interface) }
        }
        IpAddr::V6(group) => {
            let index = interface.map_or(0, |(_, zone)| zone);
            if join { socket.join_multicast_v6(&group, index) } else { socket.leave_multicast_v6(&group, index) }
        }
    })
}

/// `addSourceSpecificMembership` and `dropSourceSpecificMembership`:
/// `(sourceAddress, groupAddress, interfaceAddress)`, IPv4 on Linux.
fn source_membership(scope: &mut dyn Scope, call: &CallInfo<'_>, join: bool) -> JsResult<Value> {
    let mut addresses = Vec::new();
    for index in 0..3 {
        let value = call.arg(scope, index);
        if scope.as_string(value).is_some() {
            let text = scope.to_rust_string(value)?;
            match text.parse::<Ipv4Addr>() {
                Ok(address) => addresses.push(address),
                Err(_) => return Ok(code_value(scope, "EINVAL")),
            }
        } else if index == 2 {
            addresses.push(Ipv4Addr::UNSPECIFIED);
        } else {
            return Ok(code_value(scope, "EINVAL"));
        }
    }
    #[cfg(unix)]
    {
        let &[first, second, third] = addresses.as_slice() else {
            return Ok(code_value(scope, "EINVAL"));
        };
        with_socket(scope, call, |socket| {
            let fd = std::os::fd::AsRawFd::as_raw_fd(socket);
            crate::sockets::source_membership(fd, join, first, second, third)
        })
    }
    #[cfg(not(unix))]
    {
        let _ = (join, addresses);
        not_supported(scope, call)
    }
}

/// Reads (`size` 0) or sets the receive or send buffer of the socket.
fn socket_buffer(socket: &UdpSocket, receive: bool, size: i32) -> io::Result<i32> {
    #[cfg(unix)]
    {
        let fd = std::os::fd::AsRawFd::as_raw_fd(socket);
        let name = if receive { libc::SO_RCVBUF } else { libc::SO_SNDBUF };
        if size == 0 {
            crate::sockets::int_option(fd, libc::SOL_SOCKET, name)
        } else {
            crate::sockets::set_int_option(fd, libc::SOL_SOCKET, name, size).map(|()| size)
        }
    }
    #[cfg(windows)]
    {
        windows_buffer(socket, receive, size)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (socket, receive, size);
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Reads (`size` 0) or sets `SO_RCVBUF` or `SO_SNDBUF` of a Windows socket.
#[cfg(windows)]
#[allow(unsafe_code, reason = "getsockopt and setsockopt take a pointer to an integer on the stack")]
fn windows_buffer(socket: &UdpSocket, receive: bool, size: i32) -> io::Result<i32> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SO_RCVBUF, SO_SNDBUF, SOCKET, SOL_SOCKET, getsockopt, setsockopt};
    let raw = socket.as_raw_socket() as SOCKET;
    let name = if receive { SO_RCVBUF } else { SO_SNDBUF };
    let mut value: i32 = size;
    let mut length = std::mem::size_of::<i32>() as i32;
    // SAFETY: the socket is open while the reference lives, and the pointers describe
    // the integer and its length on the stack.
    let status = unsafe {
        if size == 0 {
            getsockopt(raw, SOL_SOCKET, name, std::ptr::addr_of_mut!(value).cast::<u8>(), &mut length)
        } else {
            setsockopt(raw, SOL_SOCKET, name, std::ptr::addr_of!(value).cast::<u8>(), length)
        }
    };
    if status == 0 { Ok(value) } else { Err(io::Error::last_os_error()) }
}

/// `flags` of a UDP bind on Windows: the socket accepts IPv6 traffic only.
#[cfg(windows)]
const WINDOWS_UDP_IPV6ONLY: u32 = 1;
/// `flags` of a UDP bind on Windows: another socket may bind the same address.
#[cfg(windows)]
const WINDOWS_UDP_REUSEADDR: u32 = 4;
/// `flags` of a UDP bind on Windows: not supported by the system.
#[cfg(windows)]
const WINDOWS_UDP_REUSEPORT: u32 = 8;
/// `WSAECONNRESET`: a receive reports that an earlier send reached a closed port.
#[cfg(windows)]
const WINDOWS_ECONNRESET: i32 = 10054;
/// `WSAENETRESET`: a receive reports that an earlier send hit a reset network.
#[cfg(windows)]
const WINDOWS_ENETRESET: i32 = 10052;
/// `ERROR_NOT_SUPPORTED`, which `uv::from_windows_error` translates to `UV_ENOTSUP`.
#[cfg(windows)]
const ERROR_NOT_SUPPORTED: i32 = 50;
/// `ERROR_INVALID_PARAMETER`, which `uv::from_windows_error` translates to `UV_EINVAL`.
#[cfg(windows)]
const ERROR_INVALID_PARAMETER: i32 = 87;

/// A socket address in the layout of `SOCKADDR_IN` or `SOCKADDR_IN6`.
#[cfg(windows)]
#[repr(C, align(8))]
struct WindowsAddress {
    bytes: [u8; 28],
    length: i32,
}

#[cfg(windows)]
impl WindowsAddress {
    /// Builds the Windows socket address from the given socket address.
    fn of(address: &SocketAddr) -> WindowsAddress {
        use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
        let mut bytes = [0_u8; 28];
        let length = match address {
            SocketAddr::V4(v4) => {
                bytes[0..2].copy_from_slice(&AF_INET.to_ne_bytes());
                bytes[2..4].copy_from_slice(&v4.port().to_be_bytes());
                bytes[4..8].copy_from_slice(&v4.ip().octets());
                16
            }
            SocketAddr::V6(v6) => {
                bytes[0..2].copy_from_slice(&AF_INET6.to_ne_bytes());
                bytes[2..4].copy_from_slice(&v6.port().to_be_bytes());
                bytes[4..8].copy_from_slice(&v6.flowinfo().to_ne_bytes());
                bytes[8..24].copy_from_slice(&v6.ip().octets());
                bytes[24..28].copy_from_slice(&v6.scope_id().to_ne_bytes());
                28
            }
        };
        WindowsAddress { bytes, length }
    }
}

/// Initializes WinSock once, because the socket calls below run before the
/// standard library has created any socket.
#[cfg(windows)]
#[allow(unsafe_code, reason = "WSAStartup takes a pointer to a structure on the stack")]
fn windows_startup() {
    use std::sync::Once;
    use windows_sys::Win32::Networking::WinSock::{WSADATA, WSAStartup};
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // SAFETY: an all-zero WSADATA is a valid value of the type, and the pointer
        // describes it for the duration of the call.
        unsafe {
            let mut data: WSADATA = std::mem::zeroed();
            WSAStartup(0x0202, &mut data);
        }
    });
}

/// Sets an integer option of a Windows socket.
#[cfg(windows)]
#[allow(unsafe_code, reason = "setsockopt takes a pointer to an integer on the stack")]
fn windows_set_int(socket: &std::net::UdpSocket, level: i32, name: i32, value: i32) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SOCKET, setsockopt};
    let raw = socket.as_raw_socket() as SOCKET;
    // SAFETY: the socket is open while the reference lives, and the pointer and the
    // length describe the integer on the stack.
    let status = unsafe { setsockopt(raw, level, name, std::ptr::addr_of!(value).cast::<u8>(), std::mem::size_of::<i32>() as i32) };
    if status == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Creates a nonblocking UDP socket of the family of `address` the way libuv
/// does on Windows: the options are set before the bind, `UV_UDP_REUSEPORT` is
/// not supported, and an IPv6 socket is dual-stack unless `UV_UDP_IPV6ONLY` is set.
#[cfg(windows)]
#[allow(unsafe_code, reason = "WSASocketW, from_raw_socket and bind take raw sockets and pointers to addresses")]
fn windows_udp_socket(address: &SocketAddr, flags: u32) -> io::Result<std::net::UdpSocket> {
    use std::os::windows::io::{FromRawSocket, RawSocket};
    use std::ptr::null;
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, INVALID_SOCKET, IPPROTO_IPV6, IPV6_V6ONLY, SO_REUSEADDR, SOCK_DGRAM, SOCKADDR, SOL_SOCKET, WSA_FLAG_NO_HANDLE_INHERIT, WSA_FLAG_OVERLAPPED,
        WSASocketW, bind,
    };
    if flags & WINDOWS_UDP_REUSEPORT != 0 {
        return Err(io::Error::from_raw_os_error(ERROR_NOT_SUPPORTED));
    }
    if flags & WINDOWS_UDP_IPV6ONLY != 0 && !address.is_ipv6() {
        return Err(io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER));
    }
    windows_startup();
    let family = if address.is_ipv4() { AF_INET } else { AF_INET6 };
    // SAFETY: the protocol information is null, which WSASocketW accepts.
    let raw = unsafe { WSASocketW(i32::from(family), SOCK_DGRAM, 0, null(), 0, WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT) };
    if raw == INVALID_SOCKET {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: raw is a new socket that nothing else owns; the standard library socket
    // closes it on every path below.
    let socket = unsafe { std::net::UdpSocket::from_raw_socket(raw as RawSocket) };
    if flags & WINDOWS_UDP_REUSEADDR != 0 {
        windows_set_int(&socket, SOL_SOCKET, SO_REUSEADDR, 1)?;
    }
    if address.is_ipv6() {
        if flags & WINDOWS_UDP_IPV6ONLY != 0 {
            windows_set_int(&socket, IPPROTO_IPV6, IPV6_V6ONLY, 1)?;
        } else {
            // libuv ignores a failure here, which happens when the host has no IPv4 stack.
            let _ = windows_set_int(&socket, IPPROTO_IPV6, IPV6_V6ONLY, 0);
        }
    }
    let raw_address = WindowsAddress::of(address);
    // SAFETY: the pointer and the length describe the address that raw_address owns.
    let status = unsafe { bind(raw, raw_address.bytes.as_ptr().cast::<SOCKADDR>(), raw_address.length) };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    socket.set_nonblocking(true)?;
    Ok(socket)
}

/// Dissolves the association of a connected datagram socket by a connect to an
/// address of the family `AF_UNSPEC`, the call that libuv makes on Windows.
#[cfg(windows)]
#[allow(unsafe_code, reason = "connect takes a pointer to an address on the stack")]
fn windows_disconnect(socket: &UdpSocket) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SOCKADDR, SOCKADDR_STORAGE, SOCKET, connect};
    let raw = socket.as_raw_socket() as SOCKET;
    // SAFETY: an all-zero SOCKADDR_STORAGE is a valid value of the type and has the
    // family AF_UNSPEC.
    let unspecified: SOCKADDR_STORAGE = unsafe { std::mem::zeroed() };
    // SAFETY: the socket is open while the reference lives, and the pointer and the
    // length describe the address on the stack.
    let status = unsafe { connect(raw, std::ptr::addr_of!(unspecified).cast::<SOCKADDR>(), std::mem::size_of::<SOCKADDR_STORAGE>() as i32) };
    if status == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// `bufferSize(size, isRecv, ctx)`.
fn buffer_size(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    let size = call.arg(scope, 0);
    let size = num_traits::AsPrimitive::<i32>::as_(scope.to_number(size)?);
    let receive = call.arg(scope, 1);
    let receive = scope.to_boolean(receive);
    let context = call.arg(scope, 2);
    let result = match state.socket.borrow().as_ref() {
        Some(socket) => socket_buffer(socket, receive, size).map_err(|error| uv::from_io_error(&error)),
        None => Err(uv::code_of_name("EBADF").unwrap_or(uv::UV_UNKNOWN)),
    };
    match result {
        Ok(value) => Ok(scope.number(f64::from(value))),
        Err(code) => {
            if matches!(scope.kind(context), ValueKind::Object) {
                scope.set_number(context, "errno", f64::from(code))?;
                scope.set_string(context, "code", &uv::name(code))?;
                scope.set_string(context, "message", &uv::message(code))?;
                scope.set_string(context, "syscall", if receive { "uv_recv_buffer_size" } else { "uv_send_buffer_size" })?;
            }
            Ok(scope.undefined())
        }
    }
}

/// Sets whether the UDP handle keeps the event loop alive.
fn set_referenced(scope: &mut dyn Scope, call: &CallInfo<'_>, referenced: bool) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    state.referenced.set(referenced);
    if let Some(handle) = state.handle.get() {
        let core = Environment::from_scope(scope)?.loop_core().clone();
        if referenced {
            core.handle_ref(handle);
        } else {
            core.handle_unref(handle);
        }
    }
    Ok(scope.undefined())
}

/// `close(callback)`: queued sends end with `UV_ECANCELED`, the socket leaves
/// the poller and the callback runs in the pending phase.
fn close(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = udp_of(scope, call.this)?;
    if state.closed.replace(true) {
        return Ok(scope.undefined());
    }
    state.receiving.set(false);
    let canceled = uv::code_of_name("ECANCELED").unwrap_or(uv::UV_UNKNOWN);
    let queued: Vec<Pending> = state.queue.borrow_mut().drain(..).collect();
    for pending in queued {
        finish_send(scope, &state, pending, Err(canceled))?;
    }
    let core = Environment::from_scope(scope)?.loop_core().clone();
    let socket = state.socket.borrow_mut().take();
    match (state.handle.take(), socket) {
        (Some(handle), Some(mut socket)) => {
            core.io_deregister(handle, &mut socket).ok();
        }
        (Some(handle), None) => core.handle_close(handle, None),
        _ => {}
    }
    if let Some(target) = state.target.take() {
        scope.persistent_delete(target);
    }
    let callback = call.arg(scope, 0);
    if scope.is_callable(callback) {
        let callback = scope.persist(callback, 1)?;
        let this = scope.persist(call.this, 1)?;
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
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
