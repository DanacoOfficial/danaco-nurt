// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::unix
// Responsibility:   Pseudoterminals of Linux and macOS and the pump between them and the terminal of the user.
// Dependencies:     attachment, libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pseudoterminals of Linux and macOS and the pump between them and the
//! terminal of the user.
//!
//! [`Pty`] opens a pair with `posix_openpt`, `grantpt` and `unlockpt`, so no
//! library beyond the C library is needed. The slave side becomes the
//! standard streams of the program, which starts a session of its own and
//! takes the slave as its controlling terminal (`TIOCSCTTY` in
//! `os::unix`). [`Pump`] moves bytes between the master side and the terminal
//! of the user while the program is in the foreground, and between the master
//! side and the output store while it is not.

use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::process::Stdio;
use std::sync::Arc;

use libc::c_int;
use nurt_contracts::stage::OutputStream;

use super::TerminalSize;
use super::attachment::Attachment;
use super::modes::ModeTracker;
use crate::iface::OutputSink;

mod wake;

pub(crate) use wake::wake_all;

/// Longest sleep of a pump that shows its program on the terminal of the
/// user. A change of state of the program, of the job or of the keyboard
/// wakes the pump at once through a descriptor of `poll`; the timer is for the
/// size of the window, which the pump reads from the terminal of the user
/// instead of waiting for `SIGWINCH` (a host may handle that signal itself, and
/// the terminal of the tests never raises it), and for a wake-up that was lost.
const FOREGROUND_TICK_MILLISECONDS: c_int = 250;
/// Longest sleep of a pump whose program has no terminal. Nothing needs a look
/// here but a lost wake-up, so the timer is only a safety net.
const BACKGROUND_TICK_MILLISECONDS: c_int = 1000;
/// Longest wait for a descriptor that is full while data is written to it.
const WRITE_WAIT_MILLISECONDS: c_int = 250;
/// Size of the buffer of one read.
const BUFFER: usize = 16 * 1024;
/// End-of-file character of a terminal that does not report its own.
const DEFAULT_EOF: u8 = 0x04;
/// Longest name of a pseudoterminal device.
const NAME_BUFFER: usize = 256;

/// The last operating system error.
fn last_error() -> io::Error {
    io::Error::last_os_error()
}

/// Marks `fd` close-on-exec.
fn set_cloexec(fd: RawFd) -> io::Result<()> {
    // SAFETY: `fcntl` with `F_GETFD` and `F_SETFD` only reads and sets the
    // flags of a descriptor of this process.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFD);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) < 0 {
            return Err(last_error());
        }
    }
    Ok(())
}

/// Switches `fd` between blocking and non-blocking reads and writes.
fn set_nonblocking(fd: RawFd, enabled: bool) -> io::Result<()> {
    // SAFETY: `fcntl` with `F_GETFL` and `F_SETFL` only reads and sets the
    // status flags of a descriptor of this process.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 {
            return Err(last_error());
        }
        let wanted = if enabled {
            flags | libc::O_NONBLOCK
        } else {
            flags & !libc::O_NONBLOCK
        };
        if libc::fcntl(fd, libc::F_SETFL, wanted) < 0 {
            return Err(last_error());
        }
    }
    Ok(())
}

/// Reads the attributes of the terminal `fd`.
fn get_attributes(fd: RawFd) -> io::Result<libc::termios> {
    let mut attributes = MaybeUninit::<libc::termios>::zeroed();
    // SAFETY: `attributes` is a valid, writable `termios`.
    if unsafe { libc::tcgetattr(fd, attributes.as_mut_ptr()) } != 0 {
        return Err(last_error());
    }
    // SAFETY: `tcgetattr` succeeded and filled the structure.
    Ok(unsafe { attributes.assume_init() })
}

/// Applies `attributes` to the terminal `fd` at once.
fn set_attributes(fd: RawFd, attributes: &libc::termios) -> io::Result<()> {
    // SAFETY: `attributes` is a valid `termios` that lives for the call.
    if unsafe { libc::tcsetattr(fd, libc::TCSANOW, attributes) } != 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Size of the terminal `fd`, `None` when `fd` is not a terminal or reports
/// no size.
pub(crate) fn window_size(fd: RawFd) -> Option<TerminalSize> {
    let mut size = MaybeUninit::<libc::winsize>::zeroed();
    // SAFETY: `size` is a valid, writable `winsize`.
    if unsafe { libc::ioctl(fd, libc::TIOCGWINSZ as _, size.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: the `ioctl` succeeded and filled the structure.
    let size = unsafe { size.assume_init() };
    (size.ws_row > 0 && size.ws_col > 0).then_some(TerminalSize {
        rows: size.ws_row,
        columns: size.ws_col,
    })
}

/// Name of the slave device of the master `fd`.
fn slave_name(fd: RawFd) -> io::Result<CString> {
    #[cfg(target_os = "linux")]
    {
        let mut buffer = [0 as libc::c_char; NAME_BUFFER];
        // SAFETY: `buffer` is writable for `NAME_BUFFER` characters and the
        // call terminates the name with NUL when it fits.
        let status = unsafe { libc::ptsname_r(fd, buffer.as_mut_ptr(), buffer.len()) };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        // SAFETY: the name was written and terminated within the buffer.
        Ok(unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }.to_owned())
    }
    #[cfg(not(target_os = "linux"))]
    {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: `ptsname` returns a pointer to a static buffer; the lock
        // serialises the callers of this function and the name is copied
        // before the lock is released.
        let name = unsafe { libc::ptsname(fd) };
        if name.is_null() {
            return Err(last_error());
        }
        // SAFETY: the pointer is not null and names a NUL-terminated string.
        let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_owned();
        if name.as_bytes().len() >= NAME_BUFFER {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "name too long"));
        }
        Ok(name)
    }
}

/// A pseudoterminal: the master side of the console and the slave side of
/// the program.
pub(crate) struct Pty {
    master: OwnedFd,
    slave: Option<OwnedFd>,
}

impl Pty {
    /// Opens a pseudoterminal of `size`.
    ///
    /// # Errors
    ///
    /// Fails when the system has no pseudoterminal to give or the slave side
    /// cannot be opened.
    pub(crate) fn open(size: TerminalSize) -> io::Result<Self> {
        // SAFETY: `posix_openpt` only allocates a descriptor.
        let raw = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY) };
        if raw < 0 {
            return Err(last_error());
        }
        // SAFETY: `raw` is a new descriptor that nothing else owns.
        let master = unsafe { OwnedFd::from_raw_fd(raw) };
        set_cloexec(raw)?;
        // SAFETY: both calls take the descriptor of the master and nothing
        // else.
        if unsafe { libc::grantpt(raw) } != 0 || unsafe { libc::unlockpt(raw) } != 0 {
            return Err(last_error());
        }
        let name = slave_name(raw)?;
        // SAFETY: `name` is a NUL-terminated path that lives for the call.
        let opened = unsafe { libc::open(name.as_ptr(), libc::O_RDWR | libc::O_NOCTTY) };
        if opened < 0 {
            return Err(last_error());
        }
        // SAFETY: `opened` is a new descriptor that nothing else owns.
        let slave = unsafe { OwnedFd::from_raw_fd(opened) };
        set_cloexec(opened)?;
        let pty = Self {
            master,
            slave: Some(slave),
        };
        pty.set_size(size)?;
        Ok(pty)
    }

    /// Descriptor of the master side.
    pub(crate) fn master_fd(&self) -> RawFd {
        self.master.as_raw_fd()
    }

    /// Descriptor of the slave side while the console still holds it.
    fn slave_fd(&self) -> io::Result<RawFd> {
        self.slave
            .as_ref()
            .map(AsRawFd::as_raw_fd)
            .ok_or_else(|| io::Error::other("the slave side is closed"))
    }

    /// Standard input, output and error of the program: three duplicates of
    /// the slave side.
    pub(crate) fn slave_stdio(&self) -> io::Result<(Stdio, Stdio, Stdio)> {
        let slave = self
            .slave
            .as_ref()
            .ok_or_else(|| io::Error::other("the slave side is closed"))?;
        Ok((
            Stdio::from(slave.try_clone()?),
            Stdio::from(slave.try_clone()?),
            Stdio::from(slave.try_clone()?),
        ))
    }

    /// Closes the slave side of the console; the end of the output is seen
    /// when the program and its children have closed theirs.
    pub(crate) fn close_slave(&mut self) {
        self.slave = None;
    }

    /// Sets the size the program sees; the kernel sends `SIGWINCH` to the
    /// foreground process group of the terminal when it changes.
    pub(crate) fn set_size(&self, size: TerminalSize) -> io::Result<()> {
        let window = libc::winsize {
            ws_row: size.rows,
            ws_col: size.columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: `window` is a valid `winsize` that lives for the call.
        if unsafe { libc::ioctl(self.master_fd(), libc::TIOCSWINSZ as _, &raw const window) } != 0 {
            return Err(last_error());
        }
        Ok(())
    }

    /// Prepares the terminal of a captured run: no echo of the input and no
    /// translation of line ends, so the output is the text the program wrote.
    pub(crate) fn configure_capture(&self) -> io::Result<()> {
        let fd = self.slave_fd()?;
        let mut attributes = get_attributes(fd)?;
        attributes.c_lflag &= !(libc::ECHO | libc::ECHOE | libc::ECHOK | libc::ECHONL);
        attributes.c_oflag &= !libc::ONLCR;
        set_attributes(fd, &attributes)
    }

    /// Reader of the output of the program.
    pub(crate) fn reader(&self) -> io::Result<PtyReader> {
        Ok(PtyReader(File::from(self.master.try_clone()?)))
    }

    /// Writer of the input of the program; dropping it ends the input.
    pub(crate) fn input(&self) -> io::Result<PtyInput> {
        let eof = get_attributes(self.master_fd())
            .map(|attributes| attributes.c_cc[libc::VEOF])
            .unwrap_or(DEFAULT_EOF);
        Ok(PtyInput {
            file: File::from(self.master.try_clone()?),
            eof,
            line_open: false,
        })
    }
}

/// Output of a program on a pseudoterminal. The end of the output is an
/// `EIO` error on Linux; it is reported as the end of the file.
pub(crate) struct PtyReader(File);

impl Read for PtyReader {
    /// Reads bytes from the terminal into the buffer.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buffer) {
            Err(error) if error.raw_os_error() == Some(libc::EIO) => Ok(0),
            other => other,
        }
    }
}

/// Input of a program on a pseudoterminal. Dropping it sends the end-of-file
/// character, twice when the last line is not complete: the first one
/// delivers the partial line, the second one is the end of the file.
pub(crate) struct PtyInput {
    file: File,
    eof: u8,
    line_open: bool,
}

impl Write for PtyInput {
    /// Writes the buffer to the terminal.
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let written = self.file.write(buffer)?;
        if let Some(last) = buffer.get(..written).and_then(<[u8]>::last) {
            self.line_open = *last != b'\n';
        }
        Ok(written)
    }

    /// Flushes the terminal.
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Drop for PtyInput {
    /// Sends the end of input marks when the writer is dropped.
    fn drop(&mut self) {
        let marks = [self.eof; 2];
        let count = if self.line_open { 2 } else { 1 };
        // A program that has gone no longer reads; the failure is of no use.
        self.file
            .write_all(marks.get(..count).unwrap_or_default())
            .ok();
    }
}

/// Terminal that replaces the one of the process in tests.
#[cfg(test)]
pub(crate) static TEST_TERMINAL: std::sync::Mutex<Option<UserTerminal>> =
    std::sync::Mutex::new(None);

/// The terminal of the user: the descriptors the pump reads keys from and
/// writes the screen to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UserTerminal {
    /// Descriptor of the keyboard side.
    pub(crate) input: RawFd,
    /// Descriptor of the screen side.
    pub(crate) output: RawFd,
}

impl UserTerminal {
    /// The standard input and output of the process.
    pub(crate) fn standard() -> Self {
        Self {
            input: libc::STDIN_FILENO,
            output: libc::STDOUT_FILENO,
        }
    }

    /// The terminal the next attached program gets: the standard input and
    /// output of the process, in tests the terminal a test installed.
    pub(crate) fn current() -> Self {
        #[cfg(test)]
        if let Some(terminal) = *TEST_TERMINAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            return terminal;
        }
        Self::standard()
    }

    /// Size of the window.
    pub(crate) fn size(&self) -> Option<TerminalSize> {
        window_size(self.output)
    }
}

/// The terminal of the user in raw mode; the previous attributes return when
/// the value is dropped.
pub(crate) struct RawMode {
    fd: RawFd,
    saved: libc::termios,
}

impl RawMode {
    /// Switches the terminal `fd` to raw mode: no echo, no line editing and no
    /// signals, so every key, Ctrl-C and Ctrl-Z included, reaches the program.
    ///
    /// # Errors
    ///
    /// Fails when `fd` is not a terminal.
    pub(crate) fn enter(fd: RawFd) -> io::Result<Self> {
        let saved = get_attributes(fd)?;
        let mut raw = saved;
        // SAFETY: `raw` is a valid `termios`.
        unsafe { libc::cfmakeraw(&raw mut raw) };
        set_attributes(fd, &raw)?;
        Ok(Self { fd, saved })
    }
}

impl Drop for RawMode {
    /// Restores the terminal settings when the guard is dropped.
    fn drop(&mut self) {
        // The terminal may have gone; there is nothing left to restore then.
        set_attributes(self.fd, &self.saved).ok();
    }
}

/// Writes all of `data` to `fd`, waiting while the descriptor is full.
fn write_all_fd(fd: RawFd, mut data: &[u8]) -> io::Result<()> {
    while !data.is_empty() {
        // SAFETY: `data` is valid for reading `data.len()` bytes.
        let written = unsafe { libc::write(fd, data.as_ptr().cast(), data.len()) };
        if written >= 0 {
            data = data.get(written.cast_unsigned()..).unwrap_or_default();
            continue;
        }
        let error = last_error();
        match error.kind() {
            io::ErrorKind::Interrupted => {}
            io::ErrorKind::WouldBlock => {
                wait_for(fd, libc::POLLOUT, WRITE_WAIT_MILLISECONDS)?;
            }
            _ => return Err(error),
        }
    }
    Ok(())
}

/// Waits up to `timeout` milliseconds until `fd` reports `events`.
fn wait_for(fd: RawFd, events: libc::c_short, timeout: c_int) -> io::Result<c_int> {
    let mut entry = libc::pollfd {
        fd,
        events,
        revents: 0,
    };
    // SAFETY: `entry` is a valid `pollfd` and the count is 1.
    let ready = unsafe { libc::poll(&raw mut entry, 1, timeout) };
    if ready < 0 {
        let error = last_error();
        if error.kind() == io::ErrorKind::Interrupted {
            return Ok(0);
        }
        return Err(error);
    }
    Ok(c_int::from(entry.revents))
}

/// How a read of the master side ended.
enum Drained {
    /// Everything available was read.
    Idle,
    /// The program closed the terminal.
    Closed,
}

/// Moves bytes between the master side of a pseudoterminal and the terminal
/// of the user.
pub(crate) struct Pump {
    /// The pseudoterminal; the pump owns it until the program has gone.
    pub(crate) pty: Pty,
    /// The terminal of the user.
    pub(crate) user: UserTerminal,
    /// State shared with the commands of the session.
    pub(crate) attachment: Arc<Attachment>,
    /// Receiver of the output while the program has no terminal.
    pub(crate) sink: Arc<dyn OutputSink>,
    /// Bytes written to the program before any key.
    pub(crate) input: Vec<u8>,
    /// Identifier of the main process, which leads the process group and the
    /// session of the program.
    pub(crate) leader: u32,
    /// Whether the main process of the program is stopped.
    pub(crate) stopped: Box<dyn Fn() -> bool + Send>,
    /// Whether the main process of the program ended.
    pub(crate) exited: Box<dyn Fn() -> bool + Send>,
}

impl Pump {
    /// Runs until the program closes the terminal or its main process has
    /// ended and its output is read. The terminal of the user is restored
    /// before the attachment is marked as ended.
    pub(crate) fn run(mut self) {
        let master = self.pty.master_fd();
        if set_nonblocking(master, true).is_ok() {
            self.pump(master);
        }
        self.attachment.mark_ended();
        self.sink.finish(OutputStream::Stdout).ok();
    }

    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Copies the data between the terminal and the master side of the pseudoterminal.
    fn pump(&mut self, master: RawFd) {
        let mut screen = ModeTracker::default();
        let mut raw: Option<RawMode> = None;
        let mut shown = false;
        let mut pending = std::mem::take(&mut self.input);
        let mut sent_size: Option<TerminalSize> = None;
        let mut user_open = true;
        let mut buffer = vec![0u8; BUFFER];
        // Subscribed before the first look at the program, so that a change
        // after that look leaves a wake-up in the pipe. Without it the pump
        // relies on its timer.
        let mut wakeups = wake::Subscription::new().ok();
        loop {
            let foreground = self.attachment.is_foreground();
            if foreground && !shown {
                raw = if user_open {
                    RawMode::enter(self.user.input).ok()
                } else {
                    None
                };
                sent_size = None;
                let back = screen.reclaim();
                if !back.is_empty() {
                    write_all_fd(self.user.output, &back).ok();
                }
                shown = true;
            } else if !foreground && shown {
                drop(raw.take());
                self.leave_screen(&screen);
                shown = false;
            }
            if foreground {
                self.follow_size(&mut sent_size);
            }
            let mut entries = [
                libc::pollfd {
                    fd: master,
                    events: libc::POLLIN | if pending.is_empty() { 0 } else { libc::POLLOUT },
                    revents: 0,
                },
                libc::pollfd {
                    fd: self.user.input,
                    events: if foreground && user_open {
                        libc::POLLIN
                    } else {
                        0
                    },
                    revents: 0,
                },
                libc::pollfd {
                    // A negative descriptor is skipped by `poll`.
                    fd: wakeups.as_ref().map_or(-1, wake::Subscription::fd),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let tick = if foreground {
                FOREGROUND_TICK_MILLISECONDS
            } else {
                BACKGROUND_TICK_MILLISECONDS
            };
            // SAFETY: `entries` is an array of three valid `pollfd`.
            let ready = unsafe { libc::poll(entries.as_mut_ptr(), 3, tick) };
            if ready < 0 && last_error().kind() != io::ErrorKind::Interrupted {
                break;
            }
            if entries[2].revents != 0
                && let Some(wakeups) = wakeups.as_mut()
            {
                // Cleared before the state is read below, so that a change
                // that happens after the read leaves a new wake-up.
                wakeups.clear();
            }
            let master_events = entries[0].revents;
            let user_events = entries[1].revents;
            if master_events & libc::POLLOUT != 0 {
                flush_pending(master, &mut pending);
            }
            if master_events & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0
                && matches!(
                    self.drain(master, &mut buffer, &mut screen),
                    Drained::Closed
                )
            {
                break;
            }
            if user_events & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
                // SAFETY: `buffer` is writable for `buffer.len()` bytes.
                let count = unsafe {
                    libc::read(self.user.input, buffer.as_mut_ptr().cast(), buffer.len())
                };
                match count {
                    0 => user_open = false,
                    count if count > 0 => {
                        forward_keys(
                            master,
                            self.leader,
                            buffer.get(..count.cast_unsigned()).unwrap_or_default(),
                            &mut pending,
                        );
                    }
                    _ => {
                        if !matches!(
                            last_error().kind(),
                            io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                        ) {
                            user_open = false;
                        }
                    }
                }
            }
            if (self.stopped)() {
                if !self.attachment.is_stopped() {
                    self.attachment.mark_stopped();
                }
            } else if self.attachment.is_stopped() {
                self.attachment.note_continued();
            }
            if (self.exited)() && master_events & libc::POLLIN == 0 {
                self.drain(master, &mut buffer, &mut screen);
                break;
            }
        }
        drop(raw.take());
        if shown {
            let undo = screen.release();
            if !undo.is_empty() {
                write_all_fd(self.user.output, &undo).ok();
            }
        }
    }

    /// Returns the screen of the user to the shell: the modes the program set
    /// are undone and the cursor goes to a new line.
    fn leave_screen(&self, screen: &ModeTracker) {
        let mut out = screen.release();
        out.extend_from_slice(b"\x1b[0m\r\n");
        write_all_fd(self.user.output, &out).ok();
    }

    /// Passes the size of the window of the user to the program.
    fn follow_size(&self, sent: &mut Option<TerminalSize>) {
        if let Some(size) = self.user.size()
            && *sent != Some(size)
        {
            self.pty.set_size(size).ok();
            *sent = Some(size);
        }
    }

    /// Reads what the program wrote and shows it, or keeps it in the output
    /// store while the program has no terminal.
    fn drain(&self, master: RawFd, buffer: &mut [u8], screen: &mut ModeTracker) -> Drained {
        loop {
            // SAFETY: `buffer` is writable for `buffer.len()` bytes.
            let count = unsafe { libc::read(master, buffer.as_mut_ptr().cast(), buffer.len()) };
            if count == 0 {
                return Drained::Closed;
            }
            if count < 0 {
                let error = last_error();
                return match error.kind() {
                    io::ErrorKind::Interrupted => continue,
                    io::ErrorKind::WouldBlock => Drained::Idle,
                    _ => Drained::Closed,
                };
            }
            let data = buffer.get(..count.cast_unsigned()).unwrap_or_default();
            screen.feed(data);
            if self.attachment.is_foreground() {
                // A terminal that no longer accepts output must not stop the
                // program from running to its end.
                write_all_fd(self.user.output, data).ok();
            } else {
                self.sink.write(OutputStream::Stdout, data).ok();
            }
        }
    }
}

/// Writes as much of `pending` to the program as it accepts now.
/// Moves the keys of the user to the program.
///
/// The suspend key of a terminal that makes signals (`ISIG`) stops the
/// foreground group of the program with `SIGSTOP`: the program leads a
/// session of its own, its group is orphaned, and the kernel drops the
/// `SIGTSTP` that the line discipline would send to such a group.
fn forward_keys(master: RawFd, leader: u32, keys: &[u8], pending: &mut Vec<u8>) {
    let suspend = suspend_key(master);
    for &key in keys {
        if Some(key) == suspend {
            flush_pending(master, pending);
            stop_foreground(master, leader);
        } else {
            pending.push(key);
        }
    }
    flush_pending(master, pending);
}

/// The suspend key of the pseudoterminal while it makes signals.
fn suspend_key(master: RawFd) -> Option<u8> {
    let mut termios = MaybeUninit::<libc::termios>::uninit();
    // SAFETY: `termios` is writable; `tcgetattr` fills it when it succeeds.
    if unsafe { libc::tcgetattr(master, termios.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: `tcgetattr` succeeded, so the structure is initialized.
    let termios = unsafe { termios.assume_init() };
    if termios.c_lflag & libc::ISIG == 0 {
        return None;
    }
    let key = termios.c_cc[libc::VSUSP];
    // 0 on Linux and 0xff on macOS mean that the key is disabled.
    (key != 0 && key != 0xff).then_some(key)
}

/// Stops the foreground process group of the pseudoterminal.
///
/// macOS gives the foreground group only to the session of the terminal, so
/// `tcgetpgrp` on the master side fails there; the group of the main process,
/// `leader`, which leads the session of the program, is stopped instead.
fn stop_foreground(master: RawFd, leader: u32) {
    // SAFETY: `tcgetpgrp` only reads the foreground group of the terminal.
    let reported = unsafe { libc::tcgetpgrp(master) };
    let group = if reported > 0 {
        reported
    } else {
        libc::pid_t::try_from(leader).unwrap_or(0)
    };
    if group > 0 {
        // SAFETY: the signal goes to the group of the program on this
        // terminal, which this process started.
        unsafe { libc::kill(-group, libc::SIGSTOP) };
    }
}

/// Writes the pending bytes to the master side of the pseudoterminal.
fn flush_pending(master: RawFd, pending: &mut Vec<u8>) {
    while !pending.is_empty() {
        // SAFETY: `pending` is valid for reading `pending.len()` bytes.
        let written = unsafe { libc::write(master, pending.as_ptr().cast(), pending.len()) };
        if written > 0 {
            pending.drain(..written.cast_unsigned());
            continue;
        }
        if written < 0 && last_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        break;
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
