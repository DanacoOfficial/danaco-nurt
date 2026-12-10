// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::launch::native
// Responsibility:   Running the native replacements of console programs on the handles of the interpreter.
// Dependencies:     native, interp
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native programs on the handles of the interpreter.
//!
//! `where`, `find`, `findstr`, `sort`, `more`, `timeout`, `choice` and `clip`
//! run inside the process instead of being searched on `PATH`, so they behave
//! the same on every system and need no program of the system. A name that
//! holds a path (`C:\Windows\System32\find.exe`) is not replaced: it names a
//! file.

use std::io::{self, IsTerminal, Read, Write};
use std::path::PathBuf;

use crate::interp::{Interpreter, Io, LaunchOutcome, LaunchRequest};
use crate::launch::words;
use crate::native::{self, NativeContext, NativeIo};

/// Reads one input handle of the interpreter; a handle that is not open is an
/// input that has ended.
struct HandleReader<'a> {
    io: &'a Io,
    handle: u8,
}

impl Read for HandleReader<'_> {
    /// Reads bytes from the input of the native command.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.io.read_some(self.handle, buffer) {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(0),
            other => other,
        }
    }
}

/// Writes to one output handle of the interpreter.
struct HandleWriter<'a> {
    io: &'a Io,
    handle: u8,
}

impl Write for HandleWriter<'_> {
    /// Writes bytes to the output of the native command.
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.io.write_bytes(self.handle, buffer)?;
        Ok(buffer.len())
    }

    /// Does nothing, because the output is not buffered.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Whether `name` is a bare program name, without a directory or a drive.
fn is_bare_name(name: &str) -> bool {
    !name.contains(['\\', '/', ':'])
}

/// Runs the native program that `name` selects, if there is one. Returns
/// `None` when `name` is not a native program.
pub(super) fn try_run(
    interpreter: &Interpreter,
    request: &LaunchRequest<'_>,
    name: &str,
) -> Option<LaunchOutcome> {
    if !is_bare_name(name) {
        return None;
    }
    let program = native::lookup(name)?;
    let arguments = native::split_arguments(words::trim_arguments(request.arguments));
    let directory = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let lookup = |variable: &str| interpreter.environment().get(variable).map(str::to_owned);
    let context = NativeContext {
        cwd: &directory,
        env: &lookup,
        codepage: u32::from(interpreter.system.code_page),
        stdin_is_console: request.io.is_native(0) && io::stdin().is_terminal(),
        stdout_is_console: request.io.is_native(1) && io::stdout().is_terminal(),
    };
    let mut input = HandleReader {
        io: &request.io,
        handle: 0,
    };
    let mut output = HandleWriter {
        io: &request.io,
        handle: 1,
    };
    let mut errors = HandleWriter {
        io: &request.io,
        handle: 2,
    };
    let mut handles = NativeIo {
        stdin: &mut input,
        stdout: &mut output,
        stderr: &mut errors,
    };
    Some(LaunchOutcome::Finished(program(
        &arguments,
        &context,
        &mut handles,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: bare names are replaced and paths are not.
    #[test]
    fn bare_names_are_replaced_and_paths_are_not() {
        assert!(is_bare_name("find"));
        assert!(is_bare_name("FIND.EXE"));
        assert!(!is_bare_name("C:\\Windows\\System32\\find.exe"));
        assert!(!is_bare_name(".\\find"));
        assert!(!is_bare_name("bin/find"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
