// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::find
// Responsibility:   Native replacement of the Windows program find.exe.
// Dependencies:     glob, text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacement of the Windows program `find.exe`.
//!
//! `find [/V] [/C] [/N] [/I] [/OFF[LINE]] "string" [file...]` prints the lines
//! of the files, or of standard input, that contain the string. Every file
//! report starts with a blank line and the header `---------- NAME` with the
//! name in upper case. The exit code is 0 when a line matched, 1 when none
//! matched and 2 on an error.
//!
//! The arguments arrive split by the rules of the C runtime, so the quotes
//! around the string are already removed; the first argument that is not a
//! switch is the string, and every other argument is a file.

use super::glob::{self, Expanded};
use super::text::{self, Line};
use super::{NativeContext, NativeIo};

const HELP: &str = "Searches for a text string in a file or files.

FIND [/V] [/C] [/N] [/I] [/OFF[LINE]] \"string\" [[drive:][path]filename[ ...]]

  /V         Displays all lines NOT containing the specified string.
  /C         Displays only the count of lines containing the string.
  /N         Displays line numbers with the displayed lines.
  /I         Ignores the case of characters when searching for the string.
  /OFF[LINE] Do not skip files with offline attribute set.
  \"string\"   Specifies the text string to find.
  [drive:][path]filename
             Specifies a file or files to search.

If a path is not specified, FIND searches the text typed at the prompt
or piped from another command.
";

struct Options {
    invert: bool,
    count: bool,
    numbers: bool,
    ignore_case: bool,
}

enum Parsed {
    Help,
    Search {
        options: Options,
        needle: String,
        files: Vec<String>,
    },
}

/// Parses the arguments of the find command.
fn parse(args: &[String]) -> Result<Parsed, &'static str> {
    let mut options = Options {
        invert: false,
        count: false,
        numbers: false,
        ignore_case: false,
    };
    let mut needle: Option<String> = None;
    let mut files = Vec::new();
    for argument in args {
        if super::is_switch(argument) {
            match argument.to_ascii_uppercase().as_str() {
                "/?" => return Ok(Parsed::Help),
                "/V" => options.invert = true,
                "/C" => options.count = true,
                "/N" => options.numbers = true,
                "/I" => options.ignore_case = true,
                "/OFF" | "/OFFLINE" => {}
                _ => return Err("FIND: Invalid switch"),
            }
        } else if needle.is_none() {
            needle = Some(argument.clone());
        } else {
            files.push(argument.clone());
        }
    }
    match needle {
        Some(needle) => Ok(Parsed::Search {
            options,
            needle,
            files,
        }),
        None => Err("FIND: Parameter format not correct"),
    }
}

/// Lines selected by the search with their one-based numbers.
fn select<'a>(lines: &'a [Line], needle: &str, options: &Options) -> Vec<(usize, &'a Line)> {
    let wanted = if options.ignore_case {
        needle.to_lowercase()
    } else {
        needle.to_owned()
    };
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            let contains = if options.ignore_case {
                line.text.to_lowercase().contains(&wanted)
            } else {
                line.text.contains(&wanted)
            };
            contains != options.invert
        })
        .map(|(index, line)| (index + 1, line))
        .collect()
}

/// Text of the report for one source; `name` is `None` for standard input.
fn report(name: Option<&str>, selected: &[(usize, &Line)], options: &Options) -> String {
    if options.count {
        return match name {
            Some(name) => format!("\r\n---------- {name}: {}\r\n", selected.len()),
            None => format!("{}\r\n", selected.len()),
        };
    }
    let mut output = String::new();
    if let Some(name) = name {
        output.push_str(&format!("\r\n---------- {name}\r\n"));
    }
    for (number, line) in selected {
        if options.numbers {
            output.push_str(&format!("[{number}]"));
        }
        output.push_str(&line.text);
        output.push_str("\r\n");
    }
    output
}

/// Expands the file specifications into the files to search.
fn expand_files(ctx: &NativeContext<'_>, specs: &[String]) -> Vec<Result<Expanded, String>> {
    let mut targets = Vec::new();
    for spec in specs {
        let found = glob::expand(ctx.cwd, spec, false, None);
        if found.is_empty() {
            targets.push(Err(spec.clone()));
        } else {
            targets.extend(found.into_iter().map(Ok));
        }
    }
    targets
}

/// Runs `find` with `args`.
pub(crate) fn run(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32 {
    let codepage = ctx.codepage;
    let (options, needle, files) = match parse(args) {
        Ok(Parsed::Help) => {
            io.write_text(&text::crlf(HELP), codepage);
            return 0;
        }
        Ok(Parsed::Search {
            options,
            needle,
            files,
        }) => (options, needle, files),
        Err(message) => {
            io.write_error(&format!("{message}\r\n"), codepage);
            return 2;
        }
    };
    let mut matched = false;
    let mut failed = false;
    if files.is_empty() {
        let lines = text::lines_of(&io.read_all(), codepage);
        let selected = select(&lines, &needle, &options);
        matched = !selected.is_empty();
        io.write_text(&report(None, &selected, &options), codepage);
    }
    for target in expand_files(ctx, &files) {
        match target {
            Ok(file) => match std::fs::read(&file.path) {
                Ok(bytes) => {
                    let lines = text::lines_of(&bytes, codepage);
                    let selected = select(&lines, &needle, &options);
                    matched |= !selected.is_empty();
                    let name = file.display.to_uppercase();
                    io.write_text(&report(Some(&name), &selected, &options), codepage);
                }
                Err(_) => {
                    failed = true;
                    let message = format!("File not found - {}\r\n", file.display.to_uppercase());
                    io.write_error(&message, codepage);
                }
            },
            Err(spec) => {
                failed = true;
                let message = format!("File not found - {}\r\n", spec.to_uppercase());
                io.write_error(&message, codepage);
            }
        }
    }
    if failed {
        2
    } else if matched {
        0
    } else {
        1
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {

    use crate::native::testing::{Config, Outcome, run, run_in};

    /// Runs the find command with the arguments and the input for the tests.
    fn find(args: &[&str], stdin: &str) -> Outcome {
        run(super::run, args, stdin.as_bytes())
    }

    /// Runs the find command in the directory for the tests.
    fn find_in(dir: &std::path::Path, args: &[&str]) -> Outcome {
        run_in(super::run, args, b"", dir, &Config::default())
    }

    /// Covers the case: prints matching lines from standard input.
    #[test]
    fn prints_matching_lines_from_standard_input() {
        let result = find(&["abc"], "xabcx\nnope\nabc\n");
        assert_eq!(result.out(), "xabcx\r\nabc\r\n");
        assert_eq!(result.code, 0);
    }

    /// Covers the case: no match returns one.
    #[test]
    fn no_match_returns_one() {
        let result = find(&["zzz"], "a\nb\n");
        assert_eq!(result.out(), "");
        assert_eq!(result.code, 1);
    }

    /// Covers the case: invert prints non matching lines.
    #[test]
    fn invert_prints_non_matching_lines() {
        let result = find(&["/V", "a"], "a\nb\nc\n");
        assert_eq!(result.out(), "b\r\nc\r\n");
        assert_eq!(result.code, 0);
    }

    /// Covers the case: count prints only the number for standard input.
    #[test]
    fn count_prints_only_the_number_for_standard_input() {
        let result = find(&["/C", "a"], "a\nb\naa\n");
        assert_eq!(result.out(), "2\r\n");
        assert_eq!(result.code, 0);
    }

    /// Covers the case: count of zero returns one.
    #[test]
    fn count_of_zero_returns_one() {
        let result = find(&["/c", "q"], "a\nb\n");
        assert_eq!(result.out(), "0\r\n");
        assert_eq!(result.code, 1);
    }

    /// Covers the case: line numbers count every line.
    #[test]
    fn line_numbers_count_every_line() {
        let result = find(&["/N", "b"], "a\nb\nc\nb\n");
        assert_eq!(result.out(), "[2]b\r\n[4]b\r\n");
    }

    /// Covers the case: ignore case matches any case.
    #[test]
    fn ignore_case_matches_any_case() {
        let result = find(&["/I", "HeLLo"], "hello\nHELLO world\nbye\n");
        assert_eq!(result.out(), "hello\r\nHELLO world\r\n");
        let sensitive = find(&["HeLLo"], "hello\n");
        assert_eq!(sensitive.code, 1);
    }

    /// Covers the case: combined invert count and numbers.
    #[test]
    fn combined_invert_count_and_numbers() {
        let result = find(&["/V", "/C", "/N", "x"], "x\ny\nz\n");
        assert_eq!(result.out(), "2\r\n");
    }

    /// Covers the case: empty string matches every line.
    #[test]
    fn empty_string_matches_every_line() {
        let result = find(&["/C", ""], "a\n\nb\n");
        assert_eq!(result.out(), "3\r\n");
    }

    /// Covers the case: crlf input lines have no carriage return.
    #[test]
    fn crlf_input_lines_have_no_carriage_return() {
        let result = find(&["a"], "a\r\nb\r\n");
        assert_eq!(result.out(), "a\r\n");
    }

    /// Covers the case: file report has header in upper case.
    #[test]
    fn file_report_has_header_in_upper_case() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("log.txt"), "one\ntwo\nthree\n").unwrap();
        let result = find_in(dir.path(), &["t", "log.txt"]);
        assert_eq!(result.out(), "\r\n---------- LOG.TXT\r\ntwo\r\nthree\r\n");
        assert_eq!(result.code, 0);
    }

    /// Covers the case: file count report names the file.
    #[test]
    fn file_count_report_names_the_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "x\nx\ny\n").unwrap();
        let result = find_in(dir.path(), &["/C", "x", "a.txt"]);
        assert_eq!(result.out(), "\r\n---------- A.TXT: 2\r\n");
    }

    /// Covers the case: several files and wildcards are reported in order.
    #[test]
    fn several_files_and_wildcards_are_reported_in_order() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "k\n").unwrap();
        std::fs::write(dir.path().join("b.txt"), "k\n").unwrap();
        let result = find_in(dir.path(), &["k", "*.txt"]);
        assert_eq!(
            result.out(),
            "\r\n---------- A.TXT\r\nk\r\n\r\n---------- B.TXT\r\nk\r\n"
        );
    }

    /// Covers the case: missing file is reported and returns two.
    #[test]
    fn missing_file_is_reported_and_returns_two() {
        let dir = tempfile::tempdir().unwrap();
        let result = find_in(dir.path(), &["x", "missing.txt"]);
        assert_eq!(result.err(), "File not found - MISSING.TXT\r\n");
        assert_eq!(result.out(), "");
        assert_eq!(result.code, 2);
    }

    /// Covers the case: missing string is a parameter error.
    #[test]
    fn missing_string_is_a_parameter_error() {
        let result = find(&[], "");
        assert_eq!(result.err(), "FIND: Parameter format not correct\r\n");
        assert_eq!(result.code, 2);
    }

    /// Covers the case: unknown switch is rejected.
    #[test]
    fn unknown_switch_is_rejected() {
        let result = find(&["/Z", "x"], "x\n");
        assert_eq!(result.err(), "FIND: Invalid switch\r\n");
        assert_eq!(result.code, 2);
    }

    /// Covers the case: offline switch is accepted.
    #[test]
    fn offline_switch_is_accepted() {
        let result = find(&["/OFF", "/offline", "a"], "a\n");
        assert_eq!(result.out(), "a\r\n");
    }

    /// Covers the case: help describes the syntax.
    #[test]
    fn help_describes_the_syntax() {
        let result = find(&["/?"], "");
        assert!(
            result
                .out()
                .starts_with("Searches for a text string in a file or files.\r\n")
        );
        assert_eq!(result.code, 0);
    }

    /// Covers the case: utf16 input is decoded.
    #[test]
    fn utf16_input_is_decoded() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "alpha\r\nbeta\r\n".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let result = run(super::run, &["beta"], &bytes);
        assert_eq!(result.out(), "beta\r\n");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
