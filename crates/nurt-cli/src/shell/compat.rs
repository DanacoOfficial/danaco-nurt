// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::compat
// Responsibility:   The one place where a line of POSIX shell text without a translation is handed to the compatibility interpreter.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The one place where a line of POSIX shell text without a translation is
//! handed to the compatibility interpreter.
//!
//! `nurt -c "<line>"` first lets the correction of the language translate a
//! line written for bash or sh into a program (`engine.check`), and starts a
//! simple command directly ([`super::posix::simple_command`]). A line that is
//! neither is shell text with features that only an interpreter of the shell
//! language can run: lists, pipes, redirections, variables, loops.
//!
//! The interpreter of that language is the crate `nurt-shcompat`. It is not
//! connected to this executable yet, so [`run_unhandled`] ends the line with
//! the error [`PENDING`] that names the line. Connecting the crate is the
//! replacement of the body of [`run_unhandled`] and of [`run_script`]; the
//! callers do not change. Neither function starts `/bin/sh`.

use crate::app::CliError;

/// Name of the error that a line without a translation ends with while the
/// compatibility interpreter is not connected.
pub const PENDING: &str = "E_SHCOMPAT_PENDING";

/// The name under which the executable was called: `nurt`, or `sh`, `bash`
/// and the like when it stands in for the shell of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// The executable was called under its own name; a line is read as a
    /// program of the language first.
    Nurt,
    /// The executable was called as `sh`, `bash`, `dash` or `ash`; a line is
    /// shell text.
    Posix,
}

impl Dialect {
    /// The dialect for the name of the program that was started, without its
    /// directory and extension.
    #[must_use]
    pub fn of_program(program: &str) -> Self {
        let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
        let name = name.trim_start_matches('-');
        let name = name.strip_suffix(".exe").unwrap_or(name);
        if matches!(name, "sh" | "bash" | "dash" | "ash") {
            Self::Posix
        } else {
            Self::Nurt
        }
    }
}

/// Runs a line of shell text that has no translation.
///
/// # Errors
///
/// Returns [`PENDING`] until the compatibility interpreter is connected.
pub fn run_unhandled(text: &str) -> Result<u8, CliError> {
    Err(CliError::Failure(format!(
        "{PENDING}: the line is shell text without a translation and waits for the \
         compatibility interpreter, which is not connected to this build: {text}"
    )))
}

/// Runs a shell script file that has no translation.
///
/// # Errors
///
/// Returns [`PENDING`] until the compatibility interpreter is connected.
pub fn run_script(path: &str) -> Result<u8, CliError> {
    Err(CliError::Failure(format!(
        "{PENDING}: the script `{path}` is shell text and waits for the compatibility \
         interpreter, which is not connected to this build; `nurt migrate {path}` translates it"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the dialect follows the name of the program.
    #[test]
    fn the_dialect_follows_the_name_of_the_program() {
        assert_eq!(Dialect::of_program("/bin/sh"), Dialect::Posix);
        assert_eq!(Dialect::of_program("bash"), Dialect::Posix);
        assert_eq!(Dialect::of_program("-bash"), Dialect::Posix);
        assert_eq!(Dialect::of_program("C:\\bin\\sh.exe"), Dialect::Posix);
        assert_eq!(Dialect::of_program("nurt"), Dialect::Nurt);
        assert_eq!(Dialect::of_program("-nurt"), Dialect::Nurt);
        assert_eq!(Dialect::of_program("shell"), Dialect::Nurt);
    }

    /// Covers the case: a line without a translation names the pending interpreter.
    #[test]
    fn a_line_without_a_translation_names_the_pending_interpreter() {
        let Err(CliError::Failure(message)) = run_unhandled("a | b") else {
            panic!("an error is expected");
        };
        assert!(message.starts_with(PENDING), "{message}");
        assert!(message.ends_with("a | b"), "{message}");
        let Err(CliError::Failure(message)) = run_script("/x/y.sh") else {
            panic!("an error is expected");
        };
        assert!(message.contains("/x/y.sh"), "{message}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
