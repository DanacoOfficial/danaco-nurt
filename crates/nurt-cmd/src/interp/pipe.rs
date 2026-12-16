// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::interp::pipe
// Responsibility:   The pipe operator: two commands that run at the same time, joined by an operating-system pipe.
// Dependencies:     interp::frame, interp::io
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The pipe operator `a | b`.
//!
//! The left command runs on its own thread, on a copy of the interpreter (see
//! `Interpreter::fork`), with its standard output connected to the write end
//! of a pipe. The right command runs on the thread of the caller with the read
//! end of the pipe as its standard input. Each side may be an internal command,
//! a batch file or a program; a program receives the pipe through the pumps of
//! [`crate::launch`].
//!
//! When the right side ends it drops the read end, so a left side that still
//! writes gets a broken-pipe error and ends. The environment changes of both
//! sides are discarded and the status of the pipe is the status of the right
//! side, as in `cmd.exe`.

use std::sync::Arc;
use std::thread;

use crate::interp::{Flow, Frame, Interpreter, Io, LEVEL_FAILURE};
use crate::parse::ast::{Command, Compound};

/// Size of the stack of the thread that runs the left side, in bytes.
const LEFT_STACK_BYTES: usize = 256 * 1024 * 1024;

/// Message written when the pipe or the thread of the left side cannot be
/// created.
const PIPE_UNAVAILABLE: &str =
    "Insufficient system resources exist to complete the requested service.";

impl Interpreter {
    /// A copy of the interpreter for the left side of a pipe and the command
    /// of `for /f`: the same
    /// environment, switches, launcher and ERRORLEVEL, with `io` as handles
    /// and a command-line frame. The copy runs on a thread with a large stack,
    /// so it does not start another one.
    pub(crate) fn fork(&self, io: Io) -> Self {
        let mut forked = Self::new(self.env.clone(), io);
        forked.console = self.console.clone();
        forked.extensions = self.extensions;
        forked.delayed_expansion = self.delayed_expansion;
        forked.echo = self.echo;
        forked.launcher = Arc::clone(&self.launcher);
        forked.for_runner = self.for_runner;
        forked.changes = Arc::clone(&self.changes);
        forked.large_stack = true;
        forked.set_error_level(self.error_level);
        forked.frames.push(Frame::line(false, 0));
        forked
    }

    /// Executes `left | right`: the two sides run at the same time and each
    /// leaves the environment as it was.
    pub(super) fn execute_pipe(&mut self, compound: &Compound) -> Flow {
        let created = {
            let _guard = crate::launch::lock_spawn();
            std::io::pipe()
        };
        let Ok((reader, writer)) = created else {
            self.write_error(PIPE_UNAVAILABLE);
            return self.finish(LEVEL_FAILURE);
        };
        let outer = self.io.clone();
        let saved = self.env.clone();
        let mut left_io = outer.clone();
        left_io.set_output(1, Box::new(writer));
        let mut right_io = outer.clone();
        right_io.set_input(0, Box::new(reader));
        let mut left = self.fork(left_io);
        let left_command: &Command = &compound.left;
        let right_command: &Command = &compound.right;
        let started = thread::scope(|scope| {
            let spawned = thread::Builder::new()
                .stack_size(LEFT_STACK_BYTES)
                .spawn_scoped(scope, move || {
                    left.execute(left_command);
                });
            if spawned.is_err() {
                return false;
            }
            self.io = right_io;
            self.execute(right_command);
            self.io = outer.clone();
            true
        });
        self.env = saved;
        if started {
            Flow::Next
        } else {
            self.io = outer;
            self.write_error(PIPE_UNAVAILABLE);
            self.finish(LEVEL_FAILURE)
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
