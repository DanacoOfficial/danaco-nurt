// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::host
// Responsibility:   The host user interface of the console: streams, input, width and ANSI.
// Dependencies:     nurt_ps_runtime, crossterm
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The host of the console, `$Host` of the session.
//!
//! Output, information, warning, verbose and debug text goes to the standard
//! output and error text to the standard error, as `pwsh` does; progress is
//! not written. With the output format XML the error stream is written as
//! CLIXML.

use std::io::{BufRead, IsTerminal, Write};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal;
use nurt_ps_runtime::{HostStream, PsHost};

use crate::clixml;

/// Width used outside a terminal.
const DEFAULT_WIDTH: usize = 120;

/// Writes text to the standard output; a closed pipe is not an error of the
/// script.
pub(crate) fn write_stdout(text: &str) {
    let mut out = std::io::stdout().lock();
    out.write_all(text.as_bytes()).ok();
    out.flush().ok();
}

/// Writes text to the standard error.
pub(crate) fn write_stderr(text: &str) {
    let mut out = std::io::stderr().lock();
    out.write_all(text.as_bytes()).ok();
    out.flush().ok();
}

/// The host of the console.
pub(crate) struct ConsoleHost {
    /// Error text is written as CLIXML.
    xml_errors: bool,
    /// `-NonInteractive`.
    non_interactive: bool,
    /// The standard input is a terminal.
    stdin_terminal: bool,
    /// The standard output is a terminal.
    stdout_terminal: bool,
}

impl ConsoleHost {
    /// A host for the streams of this process.
    pub(crate) fn new(xml_errors: bool, non_interactive: bool) -> ConsoleHost {
        ConsoleHost {
            xml_errors,
            non_interactive,
            stdin_terminal: std::io::stdin().is_terminal(),
            stdout_terminal: std::io::stdout().is_terminal(),
        }
    }

    /// Reads one line of the standard input without its line break.
    fn read_plain(prompt: Option<&str>) -> Option<String> {
        if let Some(text) = prompt {
            write_stdout(text);
        }
        let mut line = String::new();
        match std::io::stdin().lock().read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => {
                while line.ends_with('\n') || line.ends_with('\r') {
                    line.pop();
                }
                Some(line)
            }
        }
    }

    /// Reads a line from the terminal without echo.
    fn read_hidden() -> Option<String> {
        terminal::enable_raw_mode().ok()?;
        let mut text = String::new();
        let result = loop {
            match event::read() {
                Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => match key.code {
                    KeyCode::Enter => break Some(text),
                    KeyCode::Backspace => {
                        text.pop();
                    }
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        break None;
                    }
                    KeyCode::Char(character) => text.push(character),
                    _ => {}
                },
                Ok(_) => {}
                Err(_) => break None,
            }
        };
        terminal::disable_raw_mode().ok();
        write_stdout("\n");
        result
    }
}

impl PsHost for ConsoleHost {
    /// Returns the name of the host.
    fn name(&self) -> &str {
        "ConsoleHost"
    }

    /// Writes the text to the stream of the host.
    fn write(&mut self, stream: HostStream, text: &str) {
        match stream {
            HostStream::Output
            | HostStream::Information
            | HostStream::Warning
            | HostStream::Verbose
            | HostStream::Debug => write_stdout(text),
            HostStream::Error => {
                if self.xml_errors {
                    write_stderr(&clixml::error_document(text));
                } else {
                    write_stderr(text);
                }
            }
            HostStream::Progress => {}
        }
    }

    /// Reads a line after showing the prompt.
    fn read_line(&mut self, prompt: Option<&str>) -> Option<String> {
        ConsoleHost::read_plain(prompt)
    }

    /// Reads a line without echo when the input is a terminal, otherwise reads it plainly.
    fn read_line_secure(&mut self, prompt: Option<&str>) -> Option<String> {
        if self.stdin_terminal {
            if let Some(text) = prompt {
                write_stdout(text);
            }
            ConsoleHost::read_hidden()
        } else {
            ConsoleHost::read_plain(prompt)
        }
    }

    /// Returns the width of the terminal, or the default width when the output is not a terminal.
    fn width(&self) -> usize {
        if !self.stdout_terminal {
            return DEFAULT_WIDTH;
        }
        if let Ok((columns, _)) = terminal::size()
            && columns > 0
        {
            return usize::from(columns);
        }
        std::env::var("COLUMNS")
            .ok()
            .and_then(|text| text.trim().parse::<usize>().ok())
            .filter(|columns| *columns > 0)
            .unwrap_or(DEFAULT_WIDTH)
    }

    /// Reports whether the input and the output are terminals and the host is not set to non-interactive.
    fn is_interactive(&self) -> bool {
        self.stdin_terminal && self.stdout_terminal && !self.non_interactive
    }

    /// Reports whether the output is a terminal and the variable `NO_COLOR` is not set.
    fn supports_ansi(&self) -> bool {
        self.stdout_terminal && std::env::var_os("NO_COLOR").is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a host that is not a terminal is not interactive.
    #[test]
    fn a_host_that_is_not_a_terminal_is_not_interactive() {
        let host = ConsoleHost {
            xml_errors: false,
            non_interactive: false,
            stdin_terminal: false,
            stdout_terminal: true,
        };
        assert!(!host.is_interactive());
    }

    /// Covers the case: non interactive overrides the terminal.
    #[test]
    fn non_interactive_overrides_the_terminal() {
        let host = ConsoleHost {
            xml_errors: false,
            non_interactive: true,
            stdin_terminal: true,
            stdout_terminal: true,
        };
        assert!(!host.is_interactive());
    }

    /// Covers the case: the width outside a terminal is 120.
    #[test]
    fn the_width_outside_a_terminal_is_120() {
        let host = ConsoleHost {
            xml_errors: false,
            non_interactive: false,
            stdin_terminal: false,
            stdout_terminal: false,
        };
        assert_eq!(host.width(), 120);
        assert!(!host.supports_ansi());
    }

    /// Covers the case: the name is console host.
    #[test]
    fn the_name_is_console_host() {
        let host = ConsoleHost::new(false, false);
        assert_eq!(host.name(), "ConsoleHost");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
