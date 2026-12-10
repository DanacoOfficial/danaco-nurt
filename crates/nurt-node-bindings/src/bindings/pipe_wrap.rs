// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/pipe_wrap.rs
// Responsibility:   The internalBinding('pipe_wrap') binding: pipe stream handles over descriptors and child process pipes.
// Dependencies:     nurt_js, crate::bindings::stream_wrap, crate::local_socket
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `pipe_wrap` binding.
//!
//! `new Pipe(type)` creates a stream handle (`constants.SOCKET`, `SERVER` or
//! `IPC`) with the members of `stream_wrap`. `pipe.open(fd)` attaches the
//! descriptor (the standard streams through the standard library); the pipes
//! of a child process are attached by the `process_wrap` binding. On Unix a
//! descriptor that is a socket, such as the end of the IPC channel that a
//! parent passes as `NODE_CHANNEL_FD`, becomes a socket endpoint that shuts
//! down when closed. Unix domain sockets and Windows named pipes (`bind`,
//! `listen`, `connect`, `fchmod`, `setPendingInstances`, `close`, `ref`,
//! `unref`) are implemented by `crate::local_socket`; `fchmod` returns
//! `UV_ENOTSUP` on Windows.

use std::rc::Rc;

use nurt_js::{CallInfo, ClassSpec, JsResult, MemberSpec, Scope, ScopeExt, Value, native_fn};

use crate::bindings::stream_wrap::{Endpoint, StreamState, endpoint_for, stream_class, stream_of};
use crate::environment::Environment;
use crate::local_socket;
use crate::uv;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    for (name, value) in [("SOCKET", 0.0), ("SERVER", 1.0), ("IPC", 2.0), ("UV_READABLE", 1.0), ("UV_WRITABLE", 2.0)] {
        scope.set_number(constants, name, value)?;
    }
    scope.set_named(exports, "constants", constants)?;
    let class = scope.new_class(
        stream_class("Pipe", native_fn(construct))
            .with_member(MemberSpec::method("open", native_fn(open)))
            .with_member(MemberSpec::method("bind", native_fn(local_socket::bind)))
            .with_member(MemberSpec::method("listen", native_fn(local_socket::listen)))
            .with_member(MemberSpec::method("connect", native_fn(local_socket::connect)))
            .with_member(MemberSpec::method("fchmod", native_fn(local_socket::fchmod)))
            .with_member(MemberSpec::method("setPendingInstances", native_fn(local_socket::set_pending_instances)))
            .with_member(MemberSpec::method("close", native_fn(local_socket::close)))
            .with_member(MemberSpec::method("ref", native_fn(|scope, call| local_socket::reference(scope, call, true))))
            .with_member(MemberSpec::method("unref", native_fn(|scope, call| local_socket::reference(scope, call, false)))),
    )?;
    local_socket::remember_class(scope, class)?;
    scope.set_named(exports, "Pipe", class)?;
    let connect = scope.new_class(ClassSpec::new("PipeConnectWrap", 0, native_fn(|_scope, call| Ok(call.this))))?;
    scope.set_named(exports, "PipeConnectWrap", connect)
}

/// Constructs a pipe handle with a new stream state.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(call.this, Rc::new(StreamState::new()))?;
    Ok(call.this)
}

/// Opens the pipe handle on the file descriptor given as the first argument.
fn open(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let fd = call.arg(scope, 0);
    let fd = num_traits::AsPrimitive::<i32>::as_(scope.to_number(fd)?);
    match pipe_endpoint(fd) {
        Ok(endpoint) => {
            state.fd.set(fd);
            *state.endpoint.borrow_mut() = Some(endpoint);
            Ok(scope.number(0.0))
        }
        Err(error) => Ok(scope.number(f64::from(uv::from_io_error(&error)))),
    }
}

/// The endpoint of the descriptor `fd`: a socket becomes a socket endpoint,
/// and the original descriptor stops being inherited by programs that this
/// process starts, as the channel of Node is not.
#[cfg(unix)]
#[allow(unsafe_code, reason = "fcntl only changes a flag of a descriptor number that JavaScript passed")]
fn pipe_endpoint(fd: i32) -> std::io::Result<Endpoint> {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    match endpoint_for(fd)? {
        Endpoint::File(file) if fd > 2 => {
            let stream = UnixStream::from(OwnedFd::from(file));
            if stream.local_addr().is_ok() {
                // SAFETY: F_SETFD with FD_CLOEXEC reads and writes no memory; an invalid
                // descriptor makes the call fail, which is ignored.
                unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
                Ok(Endpoint::Unix(stream))
            } else {
                Ok(Endpoint::File(std::fs::File::from(OwnedFd::from(stream))))
            }
        }
        other => Ok(other),
    }
}

/// The endpoint of the descriptor `fd`.
#[cfg(not(unix))]
fn pipe_endpoint(fd: i32) -> std::io::Result<Endpoint> {
    endpoint_for(fd)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
