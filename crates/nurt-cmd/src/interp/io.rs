// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::interp::io
// Responsibility:   Standard handles 0 to 9 of the interpreter as shared readers and writers.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Standard handles 0 to 9 of the interpreter.
//!
//! [`Io`] is the table of the ten handles of `cmd.exe`. A handle is closed,
//! an input (`Box<dyn Read + Send>`) or an output (`Box<dyn Write + Send>`).
//! Handles are shared: a copy of an [`Io`] refers to the same underlying
//! readers and writers, which is how the redirection `2>&1` makes two handles
//! write to one place and how a command gets the handles of its caller.
//!
//! Text is written as UTF-8 and every line ends with `\r\n`, the line
//! terminator of `cmd.exe`. The conversion to the code page of the console is
//! done by the writer that the host puts behind the handle.

use std::fmt;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Number of handles of `cmd.exe`: 0 to 9.
pub const HANDLE_COUNT: usize = 10;

type SharedReader = Arc<Mutex<Box<dyn Read + Send>>>;
type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

/// Locks a mutex and continues after a panic of another holder: a handle that
/// was in use by a panicking thread is still a valid handle.
fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One slot of the handle table.
#[derive(Clone)]
enum Slot {
    Closed,
    Input(SharedReader),
    Output(SharedWriter),
}

impl Slot {
    /// Returns the name of the kind of the handle.
    fn describe(&self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Input(_) => "input",
            Self::Output(_) => "output",
        }
    }
}

/// The table of the handles 0 to 9 of a command.
///
/// # Examples
///
/// ```
/// use nurt_cmd::interp::Io;
///
/// let captured = Io::captured("first\r\nsecond\r\n");
/// captured.io.write_line(1, "out").unwrap();
/// captured.io.write_line(2, "err").unwrap();
/// assert_eq!(captured.io.read_line(0).unwrap().as_deref(), Some("first"));
/// assert_eq!(captured.stdout.text(), "out\r\n");
/// assert_eq!(captured.stderr.text(), "err\r\n");
/// ```
#[derive(Clone)]
pub struct Io {
    slots: [Slot; HANDLE_COUNT],
    native: [bool; HANDLE_COUNT],
}

impl fmt::Debug for Io {
    /// Writes the debug description of the handles.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kinds: Vec<&str> = self.slots.iter().map(Slot::describe).collect();
        formatter
            .debug_struct("Io")
            .field("handles", &kinds)
            .finish()
    }
}

impl Io {
    /// A table in which every handle is closed.
    #[must_use]
    pub fn closed() -> Self {
        Self {
            slots: std::array::from_fn(|_| Slot::Closed),
            native: [false; HANDLE_COUNT],
        }
    }

    /// A table with the standard input (handle 0), the standard output
    /// (handle 1) and the standard error (handle 2) given; the other handles
    /// are closed.
    #[must_use]
    pub fn new(
        input: Box<dyn Read + Send>,
        output: Box<dyn Write + Send>,
        error: Box<dyn Write + Send>,
    ) -> Self {
        let mut io = Self::closed();
        io.set_input(0, input);
        io.set_output(1, output);
        io.set_output(2, error);
        io
    }

    /// A table connected to the standard streams of the process.
    #[must_use]
    pub fn standard() -> Self {
        let mut io = Self::new(
            Box::new(io::stdin()),
            Box::new(io::stdout()),
            Box::new(io::stderr()),
        );
        io.native[0] = true;
        io.native[1] = true;
        io.native[2] = true;
        io
    }

    /// A table whose standard input is `input` and whose standard output and
    /// standard error are collected in memory, for tests and for hosts that
    /// capture the output.
    #[must_use]
    pub fn captured(input: &str) -> Captured {
        let stdout = SharedBuffer::default();
        let stderr = SharedBuffer::default();
        let io = Self::new(
            Box::new(io::Cursor::new(input.as_bytes().to_vec())),
            Box::new(stdout.clone()),
            Box::new(stderr.clone()),
        );
        Captured { io, stdout, stderr }
    }

    /// Connects `handle` (0 to 9) to `reader`. A handle number above 9 is
    /// ignored.
    pub fn set_input(&mut self, handle: u8, reader: Box<dyn Read + Send>) {
        if let Some(slot) = self.slots.get_mut(usize::from(handle)) {
            *slot = Slot::Input(Arc::new(Mutex::new(reader)));
            self.set_native(handle, false);
        }
    }

    /// Records whether `handle` is the standard stream of the process; a
    /// handle number above 9 is ignored.
    fn set_native(&mut self, handle: u8, native: bool) {
        if let Some(flag) = self.native.get_mut(usize::from(handle)) {
            *flag = native;
        }
    }

    /// Connects `handle` (0 to 9) to `writer`. A handle number above 9 is
    /// ignored.
    pub fn set_output(&mut self, handle: u8, writer: Box<dyn Write + Send>) {
        if let Some(slot) = self.slots.get_mut(usize::from(handle)) {
            *slot = Slot::Output(Arc::new(Mutex::new(writer)));
            self.set_native(handle, false);
        }
    }

    /// Closes `handle`.
    pub fn close(&mut self, handle: u8) {
        if let Some(slot) = self.slots.get_mut(usize::from(handle)) {
            *slot = Slot::Closed;
            self.set_native(handle, false);
        }
    }

    /// Makes `target` refer to what `source` refers to now, as `n>&m` does.
    pub fn duplicate(&mut self, target: u8, source: u8) {
        let copy = self.slots.get(usize::from(source)).cloned();
        let native = self
            .native
            .get(usize::from(source))
            .copied()
            .unwrap_or(false);
        if let (Some(slot), Some(copy)) = (self.slots.get_mut(usize::from(target)), copy) {
            *slot = copy;
            self.set_native(target, native);
        }
    }

    /// Makes `target` refer to what the handle `source` of `other` refers to.
    pub fn copy_from(&mut self, target: u8, other: &Io, source: u8) {
        let copy = other.slots.get(usize::from(source)).cloned();
        let native = other
            .native
            .get(usize::from(source))
            .copied()
            .unwrap_or(false);
        if let (Some(slot), Some(copy)) = (self.slots.get_mut(usize::from(target)), copy) {
            *slot = copy;
            self.set_native(target, native);
        }
    }

    /// Whether `handle` is still the standard stream of the process that
    /// [`Io::standard`] connected, so that a program can inherit it and talk to
    /// the console directly.
    #[must_use]
    pub fn is_native(&self, handle: u8) -> bool {
        self.native
            .get(usize::from(handle))
            .copied()
            .unwrap_or(false)
    }

    /// Whether the open handles `first` and `second` refer to the same reader
    /// or writer, as after `2>&1`.
    #[must_use]
    pub fn same_target(&self, first: u8, second: u8) -> bool {
        match (
            self.slots.get(usize::from(first)),
            self.slots.get(usize::from(second)),
        ) {
            (Some(Slot::Output(a)), Some(Slot::Output(b))) => Arc::ptr_eq(a, b),
            (Some(Slot::Input(a)), Some(Slot::Input(b))) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// Whether `handle` is an open output.
    #[must_use]
    pub fn is_output(&self, handle: u8) -> bool {
        matches!(self.slots.get(usize::from(handle)), Some(Slot::Output(_)))
    }

    /// Whether `handle` is an open input.
    #[must_use]
    pub fn is_input(&self, handle: u8) -> bool {
        matches!(self.slots.get(usize::from(handle)), Some(Slot::Input(_)))
    }

    /// Writes `bytes` to the output `handle` and flushes it.
    ///
    /// # Errors
    ///
    /// Returns the error of the writer, or `BrokenPipe` when `handle` is not
    /// an open output.
    pub fn write_bytes(&self, handle: u8, bytes: &[u8]) -> io::Result<()> {
        match self.slots.get(usize::from(handle)) {
            Some(Slot::Output(writer)) => {
                let mut guard = lock(writer);
                guard.write_all(bytes)?;
                guard.flush()
            }
            _ => Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "The handle is invalid.",
            )),
        }
    }

    /// Writes `text` to the output `handle`.
    ///
    /// # Errors
    ///
    /// As [`Io::write_bytes`].
    pub fn write_text(&self, handle: u8, text: &str) -> io::Result<()> {
        self.write_bytes(handle, text.as_bytes())
    }

    /// Writes `text` and the line terminator `\r\n` to the output `handle`.
    ///
    /// # Errors
    ///
    /// As [`Io::write_bytes`].
    pub fn write_line(&self, handle: u8, text: &str) -> io::Result<()> {
        let mut line = String::with_capacity(text.len() + 2);
        line.push_str(text);
        line.push_str("\r\n");
        self.write_bytes(handle, line.as_bytes())
    }

    /// Reads one line from the input `handle` without its line terminator
    /// (`\n` or `\r\n`). Returns `None` at the end of the input.
    ///
    /// # Errors
    ///
    /// Returns the error of the reader, or `BrokenPipe` when `handle` is not
    /// an open input.
    pub fn read_line(&self, handle: u8) -> io::Result<Option<String>> {
        let Some(Slot::Input(reader)) = self.slots.get(usize::from(handle)) else {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "The handle is invalid.",
            ));
        };
        let mut guard = lock(reader);
        let mut bytes: Vec<u8> = Vec::new();
        let mut byte = [0_u8; 1];
        let mut seen = false;
        loop {
            let count = guard.read(&mut byte)?;
            if count == 0 {
                break;
            }
            seen = true;
            if byte[0] == b'\n' {
                break;
            }
            bytes.push(byte[0]);
        }
        if !seen {
            return Ok(None);
        }
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// Reads up to `buffer.len()` bytes from the input `handle`. Returns 0 at
    /// the end of the input.
    ///
    /// # Errors
    ///
    /// Returns the error of the reader, or `BrokenPipe` when `handle` is not
    /// an open input.
    pub fn read_some(&self, handle: u8, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(Slot::Input(reader)) = self.slots.get(usize::from(handle)) else {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "The handle is invalid.",
            ));
        };
        lock(reader).read(buffer)
    }

    /// Reads the input `handle` to its end.
    ///
    /// # Errors
    ///
    /// Returns the error of the reader, or `BrokenPipe` when `handle` is not
    /// an open input.
    pub fn read_all(&self, handle: u8) -> io::Result<Vec<u8>> {
        let Some(Slot::Input(reader)) = self.slots.get(usize::from(handle)) else {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "The handle is invalid.",
            ));
        };
        let mut bytes = Vec::new();
        lock(reader).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

/// A growable buffer that several writers share; used to capture output.
///
/// Clones refer to the same bytes.
#[derive(Clone, Default)]
pub struct SharedBuffer {
    bytes: Arc<Mutex<Vec<u8>>>,
}

impl SharedBuffer {
    /// The bytes written so far.
    #[must_use]
    pub fn contents(&self) -> Vec<u8> {
        lock(&self.bytes).clone()
    }

    /// The bytes written so far, as text; invalid UTF-8 is replaced.
    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&lock(&self.bytes)).into_owned()
    }

    /// Discards the bytes written so far.
    pub fn clear(&self) {
        lock(&self.bytes).clear();
    }
}

impl Write for SharedBuffer {
    /// Appends the buffer to the shared bytes.
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        lock(&self.bytes).extend_from_slice(buffer);
        Ok(buffer.len())
    }

    /// Does nothing, because the bytes are kept in memory.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An [`Io`] whose output is collected in memory, from [`Io::captured`].
pub struct Captured {
    /// The handles: input from the text given, output and error collected.
    pub io: Io,
    /// What was written to handle 1.
    pub stdout: SharedBuffer,
    /// What was written to handle 2.
    pub stderr: SharedBuffer,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
