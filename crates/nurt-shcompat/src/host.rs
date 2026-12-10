// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::host
// Responsibility:   The entry point that the executable calls when it runs as sh or bash.
// Dependencies:     api, cli, dialect, nurt-interp-host
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The entry point that the executable calls when it runs as `sh` or `bash`.

use std::io::Write;

use nurt_interp_host::{Invocation, Personality};

use crate::api::execute_in_process;
use crate::cli::{CommandLine, parse_command_line};
use crate::dialect::Dialect;

/// Status of a call that names no shell or has an invalid command line.
const USAGE_STATUS: i32 = 2;

/// Returns the dialect of the personality.
fn dialect_of(personality: Personality) -> Option<Dialect> {
    match personality {
        Personality::Sh => Some(Dialect::Sh),
        Personality::Bash => Some(Dialect::Bash),
        _ => None,
    }
}

/// Returns the note that a report carries for a run of the invocation:
/// `compat: sh` for the personality `Sh` and `compat: bash` for `Bash`; any
/// other personality is not run by this crate and returns `None`.
///
/// # Examples
///
/// ```
/// use nurt_interp_host::{Invocation, Personality};
/// use nurt_shcompat::compat_label;
///
/// let invocation = Invocation::from_arguments(["/bin/bash".into()], None, None);
/// assert_eq!(invocation.personality, Personality::Bash);
/// assert_eq!(compat_label(&invocation), Some("compat: bash"));
/// ```
/// The example shows the use of `compat_label`.
#[must_use]
pub fn compat_label(invocation: &Invocation) -> Option<&'static str> {
    dialect_of(invocation.personality).map(Dialect::compat_label)
}

/// Runs the shell that the invocation selects and returns the exit status of
/// the process.
///
/// The personality `Sh` runs the dialect `sh` and `Bash` runs the dialect
/// `bash`. The arguments are those of the shell: `-c`, `-s`, `-i`, `-l`, the
/// options of `set`, `--norc` and the others that [`parse_command_line`]
/// reads; a program name that begins with `-` makes a login shell. The call
/// runs in the current process, on its standard descriptors, as
/// [`execute_in_process`] does, so the caller must be single-threaded and must
/// end the process with the returned status. Another personality, an invalid
/// option or a missing argument prints a message to standard error and returns
/// 2.
#[must_use]
pub fn run(invocation: Invocation) -> i32 {
    let Some(dialect) = dialect_of(invocation.personality) else {
        writeln!(
            std::io::stderr(),
            "{}: this interpreter runs sh and bash only",
            invocation.personality.name()
        )
        .ok();
        return USAGE_STATUS;
    };
    let program = invocation.program.to_string_lossy().into_owned();
    let arguments: Vec<String> = invocation
        .args
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    match parse_command_line(dialect, &program, &arguments) {
        Ok(CommandLine::Run(request)) => execute_in_process(&request),
        Ok(CommandLine::Print { text, status }) => {
            std::io::stdout().write_all(text.as_bytes()).ok();
            std::io::stdout().flush().ok();
            status
        }
        Err(message) => {
            writeln!(std::io::stderr(), "{}: {message}", dialect.as_str()).ok();
            USAGE_STATUS
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{compat_label, dialect_of, run};
    use crate::dialect::Dialect;
    use nurt_interp_host::{Invocation, Personality};

    /// Builds the invocation from the words for the tests.
    fn invocation(words: &[&str]) -> Invocation {
        Invocation::from_arguments(words.iter().map(OsString::from), None, None)
    }

    /// Covers the case: personalities select the dialects.
    #[test]
    fn personalities_select_the_dialects() {
        assert_eq!(dialect_of(Personality::Sh), Some(Dialect::Sh));
        assert_eq!(dialect_of(Personality::Bash), Some(Dialect::Bash));
        assert_eq!(dialect_of(Personality::Cmd), None);
        assert_eq!(dialect_of(Personality::Nurt), None);
    }

    /// Covers the case: the report note follows the personality.
    #[test]
    fn the_report_note_follows_the_personality() {
        assert_eq!(compat_label(&invocation(&["sh"])), Some("compat: sh"));
        assert_eq!(compat_label(&invocation(&["dash"])), Some("compat: sh"));
        assert_eq!(
            compat_label(&invocation(&["/bin/bash"])),
            Some("compat: bash")
        );
        assert_eq!(compat_label(&invocation(&["pwsh"])), None);
    }

    /// Covers the case: a foreign personality is refused.
    #[test]
    fn a_foreign_personality_is_refused() {
        assert_eq!(run(invocation(&["cmd", "/c", "echo"])), 2);
    }

    /// Covers the case: an invalid option ends with the usage status.
    #[test]
    fn an_invalid_option_ends_with_the_usage_status() {
        assert_eq!(run(invocation(&["bash", "--no-such-option"])), 2);
    }

    /// Covers the case: version and help end with zero.
    #[test]
    fn version_and_help_end_with_zero() {
        assert_eq!(run(invocation(&["bash", "--version"])), 0);
        assert_eq!(run(invocation(&["sh", "--help"])), 0);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
