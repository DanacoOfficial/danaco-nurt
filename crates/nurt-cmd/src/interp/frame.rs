// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::interp::frame
// Responsibility:   Frames of batch files, call :label subroutines and command lines.
// Dependencies:     expand, reader
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Frames of the interpreter.
//!
//! A frame is one activation of a batch file, of a `call :label` subroutine
//! or of a command line typed after `/C` or at the prompt. It holds the
//! script that is read, the position of the next logical line, the arguments
//! `%0` to `%9` (and beyond, until `shift` brings them in range), the text of
//! `%*` and the depth of the stack of `setlocal` snapshots at which the frame
//! began, so that the end of the frame can run the implicit `endlocal`.

use std::sync::Arc;

use crate::expand::ExpansionMode;
use crate::reader::Script;

/// What a frame runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameKind {
    /// A batch file, started by name, by `call file` or by the host.
    Batch,
    /// A subroutine started by `call :label`.
    Subroutine,
    /// A command line of `cmd /C`; its `setlocal` ends with the line.
    Line,
    /// A command line typed at the prompt; its `setlocal` stays until
    /// `endlocal`.
    Interactive,
}

/// One activation of a batch file, subroutine or command line.
pub(crate) struct Frame {
    /// What the frame runs.
    pub(crate) kind: FrameKind,
    /// The script whose logical lines are run.
    pub(crate) script: Arc<Script>,
    /// Index of the next logical line.
    pub(crate) position: usize,
    /// `%0`, `%1`, ...: element `n` is `%n`.
    pub(crate) arguments: Vec<String>,
    /// The text of `%*`, unchanged by `shift`.
    pub(crate) all_arguments: String,
    /// How percent expansion treats the lines of the frame.
    pub(crate) mode: ExpansionMode,
    /// Whether commands of the frame are shown when echo is on.
    pub(crate) display: bool,
    /// Length of the `setlocal` stack when the frame began.
    pub(crate) setlocal_base: usize,
    /// The state of echo when a batch file began; the end of the file puts
    /// it back, as `cmd.exe` does for a called batch file.
    pub(crate) saved_echo: bool,
}

impl Frame {
    /// A frame for a batch file. `name` is `%0`, `arguments` are `%1` on.
    pub(crate) fn batch(
        script: Arc<Script>,
        name: &str,
        arguments: &[String],
        all_arguments: &str,
        setlocal_base: usize,
        saved_echo: bool,
    ) -> Self {
        let mut all = Vec::with_capacity(arguments.len() + 1);
        all.push(name.to_owned());
        all.extend(arguments.iter().cloned());
        Self {
            kind: FrameKind::Batch,
            script,
            position: 0,
            arguments: all,
            all_arguments: all_arguments.to_owned(),
            mode: ExpansionMode::Batch,
            display: true,
            setlocal_base,
            saved_echo,
        }
    }

    /// A frame for a `call :label` subroutine that starts at logical line
    /// `position`. `arguments` already holds `%0`.
    pub(crate) fn subroutine(
        script: Arc<Script>,
        position: usize,
        arguments: Vec<String>,
        all_arguments: &str,
        setlocal_base: usize,
    ) -> Self {
        Self {
            kind: FrameKind::Subroutine,
            script,
            position,
            arguments,
            all_arguments: all_arguments.to_owned(),
            mode: ExpansionMode::Batch,
            display: true,
            setlocal_base,
            saved_echo: false,
        }
    }

    /// A frame for a command line; `interactive` selects a line typed at the
    /// prompt.
    pub(crate) fn line(interactive: bool, setlocal_base: usize) -> Self {
        Self {
            kind: if interactive {
                FrameKind::Interactive
            } else {
                FrameKind::Line
            },
            script: Arc::new(Script::default()),
            position: 0,
            arguments: Vec::new(),
            all_arguments: String::new(),
            mode: ExpansionMode::Interactive,
            display: false,
            setlocal_base,
            saved_echo: false,
        }
    }

    /// Whether the frame runs a command line and not a file.
    pub(crate) fn is_line(&self) -> bool {
        matches!(self.kind, FrameKind::Line | FrameKind::Interactive)
    }

    /// Whether the end of the frame undoes its `setlocal` calls.
    pub(crate) fn unwinds_setlocal(&self) -> bool {
        self.kind != FrameKind::Interactive
    }

    /// Moves the arguments from position `from` one place to the left, as
    /// `shift /from` does: `%from` is replaced by `%from+1`. The positions
    /// before `from` and the text of `%*` stay.
    pub(crate) fn shift(&mut self, from: usize) {
        if from < self.arguments.len() {
            self.arguments.remove(from);
        }
    }
}

/// Splits the argument text of a batch file or of `call` into arguments.
///
/// Blanks, `,`, `;` and `=` separate arguments outside double quotes; the
/// quotes stay in the arguments, as `%1` shows them in `cmd.exe`.
pub(crate) fn split_arguments(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    let mut pending = false;
    for c in text.chars() {
        match c {
            '"' => {
                in_quote = !in_quote;
                current.push(c);
                pending = true;
            }
            ' ' | '\t' | ',' | ';' | '=' if !in_quote => {
                if pending {
                    result.push(std::mem::take(&mut current));
                    pending = false;
                }
            }
            _ => {
                current.push(c);
                pending = true;
            }
        }
    }
    if pending {
        result.push(current);
    }
    result
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
