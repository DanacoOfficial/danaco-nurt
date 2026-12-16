// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/ipc_handle.rs
// Responsibility:   Sends and receives handles (sockets and servers) over the IPC channel of a child process.
// Dependencies:     nurt_js, libc, crate::bindings::stream_wrap
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Handles over the IPC channel.
//!
//! `child.send(message, handle)` and `process.send(message, handle)` of Node
//! pass a socket or a server to the other process. On Unix the channel is a
//! Unix domain socket, and the descriptor travels with the first bytes of the
//! message as an `SCM_RIGHTS` control message (`sendmsg`). The reading side
//! receives it with `recvmsg`, wraps it in a new `TCP` or `Pipe` handle, as
//! `uv_accept` does for a pending handle, and stores it in the property
//! `pendingHandle` of the channel before it calls `onread`, which is where
//! `lib/internal/child_process.js` takes it from.
//!
//! The unsafe blocks of this file are the calls of `sendmsg`, `recvmsg` and
//! the reading of the control messages; each one states what it relies on.
//! Windows has no such channel: a write with a handle fails there.

use nurt_js::{JsResult, Scope, Value};
#[cfg(unix)]
use nurt_js::{PropertyKey, ScopeExt};

use crate::bindings::stream_wrap::stream_of;

/// A descriptor that arrived over the channel.
#[cfg(unix)]
pub(crate) type Received = std::os::fd::OwnedFd;

/// A descriptor that arrived over the channel; Windows receives none.
#[cfg(not(unix))]
pub(crate) enum Received {}

/// The size of the control message buffer, in words of 8 bytes.
#[cfg(unix)]
const CONTROL_WORDS: usize = 8;

/// The descriptor of the handle `handle` that is sent over a channel.
///
/// # Errors
///
/// Fails with `ERR_METHOD_NOT_IMPLEMENTED` for an object that has no
/// descriptor to send, such as a closed handle or a UDP socket.
pub(crate) fn descriptor(scope: &mut dyn Scope, handle: Value) -> JsResult<i32> {
    let found = stream_of(scope, handle).ok().and_then(|state| {
        state
            .endpoint
            .borrow()
            .as_ref()
            .and_then(|endpoint| endpoint.raw_fd())
    });
    let found = match found {
        Some(fd) => Some(fd),
        None => crate::bindings::tcp_wrap::listener_fd(scope, handle),
    };
    if found.is_some()
        && let Ok(state) = stream_of(scope, handle)
    {
        state.shared.set(true);
    }
    found.ok_or_else(|| {
        crate::errors::node_error(
            nurt_js::ErrorKind::Error,
            "ERR_METHOD_NOT_IMPLEMENTED",
            "The send(message, handle) method is not implemented for this kind of handle",
        )
    })
}

/// Sends `data` with the descriptor `fd` over the channel `socket`.
///
/// # Errors
///
/// Fails with the error of `sendmsg` or of the write of the rest of `data`.
#[cfg(unix)]
pub(crate) fn send(
    socket: &std::os::unix::net::UnixStream,
    data: &[u8],
    fd: i32,
) -> std::io::Result<()> {
    use std::io::Write as _;
    if data.is_empty() {
        return Ok(());
    }
    let sent = send_first(socket, data, fd)?;
    match data.get(sent..) {
        Some(rest) if !rest.is_empty() => {
            let mut stream = socket;
            stream.write_all(rest)
        }
        _ => Ok(()),
    }
}

/// The size of one descriptor in a control message.
#[cfg(unix)]
fn fd_size() -> u32 {
    u32::try_from(std::mem::size_of::<i32>()).unwrap_or(4)
}

/// The flags of `sendmsg` that keep a closed peer from raising `SIGPIPE`.
#[cfg(any(target_os = "linux", target_os = "android"))]
const SEND_FLAGS: libc::c_int = libc::MSG_NOSIGNAL;

/// The flags of `sendmsg`; the other systems have no per-call flag.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
const SEND_FLAGS: libc::c_int = 0;

/// The flags of `recvmsg` that close the received descriptors on `exec`.
#[cfg(any(target_os = "linux", target_os = "android"))]
const RECEIVE_FLAGS: libc::c_int = libc::MSG_CMSG_CLOEXEC;

/// The flags of `recvmsg`; the other systems have no per-call flag.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
const RECEIVE_FLAGS: libc::c_int = 0;

/// Sends the first part of `data` with `fd` in one `sendmsg`; returns the
/// number of bytes that were sent.
#[cfg(unix)]
#[allow(unsafe_code, reason = "sendmsg has no standard wrapper")]
fn send_first(
    socket: &std::os::unix::net::UnixStream,
    data: &[u8],
    fd: i32,
) -> std::io::Result<usize> {
    use std::os::fd::AsRawFd as _;
    let mut control = [0_u64; CONTROL_WORDS];
    let mut vector = libc::iovec {
        iov_base: data.as_ptr().cast_mut().cast(),
        iov_len: data.len(),
    };
    // SAFETY: an all-zero `msghdr` is a valid message without name, vectors or
    // control data; the fields are filled in below.
    let mut header: libc::msghdr = unsafe { std::mem::zeroed() };
    header.msg_iov = &raw mut vector;
    header.msg_iovlen = 1;
    header.msg_control = control.as_mut_ptr().cast();
    #[allow(
        clippy::useless_conversion,
        reason = "the type of msg_controllen differs between the platforms"
    )]
    // SAFETY: `CMSG_SPACE` only computes a size.
    let control_length = unsafe { libc::CMSG_SPACE(fd_size()) }
        .try_into()
        .unwrap_or_default();
    header.msg_controllen = control_length;
    // SAFETY: `msg_control` points to `control`, which is aligned to 8 bytes
    // and larger than the space of one `SCM_RIGHTS` message, so the first
    // header and its data lie inside it.
    unsafe {
        let message = libc::CMSG_FIRSTHDR(&raw const header);
        (*message).cmsg_level = libc::SOL_SOCKET;
        (*message).cmsg_type = libc::SCM_RIGHTS;
        #[allow(
            clippy::useless_conversion,
            reason = "the type of cmsg_len differs between the platforms"
        )]
        let length = libc::CMSG_LEN(fd_size()).try_into().unwrap_or_default();
        (*message).cmsg_len = length;
        std::ptr::write_unaligned(libc::CMSG_DATA(message).cast::<i32>(), fd);
    }
    loop {
        // SAFETY: `header` and everything it points to (`vector`, `data` and
        // `control`) live until the call returns; the descriptor is open for
        // as long as `socket` is.
        let count = unsafe { libc::sendmsg(socket.as_raw_fd(), &raw const header, SEND_FLAGS) };
        if let Ok(count) = usize::try_from(count) {
            return Ok(count);
        }
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Reads up to `buffer.len()` bytes from the channel `socket` and returns the
/// count with the first descriptor that came with them. Further descriptors
/// are closed.
///
/// # Errors
///
/// Fails with the error of `recvmsg`.
#[cfg(unix)]
#[allow(unsafe_code, reason = "recvmsg has no standard wrapper")]
pub(crate) fn receive(
    socket: &std::os::unix::net::UnixStream,
    buffer: &mut [u8],
) -> std::io::Result<(usize, Option<Received>)> {
    use std::os::fd::AsRawFd as _;
    let mut control = [0_u64; CONTROL_WORDS];
    let mut vector = libc::iovec {
        iov_base: buffer.as_mut_ptr().cast(),
        iov_len: buffer.len(),
    };
    // SAFETY: an all-zero `msghdr` is a valid message without name, vectors or
    // control data; the fields are filled in below.
    let mut header: libc::msghdr = unsafe { std::mem::zeroed() };
    header.msg_iov = &raw mut vector;
    header.msg_iovlen = 1;
    header.msg_control = control.as_mut_ptr().cast();
    #[allow(
        clippy::useless_conversion,
        reason = "the type of msg_controllen differs between the platforms"
    )]
    let control_length = std::mem::size_of_val(&control)
        .try_into()
        .unwrap_or_default();
    header.msg_controllen = control_length;
    let count = loop {
        // SAFETY: `header` and everything it points to (`vector`, `buffer`
        // and `control`) live until the call returns and are writable.
        let count = unsafe { libc::recvmsg(socket.as_raw_fd(), &raw mut header, RECEIVE_FLAGS) };
        if let Ok(count) = usize::try_from(count) {
            break count;
        }
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error);
        }
    };
    Ok((count, descriptors(&header).into_iter().next()))
}

/// The descriptors in the control messages of a received `header`; the caller
/// owns them from now on.
#[cfg(unix)]
#[allow(unsafe_code, reason = "walks the control messages that recvmsg wrote")]
fn descriptors(header: &libc::msghdr) -> Vec<Received> {
    use std::os::fd::FromRawFd as _;
    let mut found = Vec::new();
    // SAFETY: `header` was filled in by a successful `recvmsg`, so its control
    // buffer holds well-formed messages; the macros stay inside that buffer,
    // and a message of the level and type below holds whole descriptors that
    // the kernel opened for this process and nobody else owns.
    unsafe {
        let mut message = libc::CMSG_FIRSTHDR(header);
        while !message.is_null() {
            if (*message).cmsg_level == libc::SOL_SOCKET && (*message).cmsg_type == libc::SCM_RIGHTS
            {
                #[allow(
                    clippy::useless_conversion,
                    reason = "the type of cmsg_len differs between the platforms"
                )]
                let length = usize::try_from((*message).cmsg_len).unwrap_or_default();
                let head = usize::try_from(libc::CMSG_LEN(0)).unwrap_or_default();
                let size = usize::try_from(fd_size()).unwrap_or(4);
                let data = libc::CMSG_DATA(message).cast::<i32>();
                for index in 0..length.saturating_sub(head) / size {
                    found.push(Received::from_raw_fd(std::ptr::read_unaligned(
                        data.add(index),
                    )));
                }
            }
            message = libc::CMSG_NXTHDR(header, message);
        }
    }
    found
}

/// A new `TCP` or `Pipe` handle for a descriptor that arrived over the
/// channel, or `null` when the descriptor is neither a stream socket of the
/// network nor one of the system.
///
/// # Errors
///
/// Fails with the error of the script when a handle cannot be built.
#[cfg(unix)]
pub(crate) fn adopt(scope: &mut dyn Scope, received: Received) -> JsResult<Value> {
    use std::os::fd::IntoRawFd as _;
    let Some((class_key, opens_for_good)) = kind_of(&received) else {
        return Ok(scope.null());
    };
    let Some(kept) = scope.host_data_as::<nurt_js::Persistent>(class_key) else {
        return Ok(scope.null());
    };
    let Some(class) = scope.persistent_get(*kept) else {
        return Ok(scope.null());
    };
    let handle = scope.construct(class, &[])?;
    let open = scope.get(handle, PropertyKey::Name("open"))?;
    let fd = if opens_for_good {
        received.into_raw_fd()
    } else {
        std::os::fd::AsRawFd::as_raw_fd(&received)
    };
    let argument = scope.number(f64::from(fd));
    let status = scope.call(open, handle, &[argument])?;
    if scope.as_number(status).unwrap_or(-1.0) != 0.0 {
        return Ok(scope.null());
    }
    Ok(handle)
}

/// A handle cannot be received on Windows.
#[cfg(not(unix))]
pub(crate) fn adopt(_scope: &mut dyn Scope, received: Received) -> JsResult<Value> {
    match received {}
}

/// The key of the class that wraps `received` and whether `open` of that class
/// takes the descriptor over (`TCP`) or duplicates it (`Pipe`).
#[cfg(unix)]
fn kind_of(received: &Received) -> Option<(&'static str, bool)> {
    use std::net::TcpStream;
    use std::os::unix::net::UnixStream;
    let network = received
        .try_clone()
        .ok()
        .map(TcpStream::from)?
        .local_addr()
        .is_ok();
    if network {
        return Some(("tcp.class", true));
    }
    let local = received
        .try_clone()
        .ok()
        .map(UnixStream::from)?
        .local_addr()
        .is_ok();
    local.then_some(("pipe.class", false))
}

#[cfg(all(test, unix))]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
