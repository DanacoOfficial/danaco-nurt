// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::launch::batch
// Responsibility:   Running a .bat or .cmd file in a frame of the same interpreter, and the Ctrl+C prompt of batch files.
// Dependencies:     interp, os, reader, limits
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Running batch files from a script.
//!
//! A `.bat` or `.cmd` file that a script names, with or without `call`, runs
//! in a new frame of the interpreter that runs the script, without a process:
//! the environment, the `setlocal` stack and the handles are shared, and the
//! callee ends with its own frame. A file that is named without `call` ends
//! the calling batch file when it returns, as in `cmd.exe`; a command line
//! (`cmd /c`, the prompt) continues with the next command.
//!
//! The file is decoded with the code page of the console
//! ([`crate::os::console_code_page`]).
//!
//! # Ctrl+C
//!
//! Before each line of a batch file the interpreter asks whether Ctrl+C was
//! pressed. If it was, it writes `Terminate batch job (Y/N)? ` to the console
//! and reads the answer: `Y` ends every batch file with the code of a program
//! that Ctrl+C ended, `N` continues. The end of the input counts as `Y`.

use std::path::Path;

use crate::interp::{Flow, FrameKind, Interpreter, LEVEL_FAILURE, LaunchOutcome, LaunchRequest};
use crate::limits::{MAX_CALL_DEPTH, OUT_OF_MEMORY};
use crate::os;
use crate::reader;

/// The prompt that follows Ctrl+C in a batch file.
pub(crate) const TERMINATE_PROMPT: &str = "Terminate batch job (Y/N)? ";

/// The message for a batch file that cannot be read.
const CANNOT_FIND_FILE: &str = "The system cannot find the file specified.";

/// The text that `%0` of the callee holds: the name as typed when it has a
/// path part, otherwise the full path of the file, so that `%~dp0` names the
/// directory of the file even when `PATH` found it.
fn zero_argument(typed: &str, path: &Path) -> String {
    if crate::launch::resolve::has_path_part(typed) {
        return typed.to_owned();
    }
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

/// Runs the batch file `path`, named `typed` by the script, as the command of
/// `request`.
pub(crate) fn run_batch(
    interpreter: &mut Interpreter,
    request: &LaunchRequest<'_>,
    path: &Path,
    typed: &str,
) -> LaunchOutcome {
    if interpreter.frames.len() >= MAX_CALL_DEPTH {
        interpreter.write_error(OUT_OF_MEMORY);
        return LaunchOutcome::Aborted(LEVEL_FAILURE);
    }
    let Ok(bytes) = std::fs::read(path) else {
        interpreter.write_error(CANNOT_FIND_FILE);
        return LaunchOutcome::Finished(LEVEL_FAILURE);
    };
    let script = reader::read_bytes(&bytes, os::console_code_page());
    let name = zero_argument(typed, path);
    let from_batch = interpreter
        .frames
        .last()
        .is_some_and(|frame| matches!(frame.kind, FrameKind::Batch | FrameKind::Subroutine));
    let result = interpreter.run_script(script, &name, request.arguments);
    if result.exited {
        LaunchOutcome::Exit(result.exit_code)
    } else if from_batch && !request.via_call {
        LaunchOutcome::Replaced(result.error_level)
    } else {
        LaunchOutcome::Finished(result.error_level)
    }
}

impl Interpreter {
    /// Asks what to do after Ctrl+C, when it was pressed and a batch file is
    /// running. Returns the flow that ends the batch files when the answer
    /// is `Y`.
    pub(crate) fn poll_interrupt(&mut self) -> Option<Flow> {
        let in_batch = self
            .frames
            .last()
            .is_some_and(|frame| matches!(frame.kind, FrameKind::Batch | FrameKind::Subroutine));
        if !in_batch || !os::take_interrupt() {
            return None;
        }
        loop {
            self.console.write_text(1, TERMINATE_PROMPT).ok();
            let answer = match self.console.read_line(0) {
                Ok(Some(line)) => line,
                Ok(None) | Err(_) => String::from("y"),
            };
            match answer.trim().chars().next() {
                Some('y' | 'Y') => {
                    self.aborted = true;
                    self.finish(os::STATUS_CONTROL_C_EXIT);
                    return Some(Flow::Abort);
                }
                Some('n' | 'N') => return None,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use crate::env::Environment;
    use crate::interp::{Interpreter, Io};
    use crate::os;

    use super::TERMINATE_PROMPT;

    /// The record of Ctrl+C is global to the process, so the tests that set it
    /// run one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// Runs the batch file after an interrupt with the answer and returns its output, status and the flag of the interrupt.
    fn run_after_interrupt(answer: &str) -> (String, i32, bool) {
        let _serial = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let captured = Io::captured(answer);
        let mut interpreter = Interpreter::new(Environment::new(), captured.io);
        let _ = os::take_interrupt();
        os::note_interrupt();
        let result =
            interpreter.run_text("@echo off\r\necho first\r\necho second\r\n", "t.cmd", "");
        (captured.stdout.text(), result.exit_code, result.exited)
    }

    /// Covers the case: answer y ends the batch file with the code of ctrl c.
    #[test]
    fn answer_y_ends_the_batch_file_with_the_code_of_ctrl_c() {
        let (out, code, exited) = run_after_interrupt("y\r\n");
        assert_eq!(out, TERMINATE_PROMPT);
        assert_eq!(code, os::STATUS_CONTROL_C_EXIT);
        assert!(!exited);
    }

    /// Covers the case: answer n continues the batch file.
    #[test]
    fn answer_n_continues_the_batch_file() {
        let (out, code, _) = run_after_interrupt("N\r\n");
        assert_eq!(out, format!("{TERMINATE_PROMPT}first\r\nsecond\r\n"));
        assert_eq!(code, 0);
    }

    /// Covers the case: another answer asks again and the end of input means yes.
    #[test]
    fn another_answer_asks_again_and_the_end_of_input_means_yes() {
        let (out, code, _) = run_after_interrupt("maybe\r\n");
        assert_eq!(out, format!("{TERMINATE_PROMPT}{TERMINATE_PROMPT}"));
        assert_eq!(code, os::STATUS_CONTROL_C_EXIT);
    }

    /// Covers the case: without ctrl c the batch file runs without a prompt.
    #[test]
    fn without_ctrl_c_the_batch_file_runs_without_a_prompt() {
        let _serial = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = os::take_interrupt();
        let captured = Io::captured("");
        let mut interpreter = Interpreter::new(Environment::new(), captured.io);
        interpreter.run_text("@echo off\r\necho first\r\n", "t.cmd", "");
        assert_eq!(captured.stdout.text(), "first\r\n");
    }

    /// Covers the case: a command line does not ask after ctrl c.
    #[test]
    fn a_command_line_does_not_ask_after_ctrl_c() {
        let _serial = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let captured = Io::captured("");
        let mut interpreter = Interpreter::new(Environment::new(), captured.io);
        os::note_interrupt();
        interpreter.run_command_line("echo line");
        assert_eq!(captured.stdout.text(), "line\r\n");
        let _ = os::take_interrupt();
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
