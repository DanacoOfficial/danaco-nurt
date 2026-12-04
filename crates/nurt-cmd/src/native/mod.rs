// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native
// Responsibility:   Native replacements of Windows console programs run by the batch interpreter.
// Dependencies:     glob, text
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacements of Windows console programs.
//!
//! The interpreter runs the programs of this module in its own process instead
//! of searching the program on `PATH`. Every program has the signature
//! [`NativeProgram`]: it receives the arguments that follow the program name,
//! split with the rules of the Microsoft C runtime ([`split_arguments`]), the
//! execution context and the standard handles, and returns the exit code that
//! the Windows program of the same name returns. Messages and output formats
//! follow the English editions of the Windows programs; every line ends with
//! a carriage return and a line feed.

pub(crate) mod choice;
pub(crate) mod clip;
pub(crate) mod find;
pub(crate) mod findstr;
pub(crate) mod findstr_pattern;
pub(crate) mod glob;
pub(crate) mod more;
pub(crate) mod sort;
pub(crate) mod text;
pub(crate) mod timeout;
pub(crate) mod where_cmd;

use std::io::{Read, Write};
use std::path::Path;

/// Execution context of a native program.
pub(crate) struct NativeContext<'a> {
    /// Current directory of the interpreter; relative paths resolve against it.
    pub(crate) cwd: &'a Path,
    /// Reads an environment variable, ignoring the case of the name.
    pub(crate) env: &'a dyn Fn(&str) -> Option<String>,
    /// Active console code page, used to decode input and encode output.
    pub(crate) codepage: u32,
    /// Whether standard input is the console keyboard.
    pub(crate) stdin_is_console: bool,
    /// Whether standard output is the console screen.
    pub(crate) stdout_is_console: bool,
}

/// Standard handles of a native program.
pub(crate) struct NativeIo<'a> {
    /// Standard input.
    pub(crate) stdin: &'a mut dyn Read,
    /// Standard output.
    pub(crate) stdout: &'a mut dyn Write,
    /// Standard error.
    pub(crate) stderr: &'a mut dyn Write,
}

impl NativeIo<'_> {
    /// Encodes `content` in `codepage`, writes it to standard output and
    /// flushes; returns whether the write succeeded.
    pub(crate) fn write_text(&mut self, content: &str, codepage: u32) -> bool {
        let bytes = text::encode_output(content, codepage);
        self.stdout.write_all(&bytes).is_ok() && self.stdout.flush().is_ok()
    }

    /// Encodes `content` in `codepage`, writes it to standard error and
    /// flushes; returns whether the write succeeded.
    pub(crate) fn write_error(&mut self, content: &str, codepage: u32) -> bool {
        let bytes = text::encode_output(content, codepage);
        self.stderr.write_all(&bytes).is_ok() && self.stderr.flush().is_ok()
    }

    /// Reads standard input to its end; a read error ends the input.
    pub(crate) fn read_all(&mut self) -> Vec<u8> {
        let mut data = Vec::new();
        let _ = self.stdin.read_to_end(&mut data);
        data
    }
}

/// Entry point of a native program: arguments after the program name, context
/// and handles; returns the exit code.
pub(crate) type NativeProgram =
    fn(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32;

/// Native programs sorted by name (lower case, without extension).
pub(crate) const NATIVE_PROGRAMS: &[(&str, NativeProgram)] = &[
    ("choice", choice::run),
    ("clip", clip::run),
    ("find", find::run),
    ("findstr", findstr::run),
    ("more", more::run),
    ("sort", sort::run),
    ("timeout", timeout::run),
    ("where", where_cmd::run),
];

/// Returns the native program for `name`, which may carry the extension `.exe`
/// or `.com`; the case of the name is ignored.
pub(crate) fn lookup(name: &str) -> Option<NativeProgram> {
    let lowered = name.to_lowercase();
    let stem = lowered
        .strip_suffix(".exe")
        .or_else(|| lowered.strip_suffix(".com"))
        .unwrap_or(&lowered);
    NATIVE_PROGRAMS
        .iter()
        .find(|(program, _)| *program == stem)
        .map(|(_, run)| *run)
}

/// Whether `argument` is a switch (`/C`, `/C:text`) rather than an operand.
///
/// Outside Windows an absolute path also starts with a slash: an argument
/// with a second slash before any colon (`/tmp/in.txt`) is a path, while
/// `/C:/tmp/a` stays a switch with a value.
pub(crate) fn is_switch(argument: &str) -> bool {
    let Some(body) = argument.strip_prefix('/') else {
        return false;
    };
    if body.is_empty() {
        return false;
    }
    if cfg!(windows) {
        return true;
    }
    let head = body.split(':').next().unwrap_or_default();
    !head.contains('/')
}

/// Splits `raw` into arguments with the rules of `CommandLineToArgvW` and the
/// Microsoft C runtime.
///
/// Spaces and tabs outside quotes separate arguments. A double quote toggles
/// quoting and is not copied. Backslashes are literal unless a double quote
/// follows them: `2n` backslashes and a quote give `n` backslashes and toggle
/// quoting, `2n+1` backslashes and a quote give `n` backslashes and a literal
/// quote. Inside quotes a pair of quotes gives one literal quote and quoting
/// continues.
pub(crate) fn split_arguments(raw: &str) -> Vec<String> {
    let chars: Vec<char> = raw.chars().collect();
    let length = chars.len();
    let mut arguments = Vec::new();
    let mut index = 0;
    loop {
        while index < length && matches!(chars[index], ' ' | '\t') {
            index += 1;
        }
        if index >= length {
            break;
        }
        let mut current = String::new();
        let mut quoted = false;
        while index < length {
            let character = chars[index];
            if character == '\\' {
                let mut count = 0;
                while index < length && chars[index] == '\\' {
                    count += 1;
                    index += 1;
                }
                if index < length && chars[index] == '"' {
                    current.extend(std::iter::repeat_n('\\', count / 2));
                    if count % 2 == 1 {
                        current.push('"');
                        index += 1;
                    }
                } else {
                    current.extend(std::iter::repeat_n('\\', count));
                }
            } else if character == '"' {
                if quoted && index + 1 < length && chars[index + 1] == '"' {
                    current.push('"');
                    index += 2;
                } else {
                    quoted = !quoted;
                    index += 1;
                }
            } else if !quoted && matches!(character, ' ' | '\t') {
                break;
            } else {
                current.push(character);
                index += 1;
            }
        }
        arguments.push(current);
    }
    arguments
}

#[cfg(test)]
pub(crate) mod testing {
    //! Helpers that run a native program on in-memory handles.

    use std::path::Path;

    use super::{NativeContext, NativeIo, NativeProgram};

    /// Settings of a test run.
    pub(crate) struct Config {
        /// Environment variables.
        pub(crate) env: Vec<(String, String)>,
        /// Console code page.
        pub(crate) codepage: u32,
        /// Standard input is the console.
        pub(crate) stdin_console: bool,
        /// Standard output is the console.
        pub(crate) stdout_console: bool,
    }

    impl Default for Config {
        fn default() -> Self {
            Self {
                env: Vec::new(),
                codepage: 65001,
                stdin_console: false,
                stdout_console: false,
            }
        }
    }

    /// Result of a test run.
    pub(crate) struct Outcome {
        /// Exit code.
        pub(crate) code: i32,
        /// Bytes written to standard output.
        pub(crate) stdout: Vec<u8>,
        /// Bytes written to standard error.
        pub(crate) stderr: Vec<u8>,
    }

    impl Outcome {
        /// Standard output as text.
        pub(crate) fn out(&self) -> String {
            String::from_utf8_lossy(&self.stdout).into_owned()
        }

        /// Standard error as text.
        pub(crate) fn err(&self) -> String {
            String::from_utf8_lossy(&self.stderr).into_owned()
        }
    }

    /// Runs `program` with `args`, `stdin` and `config` in `cwd`.
    pub(crate) fn run_in(
        program: NativeProgram,
        args: &[&str],
        stdin: &[u8],
        cwd: &Path,
        config: &Config,
    ) -> Outcome {
        let owned: Vec<String> = args.iter().map(|argument| (*argument).to_owned()).collect();
        let env = |name: &str| {
            config
                .env
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.clone())
        };
        let context = NativeContext {
            cwd,
            env: &env,
            codepage: config.codepage,
            stdin_is_console: config.stdin_console,
            stdout_is_console: config.stdout_console,
        };
        let mut input: &[u8] = stdin;
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = {
            let mut io = NativeIo {
                stdin: &mut input,
                stdout: &mut out,
                stderr: &mut err,
            };
            program(&owned, &context, &mut io)
        };
        Outcome {
            code,
            stdout: out,
            stderr: err,
        }
    }

    /// Runs `program` with `args` and `stdin` in the current directory with
    /// the default configuration.
    pub(crate) fn run(program: NativeProgram, args: &[&str], stdin: &[u8]) -> Outcome {
        run_in(program, args, stdin, Path::new("."), &Config::default())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
    use super::*;

    fn split(raw: &str) -> Vec<String> {
        split_arguments(raw)
    }

    #[test]
    fn splits_on_spaces() {
        assert_eq!(split("a b c"), ["a", "b", "c"]);
    }

    #[test]
    fn quotes_group_words() {
        assert_eq!(split("\"a b\" c"), ["a b", "c"]);
    }

    #[test]
    fn escaped_quote_is_literal() {
        assert_eq!(split("a\\\"b"), ["a\"b"]);
    }

    #[test]
    fn even_backslashes_before_quote_toggle_quoting() {
        assert_eq!(split("a\\\\\"b c\""), ["a\\b c"]);
    }

    #[test]
    fn odd_backslashes_before_quote_keep_a_literal_quote() {
        assert_eq!(split("a\\\\\\\"b"), ["a\\\"b"]);
    }

    #[test]
    fn doubled_quote_inside_quotes_is_one_quote() {
        assert_eq!(split("\"a\"\"b\""), ["a\"b"]);
    }

    #[test]
    fn empty_quotes_are_an_empty_argument() {
        assert_eq!(split("\"\""), [""]);
    }

    #[test]
    fn surrounding_whitespace_is_ignored() {
        assert_eq!(split("  a   b  "), ["a", "b"]);
    }

    #[test]
    fn backslashes_without_quote_are_literal() {
        assert_eq!(split("C:\\dir\\file"), ["C:\\dir\\file"]);
    }

    #[test]
    fn trailing_backslash_before_quote_escapes_it() {
        assert_eq!(split("\"C:\\dir\\\" x"), ["C:\\dir\" x"]);
    }

    #[test]
    fn tabs_separate_arguments() {
        assert_eq!(split("a\tb"), ["a", "b"]);
    }

    #[test]
    fn option_with_quoted_value_keeps_the_prefix() {
        assert_eq!(split("/C:\"a b\" file"), ["/C:a b", "file"]);
    }

    #[test]
    fn empty_input_has_no_arguments() {
        assert!(split("").is_empty());
    }

    #[test]
    fn lookup_ignores_case_and_extension() {
        assert!(lookup("NOPE.EXE").is_none());
        assert!(lookup("").is_none());
    }

    #[test]
    fn program_table_is_sorted_and_found_by_lookup() {
        let names: Vec<&str> = NATIVE_PROGRAMS.iter().map(|(name, _)| *name).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
        for name in names {
            assert!(lookup(name).is_some());
            assert!(lookup(&format!("{}.EXE", name.to_uppercase())).is_some());
            assert!(lookup(&format!("{name}.com")).is_some());
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
