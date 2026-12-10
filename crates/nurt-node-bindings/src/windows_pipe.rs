// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/windows_pipe.rs
// Responsibility:   Windows named pipes (\\.\pipe\name): server instances, client connection and overlapped duplex reads and writes.
// Dependencies:     windows_sys, std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Windows named pipes.
//!
//! A [`Pipe`] is one end of a named pipe opened for overlapped I/O: a read and
//! a write may be pending on the same handle at once, which a synchronous
//! handle does not allow (the system runs one synchronous request per file
//! object at a time, so a read that waits for the peer would block every
//! write). Each operation uses its own event and waits in slices of
//! [`WAIT_SLICE_MS`], so that [`Pipe::hang_up`] cancels an operation that is
//! pending or about to start.
//!
//! [`create_instance`] creates a server instance, [`Pipe::wait_for_client`]
//! waits for a client on it, and [`connect`] opens the client end.

#![allow(unsafe_code, reason = "named pipes are driven through the Win32 API")]

use std::io;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_OPERATION_ABORTED,
    ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE,
    GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FlushFileBuffers,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// How long an operation waits before it looks at the cancellation flag.
const WAIT_SLICE_MS: u32 = 100;
/// Size of the buffers of a server instance.
const PIPE_BUFFER: u32 = 64 * 1024;
/// How long a client waits for a busy server to free an instance.
const BUSY_WAIT_MS: u32 = 5000;
/// How many times a client retries after a busy server.
const BUSY_RETRIES: u32 = 12;

/// An event that the operation of a pipe waits on.
struct Event(HANDLE);

impl Event {
    /// Creates an unnamed event.
    fn new() -> io::Result<Event> {
        // SAFETY: null attributes and name ask for an unnamed event with default
        // security; the event is manual-reset and starts unsignaled.
        let handle = unsafe { CreateEventW(null(), 1, 0, null()) };
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Event(handle))
        }
    }
}

impl Drop for Event {
    /// Closes the event handle.
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// One end of a named pipe.
pub(crate) struct Pipe {
    handle: HANDLE,
    closed: AtomicBool,
    /// `true` for a server instance, which can disconnect its client.
    server: bool,
}

// SAFETY: a pipe handle may be used from any thread; the operations take `&self`
// and keep their state (events, OVERLAPPED) on their own stack.
unsafe impl Send for Pipe {}
// SAFETY: see above; concurrent operations use separate OVERLAPPED structures.
unsafe impl Sync for Pipe {}

impl Drop for Pipe {
    /// Closes the pipe handle.
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed once.
        unsafe { CloseHandle(self.handle) };
    }
}

/// Converts the name into a null-terminated wide string.
fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Converts the error code into an input and output error.
fn os_error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

/// Creates a server instance of the pipe `name`. The first instance of a name
/// fails with `AddrInUse` when another process owns the name.
pub(crate) fn create_instance(name: &str, first: bool) -> io::Result<Pipe> {
    let wide = wide(name);
    let mut open_mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: the name is a NUL-terminated wide string that outlives the call; null
    // security attributes select the default security.
    let handle = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            PIPE_BUFFER,
            PIPE_BUFFER,
            0,
            null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        // SAFETY: GetLastError reads the error of the calling thread.
        let code = unsafe { GetLastError() };
        // The name of a first instance is taken when the system denies access.
        return Err(if first && code == 5 {
            io::Error::from(io::ErrorKind::AddrInUse)
        } else {
            os_error(code)
        });
    }
    Ok(Pipe {
        handle,
        closed: AtomicBool::new(false),
        server: true,
    })
}

/// Opens the client end of the pipe `name`; a busy server is waited for.
pub(crate) fn connect(name: &str) -> io::Result<Pipe> {
    let wide = wide(name);
    for _ in 0..BUSY_RETRIES {
        // SAFETY: the name is a NUL-terminated wide string that outlives the call; null
        // security attributes and template select the defaults.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            return Ok(Pipe {
                handle,
                closed: AtomicBool::new(false),
                server: false,
            });
        }
        // SAFETY: GetLastError reads the error of the calling thread.
        let code = unsafe { GetLastError() };
        if code != ERROR_PIPE_BUSY {
            return Err(os_error(code));
        }
        // SAFETY: the name is a NUL-terminated wide string that outlives the call.
        unsafe { WaitNamedPipeW(wide.as_ptr(), BUSY_WAIT_MS) };
    }
    Err(os_error(ERROR_PIPE_BUSY))
}

impl Pipe {
    /// Waits until a client connects to this server instance. `Ok(false)` when
    /// `stop` became true first.
    pub(crate) fn wait_for_client(&self, stop: &AtomicBool) -> io::Result<bool> {
        let event = Event::new()?;
        // SAFETY: an all-zero OVERLAPPED is a valid initial value.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event.0;
        // SAFETY: the handle is open and the OVERLAPPED outlives the operation, which
        // this function waits for before it returns.
        let started = unsafe { ConnectNamedPipe(self.handle, &mut overlapped) };
        if started != 0 {
            return Ok(true);
        }
        // SAFETY: GetLastError reads the error of the calling thread.
        match unsafe { GetLastError() } {
            ERROR_PIPE_CONNECTED => Ok(true),
            ERROR_IO_PENDING => loop {
                // SAFETY: the event handle is open.
                if unsafe { WaitForSingleObject(event.0, WAIT_SLICE_MS) } == WAIT_OBJECT_0 {
                    return self.finish(&overlapped).map(|_| true);
                }
                if stop.load(Ordering::Relaxed) {
                    // SAFETY: the OVERLAPPED identifies the pending operation to cancel.
                    unsafe { CancelIoEx(self.handle, &overlapped) };
                    let _ = self.finish(&overlapped);
                    return Ok(false);
                }
            },
            code => Err(os_error(code)),
        }
    }

    /// Waits for the completion of the operation of `overlapped` and returns the
    /// number of bytes it transferred.
    fn finish(&self, overlapped: &OVERLAPPED) -> io::Result<usize> {
        let mut transferred = 0_u32;
        // SAFETY: the OVERLAPPED belongs to an operation on this handle; waiting is
        // allowed because the operation completes or was canceled.
        let done = unsafe { GetOverlappedResult(self.handle, overlapped, &mut transferred, 1) };
        if done == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(transferred as usize)
        }
    }

    /// Runs one overlapped operation to completion.
    fn run(&self, start: impl FnOnce(*mut OVERLAPPED) -> i32) -> io::Result<usize> {
        let event = Event::new()?;
        // SAFETY: an all-zero OVERLAPPED is a valid initial value.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event.0;
        if start(&mut overlapped) == 0 {
            // SAFETY: GetLastError reads the error of the calling thread.
            let code = unsafe { GetLastError() };
            if code != ERROR_IO_PENDING {
                return Err(os_error(code));
            }
        }
        loop {
            // SAFETY: the event handle is open.
            if unsafe { WaitForSingleObject(event.0, WAIT_SLICE_MS) } == WAIT_OBJECT_0 {
                break;
            }
            if self.closed.load(Ordering::Relaxed) {
                // SAFETY: the OVERLAPPED identifies the pending operation to cancel.
                unsafe { CancelIoEx(self.handle, &overlapped) };
                break;
            }
        }
        self.finish(&overlapped)
    }

    /// Reads into `buffer`; the end of the stream (the peer closed the pipe, or
    /// this end was hung up) reads zero bytes.
    pub(crate) fn read(&self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.closed.load(Ordering::Relaxed) {
            return Ok(0);
        }
        let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let pointer = buffer.as_mut_ptr();
        // SAFETY: the buffer outlives the operation, which `run` waits for.
        let result = self.run(|overlapped| unsafe {
            ReadFile(self.handle, pointer.cast(), length, null_mut(), overlapped)
        });
        match result {
            Err(error)
                if matches!(
                    error.raw_os_error().map(|code| code as u32),
                    Some(
                        ERROR_BROKEN_PIPE
                            | ERROR_PIPE_NOT_CONNECTED
                            | ERROR_OPERATION_ABORTED
                            | ERROR_NO_DATA
                    )
                ) =>
            {
                Ok(0)
            }
            other => other,
        }
    }

    /// Writes all of `data`.
    pub(crate) fn write_all(&self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
            let pointer = data.as_ptr();
            // SAFETY: the data outlives the operation, which `run` waits for.
            let written = self.run(|overlapped| unsafe {
                WriteFile(self.handle, pointer.cast(), length, null_mut(), overlapped)
            })?;
            if written == 0 {
                return Err(io::Error::from(io::ErrorKind::WriteZero));
            }
            data = data.get(written..).unwrap_or_default();
        }
        Ok(())
    }

    /// Ends the writing side: waits until the peer has read everything that was
    /// written, then a server instance disconnects its client, which reads the
    /// end of the stream. A named pipe has no half-close, so the client end only
    /// flushes; its peer sees the end of the stream when the client closes.
    pub(crate) fn shutdown(&self) {
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        // SAFETY: the handle is open while this value lives.
        unsafe { FlushFileBuffers(self.handle) };
        if self.server {
            // SAFETY: the handle is a server instance, the only kind that this call accepts.
            unsafe { DisconnectNamedPipe(self.handle) };
        }
    }

    /// Cancels the operations that are pending or about to start; the peer sees
    /// the end of the stream when the last reference to this end is dropped.
    pub(crate) fn hang_up(&self) {
        self.closed.store(true, Ordering::Relaxed);
        // SAFETY: a null OVERLAPPED cancels every pending operation on the handle.
        unsafe { CancelIoEx(self.handle, null()) };
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
