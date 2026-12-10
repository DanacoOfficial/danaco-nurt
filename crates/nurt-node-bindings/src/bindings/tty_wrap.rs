// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/tty_wrap.rs
// Responsibility:   The internalBinding('tty_wrap') binding: terminal stream handles, window size and raw mode.
// Dependencies:     nurt_js, libc, windows-sys, crate::bindings::stream_wrap
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `tty_wrap` binding.
//!
//! * `isTTY(fd)`: whether the descriptor is a terminal (`isatty` on Unix, a
//!   console handle on Windows);
//! * `new TTY(fd, ctx)`: a stream handle over the terminal with the members of
//!   `stream_wrap`; a failure fills `ctx` (`code`, `errno`, `message`,
//!   `syscall`) for `ERR_TTY_INIT_FAILED`;
//! * `tty.getWindowSize(size)`: stores the columns and rows in `size[0]` and
//!   `size[1]`, returns 0 or an error code;
//! * `tty.setRawMode(mode)`: `UV_TTY_MODE_NORMAL` (0) restores the mode that
//!   the terminal had, `UV_TTY_MODE_RAW` (1) and `UV_TTY_MODE_RAW_VT` (3)
//!   turn off line editing, echo and signals, `UV_TTY_MODE_IO` (2) is raw
//!   mode that keeps output processing.

#![allow(
    unsafe_code,
    reason = "the module calls the terminal functions of the operating system"
)]

use nurt_js::{CallInfo, JsResult, MemberSpec, PropertyKey, Scope, ScopeExt, Value, ValueKind, native_fn};
use std::rc::Rc;

use crate::bindings::stream_wrap::{StreamState, endpoint_for, stream_class, stream_of};
use crate::environment::Environment;
use crate::uv;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_number(exports, "UV_TTY_MODE_NORMAL", 0.0)?;
    scope.set_number(exports, "UV_TTY_MODE_RAW", 1.0)?;
    scope.set_number(exports, "UV_TTY_MODE_IO", 2.0)?;
    scope.set_number(exports, "UV_TTY_MODE_RAW_VT", 3.0)?;
    scope.set_method(exports, "isTTY", 1, |scope, call| {
        let fd = call.arg(scope, 0);
        let fd = num_traits::AsPrimitive::<i32>::as_(scope.to_number(fd)?);
        Ok(scope.boolean(is_terminal(fd)))
    })?;
    let class = scope.new_class(
        stream_class("TTY", native_fn(construct))
            .with_member(MemberSpec::method("getWindowSize", native_fn(get_window_size)))
            .with_member(MemberSpec::method("setRawMode", native_fn(set_raw_mode))),
    )?;
    scope.set_named(exports, "TTY", class)
}

/// Constructs a terminal handle for the file descriptor given as the first argument.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let fd = call.arg(scope, 0);
    let fd = num_traits::AsPrimitive::<i32>::as_(scope.to_number(fd)?);
    let state = StreamState::new();
    state.fd.set(fd);
    match endpoint_for(fd) {
        Ok(endpoint) => {
            *state.endpoint.borrow_mut() = Some(endpoint);
        }
        Err(error) => {
            let context = call.arg(scope, 1);
            if matches!(scope.kind(context), ValueKind::Object) {
                let code = uv::from_io_error(&error);
                scope.set_number(context, "errno", f64::from(code))?;
                scope.set_string(context, "code", &uv::name(code))?;
                scope.set_string(context, "message", &uv::message(code))?;
                scope.set_string(context, "syscall", "uv_tty_init")?;
            }
        }
    }
    scope.wrap(call.this, Rc::new(state))?;
    Ok(call.this)
}

/// Fills the output array with the width and the height of the terminal window.
fn get_window_size(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    match window_size(state.fd.get()) {
        Some((columns, rows)) => {
            let target = call.arg(scope, 0);
            let columns = scope.number(f64::from(columns));
            let rows = scope.number(f64::from(rows));
            scope.set(target, PropertyKey::Index(0), columns)?;
            scope.set(target, PropertyKey::Index(1), rows)?;
            Ok(scope.number(0.0))
        }
        None => Ok(scope.number(f64::from(uv::code_of_name("EINVAL").unwrap_or(uv::UV_UNKNOWN)))),
    }
}

/// Switches the raw mode of the terminal on or off.
fn set_raw_mode(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let mode = call.arg(scope, 0);
    let mode = match scope.kind(mode) {
        ValueKind::Boolean => i32::from(scope.to_boolean(mode)),
        _ => num_traits::AsPrimitive::<i32>::as_(scope.to_number(mode)?),
    };
    let code = match apply_mode(state.fd.get(), mode, &state) {
        Ok(()) => 0,
        Err(error) => uv::from_io_error(&error),
    };
    Ok(scope.number(f64::from(code)))
}

/// Returns whether the descriptor refers to a terminal.
#[cfg(unix)]
fn is_terminal(fd: i32) -> bool {
    // SAFETY: `isatty` reads the state of a descriptor.
    fd >= 0 && unsafe { libc::isatty(fd) } == 1
}

/// Returns the number of columns and rows of the terminal window of the descriptor.
#[cfg(unix)]
fn window_size(fd: i32) -> Option<(u16, u16)> {
    // SAFETY: `winsize` holds only integers, for which all-zero bytes are a valid value;
    // the `ioctl` below overwrites it.
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: TIOCGWINSZ fills the structure that the call owns.
    let status = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut size) };
    (status == 0 && size.ws_col > 0).then_some((size.ws_col, size.ws_row))
}

/// The terminal settings saved before the first change, per descriptor.
#[cfg(unix)]
fn saved_modes() -> &'static std::sync::Mutex<std::collections::HashMap<i32, libc::termios>> {
    static SAVED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<i32, libc::termios>>> =
        std::sync::OnceLock::new();
    SAVED.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Applies the terminal mode to the descriptor.
#[cfg(unix)]
fn apply_mode(fd: i32, mode: i32, state: &StreamState) -> std::io::Result<()> {
    // SAFETY: `termios` holds only integers and integer arrays, for which all-zero bytes
    // are a valid value; `tcgetattr` overwrites it before it is used.
    let mut current: libc::termios = unsafe { std::mem::zeroed() };
    // SAFETY: `tcgetattr` fills the structure that the call owns.
    if unsafe { libc::tcgetattr(fd, &mut current) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut saved = saved_modes().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let original = *saved.entry(fd).or_insert(current);
    let mut next = original;
    if mode != 0 {
        next.c_iflag &= !(libc::BRKINT | libc::ICRNL | libc::INPCK | libc::ISTRIP | libc::IXON);
        if mode != 2 {
            next.c_oflag |= libc::ONLCR;
        }
        next.c_cflag |= libc::CS8;
        next.c_lflag &= !(libc::ECHO | libc::ICANON | libc::IEXTEN | libc::ISIG);
        next.c_cc[libc::VMIN] = 1;
        next.c_cc[libc::VTIME] = 0;
    }
    // SAFETY: the settings come from `tcgetattr` and are changed field by field.
    if unsafe { libc::tcsetattr(fd, libc::TCSADRAIN, &next) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    state.extra.set(mode);
    Ok(())
}

/// Returns the console handle of the descriptor when it exists.
#[cfg(windows)]
fn console_handle(fd: i32) -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    let which = match fd {
        0 => STD_INPUT_HANDLE,
        1 => STD_OUTPUT_HANDLE,
        2 => STD_ERROR_HANDLE,
        _ => return None,
    };
    // SAFETY: `GetStdHandle` has no memory arguments.
    let handle = unsafe { GetStdHandle(which) };
    (!handle.is_null()).then_some(handle)
}

/// Returns whether the descriptor refers to a console.
#[cfg(windows)]
fn is_terminal(fd: i32) -> bool {
    use windows_sys::Win32::System::Console::GetConsoleMode;
    let Some(handle) = console_handle(fd) else {
        return false;
    };
    let mut mode = 0_u32;
    // SAFETY: the mode is a valid output for the call.
    unsafe { GetConsoleMode(handle, &mut mode) != 0 }
}

/// Returns the number of columns and rows of the console window of the descriptor.
#[cfg(windows)]
fn window_size(fd: i32) -> Option<(u16, u16)> {
    use windows_sys::Win32::System::Console::{CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo};
    let handle = console_handle(if fd == 0 { 1 } else { fd })?;
    // SAFETY: `CONSOLE_SCREEN_BUFFER_INFO` holds only integers, for which all-zero bytes
    // are a valid value; `GetConsoleScreenBufferInfo` overwrites it.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: the structure is a valid output for the call.
    if unsafe { GetConsoleScreenBufferInfo(handle, &mut info) } == 0 {
        return None;
    }
    let columns = (info.srWindow.Right - info.srWindow.Left + 1).max(1) as u16;
    let rows = (info.srWindow.Bottom - info.srWindow.Top + 1).max(1) as u16;
    Some((columns, rows))
}

/// Applies the console mode to the descriptor.
#[cfg(windows)]
fn apply_mode(fd: i32, mode: i32, state: &StreamState) -> std::io::Result<()> {
    use windows_sys::Win32::System::Console::{
        ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT, ENABLE_VIRTUAL_TERMINAL_INPUT,
        GetConsoleMode, SetConsoleMode,
    };
    let Some(handle) = console_handle(fd) else {
        return Err(std::io::Error::from(std::io::ErrorKind::Unsupported));
    };
    let mut current = 0_u32;
    // SAFETY: the mode is a valid output for the call.
    if unsafe { GetConsoleMode(handle, &mut current) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let editing = ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT;
    let next = match mode {
        0 => (current | editing) & !ENABLE_VIRTUAL_TERMINAL_INPUT,
        3 => (current & !editing) | ENABLE_VIRTUAL_TERMINAL_INPUT,
        _ => current & !editing,
    };
    // SAFETY: `SetConsoleMode` takes the handle and a flag word.
    if unsafe { SetConsoleMode(handle, next) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    state.extra.set(mode);
    Ok(())
}

/// Returns false because the platform has no terminal support.
#[cfg(not(any(unix, windows)))]
fn is_terminal(_fd: i32) -> bool {
    false
}

/// Returns no window size because the platform has no terminal support.
#[cfg(not(any(unix, windows)))]
fn window_size(_fd: i32) -> Option<(u16, u16)> {
    None
}

/// Returns an error because the platform has no terminal support.
#[cfg(not(any(unix, windows)))]
fn apply_mode(_fd: i32, _mode: i32, _state: &StreamState) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
