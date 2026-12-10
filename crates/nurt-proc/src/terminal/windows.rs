// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::windows
// Responsibility:   ConPTY pseudoconsoles of Windows and the pump between them and the console of the user.
// Dependencies:     attachment, modes, nurt_contracts, windows_sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! ConPTY pseudoconsoles of Windows and the pump between them and the console
//! of the user.
//!
//! A [`PseudoConsole`] is created with `CreatePseudoConsole` over two pipes and
//! given to the program through the process attribute
//! `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`. The program sees a console of its
//! own: `isatty` holds, the keys written to the input pipe are delivered as
//! console input and `Ctrl-C` becomes a console control event of the program.
//!
//! Windows has no job control signals, so the console supplies them. While a
//! program on the console of the user runs in the foreground with job control,
//! the key `Ctrl-Z` is not passed to it: the console suspends every process of
//! the job object (`NtSuspendProcess`), returns the terminal to the session
//! and keeps the program as a stopped job. `fg` resumes the processes and
//! gives the terminal back, `bg` resumes them without it. A program that reads
//! `Ctrl-Z` as the end of its input is given the end of input with the
//! parameter `stdin` or through a captured terminal, where the key is not
//! intercepted.

use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::ManuallyDrop;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nurt_contracts::stage::OutputStream;
use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Console::{
    CONSOLE_MODE, CONSOLE_SCREEN_BUFFER_INFO, COORD, ClosePseudoConsole, CreatePseudoConsole,
    ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT, ENABLE_PROCESSED_OUTPUT,
    ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleCP,
    GetConsoleMode, GetConsoleOutputCP, GetConsoleScreenBufferInfo, GetStdHandle, HPCON,
    INPUT_RECORD, PeekConsoleInputW, ReadConsoleInputW, ResizePseudoConsole, STD_INPUT_HANDLE,
    STD_OUTPUT_HANDLE, SetConsoleCP, SetConsoleMode, SetConsoleOutputCP,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::WaitForSingleObject;

use super::modes::ModeTracker;
use super::{PumpParts, TerminalSize};

/// Time between two looks at the size of the window and the state of the
/// program when no key arrives.
const TICK_MILLISECONDS: u32 = 50;
/// Size of the buffer of one read.
const BUFFER: usize = 16 * 1024;
/// Code page of UTF-8.
const UTF8_CODE_PAGE: u32 = 65_001;
/// Type of the console input record of a key.
const KEY_EVENT_RECORD: u16 = 1;
/// The key `Ctrl-Z`.
const CTRL_Z: u8 = 0x1a;
/// Characters that end the input of a program on a captured console: the
/// end-of-file key and a line end.
const END_OF_INPUT: &[u8] = b"\x1a\r\n";
/// Virtual key codes that produce a sequence although they have no
/// character: page keys, arrows, insert, delete and function keys.
const SEQUENCE_KEYS: [std::ops::RangeInclusive<u16>; 3] = [0x21..=0x28, 0x2d..=0x2e, 0x70..=0x87];
/// Time without new output after which the screen of an ended program counts
/// as complete.
const SETTLE_QUIET: Duration = Duration::from_millis(200);
/// Longest wait for the screen of an ended program.
const SETTLE_LIMIT: Duration = Duration::from_secs(2);
/// Time between two looks at the output while the screen settles.
const SETTLE_TICK: Duration = Duration::from_millis(25);

/// Pseudoconsole of a program.
pub(crate) struct PseudoConsole {
    handle: Mutex<Option<HPCON>>,
    /// Number of bytes read from the screen so far; shared with the reader
    /// of the screen, which must not hold the pseudoconsole itself, because
    /// the last holder closes it and the reader ends only when it is closed.
    received: Arc<AtomicU64>,
}

// SAFETY: the handle of a pseudoconsole is an opaque identifier that the
// system accepts from any thread; every use is serialised by the mutex.
unsafe impl Send for PseudoConsole {}
// SAFETY: as above.
unsafe impl Sync for PseudoConsole {}

impl PseudoConsole {
    /// Handle for the process attribute, while the pseudoconsole is open.
    pub(crate) fn raw(&self) -> Option<HPCON> {
        *self.handle.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets the size the program sees.
    pub(crate) fn resize(&self, size: TerminalSize) {
        let guard = self.handle.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(handle) = *guard {
            // SAFETY: the handle is open while it is in the mutex.
            unsafe { ResizePseudoConsole(handle, coordinates(size)) };
        }
    }

    /// Waits until the screen of an ended program has reached the reader.
    ///
    /// The console host draws the screen into the output pipe on its own
    /// schedule, so the last lines of a short program may still be on their
    /// way when the program ends; closing the pseudoconsole at that moment
    /// drops them. The wait ends when no output has arrived for
    /// `SETTLE_QUIET`, and after `SETTLE_LIMIT` at the latest.
    pub(crate) fn settle(&self) {
        if self.raw().is_none() {
            return;
        }
        let start = Instant::now();
        let mut seen = self.received.load(Ordering::Acquire);
        let mut quiet_since = start;
        while start.elapsed() < SETTLE_LIMIT {
            std::thread::sleep(SETTLE_TICK);
            let now = self.received.load(Ordering::Acquire);
            if now == seen {
                if quiet_since.elapsed() >= SETTLE_QUIET {
                    return;
                }
            } else {
                seen = now;
                quiet_since = Instant::now();
            }
        }
    }

    /// Closes the pseudoconsole; the output of the program ends once the
    /// system has delivered what is left. Closing twice does nothing.
    pub(crate) fn close(&self) {
        let taken = self
            .handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(handle) = taken {
            // SAFETY: the handle was open and was taken out of the mutex, so
            // no other call can use it any more.
            unsafe { ClosePseudoConsole(handle) };
        }
    }
}

impl Drop for PseudoConsole {
    /// Closes the pseudoconsole when it is dropped.
    fn drop(&mut self) {
        self.close();
    }
}

/// Converts the terminal size to console coordinates.
fn coordinates(size: TerminalSize) -> COORD {
    COORD {
        X: i16::try_from(size.columns).unwrap_or(i16::MAX),
        Y: i16::try_from(size.rows).unwrap_or(i16::MAX),
    }
}

/// Pipe whose ends nothing inherits.
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let mut read: HANDLE = ptr::null_mut();
    let mut write: HANDLE = ptr::null_mut();
    // SAFETY: the output locations are valid; without security attributes
    // neither handle is inheritable.
    if unsafe { CreatePipe(&raw mut read, &raw mut write, ptr::null(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `CreatePipe` returned two open handles owned by the caller.
    Ok(unsafe {
        (
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        )
    })
}

/// Pseudoconsole with the two pipes of this process: the end that writes the
/// keys and the end that reads the screen.
pub(crate) struct Console {
    /// The pseudoconsole; the tree of the program closes it when the program
    /// ends.
    pub(crate) pseudo: Arc<PseudoConsole>,
    input: Option<OwnedHandle>,
    output: Option<OwnedHandle>,
}

impl Console {
    /// Opens a pseudoconsole of `size`.
    ///
    /// # Errors
    ///
    /// Fails when the system has no pseudoconsole to give (before Windows 10
    /// version 1809) or cannot create the pipes.
    pub(crate) fn open(size: TerminalSize) -> io::Result<Self> {
        let (input_read, input_write) = pipe()?;
        let (output_read, output_write) = pipe()?;
        // SAFETY: `HPCON` is a plain handle; zero is its empty value.
        let mut handle: HPCON = unsafe { std::mem::zeroed() };
        // SAFETY: both pipe ends are open for the call and the output
        // location is valid; the system duplicates the ends it keeps.
        let status = unsafe {
            CreatePseudoConsole(
                coordinates(size),
                input_read.as_raw_handle(),
                output_write.as_raw_handle(),
                0,
                &raw mut handle,
            )
        };
        if status < 0 {
            return Err(io::Error::other(format!(
                "CreatePseudoConsole failed with {status:#x}"
            )));
        }
        // The system holds its own copies of the ends it uses.
        drop((input_read, output_write));
        Ok(Self {
            pseudo: Arc::new(PseudoConsole {
                handle: Mutex::new(Some(handle)),
                received: Arc::new(AtomicU64::new(0)),
            }),
            input: Some(input_write),
            output: Some(output_read),
        })
    }

    /// Writer of the input of a captured program; dropping it ends the input.
    pub(crate) fn captured_input(&mut self) -> io::Result<ConsoleInput> {
        let handle = self
            .input
            .take()
            .ok_or_else(|| io::Error::other("the input is taken"))?;
        Ok(ConsoleInput {
            file: File::from(handle),
            line_open: false,
        })
    }

    /// Reader of the screen of the program.
    pub(crate) fn screen(&mut self) -> io::Result<Screen> {
        self.output
            .take()
            .map(|handle| Screen {
                file: File::from(handle),
                received: Arc::clone(&self.pseudo.received),
            })
            .ok_or_else(|| io::Error::other("the output is taken"))
    }
}

/// Reader of the screen of a program; it counts the bytes it reads so that
/// [`PseudoConsole::settle`] sees when the screen has gone quiet.
pub(crate) struct Screen {
    file: File,
    received: Arc<AtomicU64>,
}

impl Read for Screen {
    /// Reads bytes from the pseudoconsole into the buffer.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.file.read(buffer)?;
        self.received
            .fetch_add(u64::try_from(count).unwrap_or(u64::MAX), Ordering::AcqRel);
        Ok(count)
    }
}

/// Input of a program on a captured console. Dropping it sends the end of the
/// input.
pub(crate) struct ConsoleInput {
    file: File,
    line_open: bool,
}

impl Write for ConsoleInput {
    /// Writes the buffer to the pseudoconsole.
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let written = self.file.write(buffer)?;
        if let Some(last) = buffer.get(..written).and_then(<[u8]>::last) {
            self.line_open = *last != b'\n';
        }
        Ok(written)
    }

    /// Flushes the pseudoconsole.
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Drop for ConsoleInput {
    /// Sends the end of input mark when the writer is dropped.
    fn drop(&mut self) {
        let end = if self.line_open {
            END_OF_INPUT
        } else {
            END_OF_INPUT.get(..1).unwrap_or_default()
        };
        // A program that has gone no longer reads; the failure is of no use.
        self.file.write_all(end).ok();
    }
}

/// Returns the standard handle of the console.
fn std_handle(which: u32) -> HANDLE {
    // SAFETY: `GetStdHandle` only reads the standard handle of the process.
    unsafe { GetStdHandle(which) }
}

/// Size of the window of the console of the user, `None` when the output is
/// not a console.
pub(crate) fn window_size() -> Option<TerminalSize> {
    // SAFETY: `CONSOLE_SCREEN_BUFFER_INFO` is a plain structure; zero is its
    // empty value.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: `info` is a valid, writable structure.
    if unsafe { GetConsoleScreenBufferInfo(std_handle(STD_OUTPUT_HANDLE), &raw mut info) } == 0 {
        return None;
    }
    let columns = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
    let rows = i32::from(info.srWindow.Bottom) - i32::from(info.srWindow.Top) + 1;
    Some(TerminalSize {
        rows: u16::try_from(rows).ok().filter(|rows| *rows > 0)?,
        columns: u16::try_from(columns).ok().filter(|columns| *columns > 0)?,
    })
}

/// The console of the user in raw mode with virtual terminal sequences and
/// UTF-8; the previous state returns when the value is dropped.
struct RawConsole {
    input: HANDLE,
    output: HANDLE,
    input_mode: CONSOLE_MODE,
    output_mode: CONSOLE_MODE,
    input_code_page: u32,
    output_code_page: u32,
}

impl RawConsole {
    /// Switches the console to the raw mode and remembers the previous state.
    fn enter() -> io::Result<Self> {
        let input = std_handle(STD_INPUT_HANDLE);
        let output = std_handle(STD_OUTPUT_HANDLE);
        let mut input_mode: CONSOLE_MODE = 0;
        let mut output_mode: CONSOLE_MODE = 0;
        // SAFETY: the output locations are valid.
        let known = unsafe {
            GetConsoleMode(input, &raw mut input_mode) != 0
                && GetConsoleMode(output, &raw mut output_mode) != 0
        };
        if !known {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: plain calls that read the code pages of the console.
        let (input_code_page, output_code_page) = unsafe { (GetConsoleCP(), GetConsoleOutputCP()) };
        let raw_input = (input_mode
            & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT))
            | ENABLE_VIRTUAL_TERMINAL_INPUT;
        let raw_output = output_mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
        // SAFETY: plain calls on the standard handles of the console.
        let changed = unsafe {
            SetConsoleMode(input, raw_input) != 0 && SetConsoleMode(output, raw_output) != 0
        };
        if !changed {
            let error = io::Error::last_os_error();
            // SAFETY: restores the modes read above.
            unsafe {
                SetConsoleMode(input, input_mode);
                SetConsoleMode(output, output_mode);
            }
            return Err(error);
        }
        // SAFETY: plain calls that set the code pages of the console.
        unsafe {
            SetConsoleCP(UTF8_CODE_PAGE);
            SetConsoleOutputCP(UTF8_CODE_PAGE);
        }
        Ok(Self {
            input,
            output,
            input_mode,
            output_mode,
            input_code_page,
            output_code_page,
        })
    }
}

impl Drop for RawConsole {
    /// Restores the console state when the guard is dropped.
    fn drop(&mut self) {
        // SAFETY: restores the state read by `enter`; a console that has gone
        // makes the calls fail, and there is nothing left to restore then.
        unsafe {
            SetConsoleMode(self.input, self.input_mode);
            SetConsoleMode(self.output, self.output_mode);
            SetConsoleCP(self.input_code_page);
            SetConsoleOutputCP(self.output_code_page);
        }
    }
}

/// Whether a read of the input of the console returns at once. Events that
/// carry no characters (focus, mouse, window size, key releases, modifier
/// keys) are discarded, because a read would wait for the next key after
/// them.
fn input_ready(input: HANDLE, wait: u32) -> bool {
    let mut timeout = wait;
    loop {
        // SAFETY: plain wait on the input handle of the console.
        if unsafe { WaitForSingleObject(input, timeout) } != WAIT_OBJECT_0 {
            return false;
        }
        timeout = 0;
        // SAFETY: `INPUT_RECORD` is a plain structure; zero is its empty value.
        let mut record: INPUT_RECORD = unsafe { std::mem::zeroed() };
        let mut count: u32 = 0;
        // SAFETY: one writable record and a valid count location.
        if unsafe { PeekConsoleInputW(input, &raw mut record, 1, &raw mut count) } == 0
            || count == 0
        {
            return false;
        }
        if record.EventType == KEY_EVENT_RECORD {
            // SAFETY: the event type says that the key event member is set.
            let key = unsafe { record.Event.KeyEvent };
            // SAFETY: the character member is a plain integer in every case.
            let character = unsafe { key.uChar.UnicodeChar };
            let sequence = SEQUENCE_KEYS
                .iter()
                .any(|keys| keys.contains(&key.wVirtualKeyCode));
            if key.bKeyDown != 0 && (character != 0 || sequence) {
                return true;
            }
        }
        // SAFETY: consumes the record that was looked at above.
        if unsafe { ReadConsoleInputW(input, &raw mut record, 1, &raw mut count) } == 0 {
            return false;
        }
    }
}

/// Writes all of `data` to the console of the user.
fn show(output: &mut ManuallyDrop<File>, data: &[u8]) {
    // A console that no longer accepts output must not stop the program from
    // running to its end.
    output.write_all(data).ok();
}

/// Moves bytes between the pseudoconsole of an attached program and the
/// console of the user until the program has gone. The tree of the program
/// closes the pseudoconsole when its main process ends, which ends the screen
/// and with it this function.
pub(crate) fn run(parts: PumpParts) {
    let PumpParts {
        mut device,
        attachment,
        sink,
        input,
        leader: _,
        stopped: _,
        exited: _,
    } = parts;
    let pseudo = Arc::clone(&device.pseudo);
    let writer = device.captured_input();
    let screen = device.screen();
    let (Ok(mut keys), Ok(screen)) = (writer, screen) else {
        pseudo.close();
        attachment.mark_ended();
        sink.finish(OutputStream::Stdout).ok();
        return;
    };
    keys.write_all(&input).ok();
    let modes = Arc::new(Mutex::new(ModeTracker::default()));
    let finished = Arc::new(AtomicBool::new(false));
    let reader = {
        let attachment = Arc::clone(&attachment);
        let sink = Arc::clone(&sink);
        let modes = Arc::clone(&modes);
        let finished = Arc::clone(&finished);
        std::thread::Builder::new()
            .name("nurt-proc-console".to_owned())
            .spawn(move || {
                copy_screen(screen, &attachment, sink.as_ref(), &modes);
                finished.store(true, Ordering::Release);
            })
    };
    if reader.is_err() {
        pseudo.close();
        attachment.mark_ended();
        sink.finish(OutputStream::Stdout).ok();
        return;
    }
    // SAFETY: the standard handles stay open for the life of the process and
    // `ManuallyDrop` keeps these files from closing them.
    let mut console_input =
        ManuallyDrop::new(unsafe { File::from_raw_handle(std_handle(STD_INPUT_HANDLE)) });
    // SAFETY: as above.
    let mut console_output =
        ManuallyDrop::new(unsafe { File::from_raw_handle(std_handle(STD_OUTPUT_HANDLE)) });
    let mut raw: Option<RawConsole> = None;
    let mut shown = false;
    let mut sent_size: Option<TerminalSize> = None;
    let mut buffer = vec![0u8; BUFFER];
    while !finished.load(Ordering::Acquire) {
        let foreground = attachment.is_foreground();
        if foreground && !shown {
            raw = RawConsole::enter().ok();
            sent_size = None;
            let back = lock(&modes).reclaim();
            if !back.is_empty() {
                show(&mut console_output, &back);
            }
            shown = true;
        } else if !foreground && shown {
            drop(raw.take());
            let mut out = lock(&modes).release();
            out.extend_from_slice(b"\x1b[0m\r\n");
            show(&mut console_output, &out);
            shown = false;
        }
        if !foreground {
            std::thread::sleep(Duration::from_millis(u64::from(TICK_MILLISECONDS)));
            continue;
        }
        if let Some(size) = window_size()
            && sent_size != Some(size)
        {
            pseudo.resize(size);
            sent_size = Some(size);
        }
        if raw.is_some() && input_ready(std_handle(STD_INPUT_HANDLE), TICK_MILLISECONDS) {
            match console_input.read(&mut buffer) {
                Ok(count) if count > 0 => {
                    forward(
                        buffer.get(..count).unwrap_or_default(),
                        &mut keys,
                        &attachment,
                    );
                }
                _ => {}
            }
        } else if raw.is_none() {
            std::thread::sleep(Duration::from_millis(u64::from(TICK_MILLISECONDS)));
        }
    }
    drop(raw.take());
    if shown {
        let undo = lock(&modes).release();
        if !undo.is_empty() {
            show(&mut console_output, &undo);
        }
    }
    drop(keys);
    pseudo.close();
    attachment.mark_ended();
    sink.finish(OutputStream::Stdout).ok();
}

/// Locks the mode tracker.
fn lock(modes: &Mutex<ModeTracker>) -> std::sync::MutexGuard<'_, ModeTracker> {
    modes.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Passes the keys of the user to the program. `Ctrl-Z` stops the program
/// instead when the session has job control; the keys after it are dropped.
fn forward(keys: &[u8], input: &mut ConsoleInput, attachment: &super::Attachment) {
    if let Some(position) = keys.iter().position(|key| *key == CTRL_Z) {
        input
            .write_all(keys.get(..position).unwrap_or_default())
            .ok();
        if attachment.stop_from_keyboard() {
            return;
        }
        input
            .write_all(keys.get(position..).unwrap_or_default())
            .ok();
        return;
    }
    input.write_all(keys).ok();
}

/// Reads the screen of the program until the pseudoconsole is closed and
/// shows it, or keeps it in the output store while the program has no
/// terminal.
fn copy_screen(
    mut screen: Screen,
    attachment: &super::Attachment,
    sink: &dyn crate::iface::OutputSink,
    modes: &Mutex<ModeTracker>,
) {
    let mut console_output = {
        // SAFETY: the standard handle stays open for the life of the process
        // and `ManuallyDrop` keeps this file from closing it.
        ManuallyDrop::new(unsafe { File::from_raw_handle(std_handle(STD_OUTPUT_HANDLE)) })
    };
    let mut buffer = vec![0u8; BUFFER];
    loop {
        match screen.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                let data = buffer.get(..count).unwrap_or_default();
                lock(modes).feed(data);
                if attachment.is_foreground() {
                    show(&mut console_output, data);
                } else {
                    sink.write(OutputStream::Stdout, data).ok();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
