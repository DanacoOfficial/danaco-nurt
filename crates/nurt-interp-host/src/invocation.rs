// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-interp-host::invocation
// Responsibility:   Record of one start of a compatibility interpreter.
// Dependencies:     os, personality
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Record of one start of a compatibility interpreter.

use std::ffi::OsString;

use crate::os;
use crate::personality::Personality;

/// First argument of the debugger entry of the option "replace cmd.exe".
pub const IFEO_ENTRY: &str = "cmd-ifeo";

/// One start of a compatibility interpreter.
#[derive(Clone, Debug)]
pub struct Invocation {
    /// Selected interpreter.
    pub personality: Personality,
    /// `argv[0]` exactly as received.
    pub program: OsString,
    /// Arguments after `argv[0]`, unchanged (on Windows also the raw command line in `raw_command_line`).
    pub args: Vec<OsString>,
    /// Windows: the command line from `GetCommandLineW` without `argv[0]`; `None` elsewhere.
    pub raw_command_line: Option<OsString>,
}

impl Invocation {
    /// Builds the record from the whole argument vector (`argv[0]` first), the
    /// value of [`crate::PERSONALITY_VARIABLE`] and the raw command line.
    ///
    /// A missing `argv[0]` is an empty name.
    pub fn from_arguments<I>(
        arguments: I,
        overriding: Option<OsString>,
        raw_command_line: Option<OsString>,
    ) -> Invocation
    where
        I: IntoIterator<Item = OsString>,
    {
        let mut arguments = arguments.into_iter();
        let program = arguments.next().unwrap_or_default();
        let personality = Personality::select(&program, overriding.as_deref());
        Invocation {
            personality,
            program,
            args: arguments.collect(),
            raw_command_line,
        }
    }

    /// Builds the record of the running process from `std::env::args_os`, the
    /// environment variable [`crate::PERSONALITY_VARIABLE`] and, on Windows,
    /// `GetCommandLineW`.
    ///
    /// The variable is removed from the environment of the process after it is
    /// read, so that programs the interpreter starts are not redirected to the
    /// same interpreter. Call it first in `main`, before any thread starts.
    pub fn from_process() -> Invocation {
        Invocation::from_arguments(
            std::env::args_os(),
            os::take_personality_variable(),
            os::raw_command_line(),
        )
    }

    /// The invocation of the subcommand `nurt <name> <arguments>`.
    ///
    /// Applies only to an invocation of [`Personality::Nurt`] whose first
    /// argument equals exactly the canonical name of an interpreter other than
    /// `nurt`. The result has that personality, the name as `program`, the
    /// arguments that follow it and, on Windows, the raw command line without
    /// the name. Any other invocation gives `None`.
    ///
    /// The hidden form `nurt cmd-ifeo <image> <arguments>` is the debugger
    /// entry of the Windows option "replace cmd.exe" (Image File Execution
    /// Options): Windows passes the path of the image it was asked to start as
    /// the first argument. The result is the personality [`Personality::Cmd`]
    /// without that path, so `<arguments>` are the arguments of the original
    /// call of `cmd.exe`.
    pub fn subcommand_form(&self) -> Option<Invocation> {
        if self.personality != Personality::Nurt {
            return None;
        }
        let first = self.args.first()?;
        if first == IFEO_ENTRY {
            return Some(Invocation {
                personality: Personality::Cmd,
                program: OsString::from(Personality::Cmd.name()),
                args: self.args.iter().skip(2).cloned().collect(),
                raw_command_line: self
                    .raw_command_line
                    .as_deref()
                    .map(|raw| shift_path(&shift_raw(raw))),
            });
        }
        let personality = Personality::from_name(first)
            .filter(|personality| *personality != Personality::Nurt)?;
        Some(Invocation {
            personality,
            program: first.clone(),
            args: self.args.get(1..).unwrap_or_default().to_vec(),
            raw_command_line: self.raw_command_line.as_deref().map(shift_raw),
        })
    }
}

/// Returns the raw command line without its first word.
#[cfg(windows)]
fn shift_raw(raw: &std::ffi::OsStr) -> OsString {
    crate::command_line::strip_first_word(raw)
}

/// Returns the raw command line unchanged, because only Windows has one.
#[cfg(not(windows))]
fn shift_raw(raw: &std::ffi::OsStr) -> OsString {
    raw.to_owned()
}

/// Removes the image path, which Windows writes unquoted when the caller did.
#[cfg(windows)]
fn shift_path(raw: &std::ffi::OsStr) -> OsString {
    crate::command_line::strip_first_path(raw)
}

/// Returns the raw command line unchanged, because only Windows writes the image path unquoted.
#[cfg(not(windows))]
fn shift_path(raw: &std::ffi::OsStr) -> OsString {
    raw.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Converts the words to operating system strings.
    fn os_strings(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    /// Covers the case: program and arguments are kept unchanged.
    #[test]
    fn program_and_arguments_are_kept_unchanged() {
        let invocation =
            Invocation::from_arguments(os_strings(&["/bin/sh", "-c", "echo hi"]), None, None);
        assert_eq!(invocation.personality, Personality::Sh);
        assert_eq!(invocation.program, OsString::from("/bin/sh"));
        assert_eq!(invocation.args, os_strings(&["-c", "echo hi"]));
        assert!(invocation.raw_command_line.is_none());
    }

    /// Covers the case: override selects the personality of the nurt executable.
    #[test]
    fn override_selects_the_personality_of_the_nurt_executable() {
        let invocation = Invocation::from_arguments(
            os_strings(&["/opt/nurt/nurt", "-e", "1"]),
            Some(OsString::from("node")),
            None,
        );
        assert_eq!(invocation.personality, Personality::Node);
        assert_eq!(invocation.program, OsString::from("/opt/nurt/nurt"));
        assert_eq!(invocation.args, os_strings(&["-e", "1"]));
    }

    /// Covers the case: empty override falls back to the program name.
    #[test]
    fn empty_override_falls_back_to_the_program_name() {
        let invocation = Invocation::from_arguments(
            os_strings(&["cmd.exe", "/c"]),
            Some(OsString::new()),
            Some(OsString::from("/c")),
        );
        assert_eq!(invocation.personality, Personality::Cmd);
        assert_eq!(invocation.raw_command_line, Some(OsString::from("/c")));
    }

    /// Covers the case: subcommand form selects the interpreter named by the first argument.
    #[test]
    fn subcommand_form_selects_the_interpreter_named_by_the_first_argument() {
        let invocation =
            Invocation::from_arguments(os_strings(&["nurt", "bash", "-c", "echo hi"]), None, None);
        let inner = invocation.subcommand_form().unwrap();
        assert_eq!(inner.personality, Personality::Bash);
        assert_eq!(inner.program, OsString::from("bash"));
        assert_eq!(inner.args, os_strings(&["-c", "echo hi"]));
        for name in ["sh", "cmd", "pwsh", "node", "npm", "npx"] {
            let invocation = Invocation::from_arguments(os_strings(&["nurt", name]), None, None);
            assert_eq!(
                invocation.subcommand_form().unwrap().personality.name(),
                name
            );
        }
    }

    /// Covers the case: ifeo entry selects cmd without the image path.
    #[test]
    fn ifeo_entry_selects_cmd_without_the_image_path() {
        let invocation = Invocation::from_arguments(
            os_strings(&[
                "C:\\Program Files\\Nurt\\nurt.exe",
                "cmd-ifeo",
                "C:\\Windows\\System32\\cmd.exe",
                "/c",
                "echo hi",
            ]),
            None,
            None,
        );
        let inner = invocation.subcommand_form().unwrap();
        assert_eq!(inner.personality, Personality::Cmd);
        assert_eq!(inner.program, OsString::from("cmd"));
        assert_eq!(inner.args, os_strings(&["/c", "echo hi"]));
    }

    /// Covers the case: ifeo entry without arguments gives an empty argument list.
    #[test]
    fn ifeo_entry_without_arguments_gives_an_empty_argument_list() {
        let invocation = Invocation::from_arguments(
            os_strings(&["nurt.exe", "cmd-ifeo", "C:\\Windows\\System32\\cmd.exe"]),
            None,
            None,
        );
        assert!(invocation.subcommand_form().unwrap().args.is_empty());
        let bare = Invocation::from_arguments(os_strings(&["nurt.exe", "cmd-ifeo"]), None, None);
        assert!(bare.subcommand_form().unwrap().args.is_empty());
    }

    /// Covers the case: ifeo entry drops two words of the raw command line.
    #[cfg(windows)]
    #[test]
    fn ifeo_entry_drops_two_words_of_the_raw_command_line() {
        let invocation = Invocation::from_arguments(
            os_strings(&[
                "nurt.exe",
                "cmd-ifeo",
                "C:\\Windows\\System32\\cmd.exe",
                "/c",
            ]),
            None,
            Some(OsString::from(
                "cmd-ifeo \"C:\\Windows\\System32\\cmd.exe\" /c  dir",
            )),
        );
        let inner = invocation.subcommand_form().unwrap();
        assert_eq!(inner.raw_command_line, Some(OsString::from("/c  dir")));
    }

    /// Covers the case: subcommand form ignores other first arguments.
    #[test]
    fn subcommand_form_ignores_other_first_arguments() {
        for words in [
            &["nurt"][..],
            &["nurt", "nurt"],
            &["nurt", "find", "/"],
            &["nurt", "BASH"],
            &["nurt", "powershell"],
            &["nurt", "dash"],
        ] {
            let invocation = Invocation::from_arguments(os_strings(words), None, None);
            assert!(invocation.subcommand_form().is_none(), "{words:?}");
        }
    }

    /// Covers the case: subcommand form does not apply to an interpreter personality.
    #[test]
    fn subcommand_form_does_not_apply_to_an_interpreter_personality() {
        let invocation = Invocation::from_arguments(os_strings(&["sh", "bash"]), None, None);
        assert!(invocation.subcommand_form().is_none());
    }

    /// Covers the case: missing program name is empty and selects nurt.
    #[test]
    fn missing_program_name_is_empty_and_selects_nurt() {
        let invocation = Invocation::from_arguments(Vec::new(), None, None);
        assert_eq!(invocation.personality, Personality::Nurt);
        assert!(invocation.program.is_empty());
        assert!(invocation.args.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
