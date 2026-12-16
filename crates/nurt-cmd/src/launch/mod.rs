// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::launch
// Responsibility:   Programs and batch files: resolution through PATH and PATHEXT, process creation, pipes, Ctrl+C and start.
// Dependencies:     interp, os, reader, builtins::core
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Programs and batch files.
//!
//! [`ProcessLauncher`] is the [`CommandLauncher`] that makes the interpreter
//! run what is not an internal command:
//!
//! | Name resolves to | What runs |
//! |---|---|
//! | `.bat`, `.cmd` | the file, in a new frame of the same interpreter, with `call` or without |
//! | `.exe`, `.com`, or an executable file | a process, with the handles and the environment of the interpreter |
//! | another registered extension, a document | the program that the system associates with it |
//!
//! `where`, `find`, `findstr`, `sort`, `more`, `timeout`, `choice` and `clip`
//! are the exception: they run inside the process and are not searched for.
//!
//! The name is looked for in the current directory and in the directories of
//! `PATH` with the extensions of `PATHEXT` (module `resolve`). A process receives
//! the arguments as the script wrote them: on Windows through `CreateProcessW`
//! with a raw command line, elsewhere split by the quoting rule of Windows
//! programs. The exit code of a process is the ERRORLEVEL.
//!
//! The internal command `start` is built on the same pieces: it resolves the
//! program with the same rules and starts it in a console of its own, beside
//! the interpreter (`/b`), or with the wait of `/wait`.
//!
//! # Examples
//!
//! ```no_run
//! use std::sync::Arc;
//! use nurt_cmd::env::Environment;
//! use nurt_cmd::interp::{Interpreter, Io};
//! use nurt_cmd::launch::ProcessLauncher;
//!
//! let mut interpreter = Interpreter::new(Environment::from_process(), Io::standard());
//! interpreter.set_launcher(Arc::new(ProcessLauncher::new()));
//! let result = interpreter.run_command_line("hostname");
//! assert_eq!(result.exit_code, result.error_level);
//! ```

mod batch;
mod native;
mod process;
mod resolve;
pub(crate) mod start;
mod words;

pub(crate) use process::lock_spawn;

use std::path::PathBuf;

use crate::interp::{CommandLauncher, Interpreter, LEVEL_FAILURE, LaunchOutcome, LaunchRequest};
use crate::os;

use resolve::{Resolved, SearchContext};

/// The message for a document that the system could not open.
const CANNOT_OPEN: &str = "The system cannot find the file specified.";

/// Runs programs, batch files and documents for the interpreter.
///
/// Creating a launcher installs the Ctrl+C handler of the process, which keeps
/// the process alive when the console sends Ctrl+C and records the event for
/// the interpreter. A program that the launcher starts keeps the default
/// reaction to Ctrl+C, so the console ends it; a batch file then asks
/// `Terminate batch job (Y/N)?`.
#[derive(Debug)]
pub struct ProcessLauncher {
    _handler_installed: (),
}

impl ProcessLauncher {
    /// Creates the launcher and installs the Ctrl+C handler.
    #[must_use]
    pub fn new() -> Self {
        os::install_interrupt_handler();
        Self {
            _handler_installed: (),
        }
    }
}

impl Default for ProcessLauncher {
    /// Creates the default launcher.
    fn default() -> Self {
        Self::new()
    }
}

impl CommandLauncher for ProcessLauncher {
    /// Launches the program of the request.
    fn launch(&self, interpreter: &mut Interpreter, request: &LaunchRequest<'_>) -> LaunchOutcome {
        let name = words::program_name(request.name);
        if let Some(outcome) = native::try_run(interpreter, request, &name) {
            return outcome;
        }
        let directory = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let path_value = interpreter.environment().get("PATH").map(str::to_owned);
        let pathext_value = interpreter.environment().get("PATHEXT").map(str::to_owned);
        let context = SearchContext {
            directory: &directory,
            path: path_value.as_deref(),
            pathext: pathext_value.as_deref(),
        };
        match resolve::resolve(&name, &context) {
            Resolved::Batch(path) => batch::run_batch(interpreter, request, &path, &name),
            Resolved::Program(path) => process::run_program(interpreter, request, &path),
            Resolved::Document(path) => open_document(interpreter, &path),
            Resolved::NotFound => LaunchOutcome::NotFound,
        }
    }
}

/// Opens a document with the program that the system associates with it.
fn open_document(interpreter: &Interpreter, path: &std::path::Path) -> LaunchOutcome {
    if os::shell_open(&path.to_string_lossy(), None) {
        LaunchOutcome::Finished(0)
    } else {
        interpreter.write_error(CANNOT_OPEN);
        LaunchOutcome::Finished(LEVEL_FAILURE)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
