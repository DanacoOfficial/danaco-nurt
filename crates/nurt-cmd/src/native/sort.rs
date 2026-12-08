// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::sort
// Responsibility:   Native replacement of the Windows program sort.exe.
// Dependencies:     text
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacement of the Windows program `sort.exe`.
//!
//! `sort [/R] [/+n] [/M kilobytes] [/L locale] [/REC recordbytes] [file] [/T
//! dir] [/O file]` reads the lines of the file, or of standard input, sorts
//! them and writes them to standard output or to the file of `/O`. The
//! comparison ignores the case of characters and is stable. `/+n` compares the
//! lines from the character `n`, `/R` reverses the order, `/REC` truncates the
//! lines to the given length, `/M` and `/T` are accepted and have no effect
//! because the sort runs in memory, and `/L` accepts only the locale `C`. The
//! exit code is 0 on success and 1 on an error.

use std::io::ErrorKind;
use std::path::PathBuf;

use super::text::{self, Line};
use super::{NativeContext, NativeIo};

const HELP: &str = "Sorts input and writes results to the screen, a file, or another device.

SORT [/R] [/+n] [/M kilobytes] [/L locale] [/REC recordbytes]
  [[drive1:][path1]filename1] [/T [drive2:][path2]]
  [/O [drive3:][path3]filename3]
  /+n         Specifies the character number, n, to begin each comparison.
              /+3 indicates that each comparison should begin at the 3rd
              character in each line. Lines with fewer than n characters
              collate before other lines. By default comparisons start at
              the first character in each line.
  /L[OCALE] locale
              Overrides the system default locale with the specified one.
              The \"C\" locale yields the fastest collating sequence and is
              currently the only alternative. The sort is always
              case insensitive.
  /M[EMORY] kilobytes
              Specifies amount of main memory to use for the sort, in
              kilobytes. The memory size is always constrained to be a
              minimum of 160 kilobytes. If the memory size is specified
              the exact amount will be used for the sort, regardless of
              how much main memory is available.
  /REC[ORD_MAXIMUM] characters
              Specifies the maximum number of characters in a record
              (default 4096, maximum 65535).
  /R[EVERSE]  Reverses the sort order; that is, sorts Z to A,
              then 9 to 0.
  [drive1:][path1]filename1
              Specifies the file to be sorted. If not specified, the
              standard input is sorted.
  /T[EMPORARY] [drive2:][path2]
              Specifies the path of the directory to hold the sort's
              working storage, in case the data does not fit in main
              memory.
  /O[UTPUT] [drive3:][path3]filename3
              Specifies the file where the sorted input is to be stored.
              If not specified, the data is written to the standard
              output.
";

const DEFAULT_RECORD: usize = 4096;
const MAX_RECORD: usize = 65535;

const SYNTAX: &str = "The syntax of the command is incorrect.";
const FILE_NOT_FOUND: &str = "The system cannot find the file specified.";
const PATH_NOT_FOUND: &str = "The system cannot find the path specified.";
const ACCESS_DENIED: &str = "Access is denied.";

/// Parsed command line of `sort`.
struct Options {
    reverse: bool,
    column: usize,
    record: usize,
    input: Option<String>,
    temporary: Option<String>,
    output: Option<String>,
}

/// Result of parsing: the help request or the options.
enum Parsed {
    Help,
    Sort(Options),
}

/// Splits a switch into its upper-case name and the value attached to it, as in
/// `/O:file`, if any.
fn split_switch(argument: &str) -> (String, Option<String>) {
    let body = &argument[1..];
    if body.starts_with('+') {
        return (format!("/{body}"), None);
    }
    match body.find(':') {
        Some(position) => (
            format!("/{}", body[..position].to_ascii_uppercase()),
            Some(body[position + 1..].to_owned()),
        ),
        None => (format!("/{}", body.to_ascii_uppercase()), None),
    }
}

/// Takes the value of a switch: the attached one or the next argument.
fn value_of(attached: Option<String>, rest: &mut std::slice::Iter<'_, String>) -> Option<String> {
    attached.or_else(|| rest.next().cloned())
}

fn parse_number(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn parse(args: &[String]) -> Result<Parsed, String> {
    let mut options = Options {
        reverse: false,
        column: 1,
        record: DEFAULT_RECORD,
        input: None,
        temporary: None,
        output: None,
    };
    let mut rest = args.iter();
    while let Some(argument) = rest.next() {
        if !super::is_switch(argument) {
            if let Some(extra) = options.input.as_ref() {
                return Err(format!("Too many parameters - {extra} {argument}"));
            }
            options.input = Some(argument.clone());
            continue;
        }
        let (name, attached) = split_switch(argument);
        match name.as_str() {
            "/?" => return Ok(Parsed::Help),
            "/R" | "/REVERSE" => options.reverse = true,
            "/M" | "/MEMORY" => {
                let value = value_of(attached, &mut rest).ok_or(SYNTAX)?;
                if parse_number(&value).is_none() {
                    return Err(SYNTAX.to_owned());
                }
            }
            "/L" | "/LOCALE" => {
                let value = value_of(attached, &mut rest).ok_or(SYNTAX)?;
                if value != "C" {
                    return Err(format!("SORT: Invalid locale - {value}"));
                }
            }
            "/REC" | "/RECORD_MAXIMUM" => {
                let value = value_of(attached, &mut rest).ok_or(SYNTAX)?;
                match parse_number(&value) {
                    Some(length) if (1..=MAX_RECORD as u64).contains(&length) => {
                        options.record = num_traits::AsPrimitive::<usize>::as_(length);
                    }
                    _ => return Err(SYNTAX.to_owned()),
                }
            }
            "/T" | "/TEMPORARY" => {
                options.temporary = Some(value_of(attached, &mut rest).ok_or(SYNTAX)?);
            }
            "/O" | "/OUTPUT" => {
                options.output = Some(value_of(attached, &mut rest).ok_or(SYNTAX)?);
            }
            other => match other.strip_prefix("/+").and_then(parse_number) {
                Some(column) if column >= 1 => options.column = num_traits::AsPrimitive::<usize>::as_(column),
                _ => return Err(format!("Invalid switch - {argument}")),
            },
        }
    }
    Ok(Parsed::Sort(options))
}

fn io_message(error: &std::io::Error, missing: &'static str) -> &'static str {
    match error.kind() {
        ErrorKind::NotFound => missing,
        _ => ACCESS_DENIED,
    }
}

/// Comparison key of a line: the characters from `column`, in upper case.
fn key_of(line: &str, column: usize) -> Vec<char> {
    line.chars()
        .skip(column - 1)
        .flat_map(char::to_uppercase)
        .collect()
}

/// Sorts `lines` by the key starting at `column`; the sort is stable.
fn sort_lines(lines: Vec<Line>, options: &Options) -> Vec<String> {
    let mut keyed: Vec<(Vec<char>, String)> = lines
        .into_iter()
        .map(|line| {
            let truncated: String = line.text.chars().take(options.record).collect();
            (key_of(&truncated, options.column), truncated)
        })
        .collect();
    if options.reverse {
        keyed.sort_by(|left, right| right.0.cmp(&left.0));
    } else {
        keyed.sort_by(|left, right| left.0.cmp(&right.0));
    }
    keyed.into_iter().map(|(_, line)| line).collect()
}

/// Runs `sort` with `args`.
pub(crate) fn run(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32 {
    let codepage = ctx.codepage;
    let options = match parse(args) {
        Ok(Parsed::Help) => {
            io.write_text(&text::crlf(HELP), codepage);
            return 0;
        }
        Ok(Parsed::Sort(options)) => options,
        Err(message) => {
            io.write_error(&format!("{message}\r\n"), codepage);
            return 1;
        }
    };
    if let Some(directory) = options.temporary.as_ref()
        && !ctx.cwd.join(directory).is_dir()
    {
        io.write_error(&format!("{PATH_NOT_FOUND}\r\n"), codepage);
        return 1;
    }
    let bytes = match options.input.as_ref() {
        Some(name) => match std::fs::read(ctx.cwd.join(name)) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = io_message(&error, FILE_NOT_FOUND);
                io.write_error(&format!("{message}\r\n"), codepage);
                return 1;
            }
        },
        None => io.read_all(),
    };
    let sorted = sort_lines(text::lines_of(&bytes, codepage), &options);
    let mut content = String::new();
    for line in &sorted {
        content.push_str(line);
        content.push_str("\r\n");
    }
    match options.output.as_ref() {
        Some(name) => {
            let target: PathBuf = ctx.cwd.join(name);
            if let Err(error) = std::fs::write(target, text::encode_output(&content, codepage)) {
                let message = io_message(&error, PATH_NOT_FOUND);
                io.write_error(&format!("{message}\r\n"), codepage);
                return 1;
            }
            0
        }
        None => {
            if io.write_text(&content, codepage) {
                0
            } else {
                1
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
    use crate::native::testing::{Config, Outcome, run, run_in};

    fn sort(args: &[&str], stdin: &str) -> Outcome {
        run(super::run, args, stdin.as_bytes())
    }

    fn sort_in(dir: &std::path::Path, args: &[&str], stdin: &str) -> Outcome {
        run_in(super::run, args, stdin.as_bytes(), dir, &Config::default())
    }

    #[test]
    fn sorts_standard_input() {
        let result = sort(&[], "pear\napple\nfig\n");
        assert_eq!(result.out(), "apple\r\nfig\r\npear\r\n");
        assert_eq!(result.code, 0);
    }

    #[test]
    fn comparison_ignores_case_and_keeps_input_order_of_equals() {
        let result = sort(&[], "b\nB\nA\na\n");
        assert_eq!(result.out(), "A\r\na\r\nb\r\nB\r\n");
    }

    #[test]
    fn reverse_switch_inverts_the_order() {
        let result = sort(&["/R"], "a\nc\nb\n");
        assert_eq!(result.out(), "c\r\nb\r\na\r\n");
        let long = sort(&["/reverse"], "a\nc\nb\n");
        assert_eq!(long.out(), "c\r\nb\r\na\r\n");
    }

    #[test]
    fn column_switch_compares_from_the_given_character() {
        let result = sort(&["/+3"], "xxc\nyyb\nzza\n");
        assert_eq!(result.out(), "zza\r\nyyb\r\nxxc\r\n");
    }

    #[test]
    fn short_lines_collate_before_others_with_column_switch() {
        let result = sort(&["/+3"], "aab\na\naaa\n");
        assert_eq!(result.out(), "a\r\naaa\r\naab\r\n");
    }

    #[test]
    fn crlf_input_is_sorted_without_carriage_returns() {
        let result = sort(&[], "b\r\na\r\n");
        assert_eq!(result.out(), "a\r\nb\r\n");
    }

    #[test]
    fn empty_input_produces_no_output() {
        let result = sort(&[], "");
        assert_eq!(result.out(), "");
        assert_eq!(result.code, 0);
    }

    #[test]
    fn unterminated_last_line_is_sorted() {
        let result = sort(&[], "b\na");
        assert_eq!(result.out(), "a\r\nb\r\n");
    }

    #[test]
    fn sorts_a_file_relative_to_the_current_directory() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("list.txt"), "3\n1\n2\n").unwrap();
        let result = sort_in(dir.path(), &["list.txt"], "");
        assert_eq!(result.out(), "1\r\n2\r\n3\r\n");
        assert_eq!(result.code, 0);
    }

    #[test]
    fn missing_input_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let result = sort_in(dir.path(), &["absent.txt"], "");
        assert_eq!(
            result.err(),
            "The system cannot find the file specified.\r\n"
        );
        assert_eq!(result.out(), "");
        assert_eq!(result.code, 1);
    }

    #[test]
    fn output_switch_writes_the_result_to_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let result = sort_in(dir.path(), &["/O", "out.txt"], "b\na\n");
        assert_eq!(result.out(), "");
        assert_eq!(result.code, 0);
        let written = std::fs::read(dir.path().join("out.txt")).unwrap();
        assert_eq!(written, b"a\r\nb\r\n");
    }

    #[test]
    fn output_may_overwrite_the_input_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("same.txt"), "z\ny\n").unwrap();
        let result = sort_in(dir.path(), &["same.txt", "/O", "same.txt"], "");
        assert_eq!(result.code, 0);
        let written = std::fs::read(dir.path().join("same.txt")).unwrap();
        assert_eq!(written, b"y\r\nz\r\n");
    }

    #[test]
    fn record_switch_truncates_long_lines() {
        let result = sort(&["/REC", "3"], "abcdef\nabcxyz\n");
        assert_eq!(result.out(), "abc\r\nabc\r\n");
    }

    #[test]
    fn memory_and_temporary_switches_are_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let result = sort_in(dir.path(), &["/M", "512", "/T", "."], "b\na\n");
        assert_eq!(result.out(), "a\r\nb\r\n");
        assert_eq!(result.code, 0);
    }

    #[test]
    fn missing_temporary_directory_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let result = sort_in(dir.path(), &["/T", "nowhere"], "a\n");
        assert_eq!(
            result.err(),
            "The system cannot find the path specified.\r\n"
        );
        assert_eq!(result.code, 1);
    }

    #[test]
    fn locale_c_is_accepted_and_others_are_rejected() {
        assert_eq!(sort(&["/L", "C"], "b\na\n").out(), "a\r\nb\r\n");
        let result = sort(&["/L", "pl-PL"], "a\n");
        assert_eq!(result.err(), "SORT: Invalid locale - pl-PL\r\n");
        assert_eq!(result.code, 1);
    }

    #[test]
    fn invalid_switch_and_invalid_number_return_one() {
        let invalid = sort(&["/Z"], "a\n");
        assert_eq!(invalid.err(), "Invalid switch - /Z\r\n");
        assert_eq!(invalid.code, 1);
        let number = sort(&["/M", "many"], "a\n");
        assert_eq!(number.err(), "The syntax of the command is incorrect.\r\n");
        assert_eq!(number.code, 1);
        let zero = sort(&["/+0"], "a\n");
        assert_eq!(zero.code, 1);
    }

    #[test]
    fn missing_switch_value_and_extra_file_return_one() {
        let missing = sort(&["/O"], "a\n");
        assert_eq!(missing.err(), "The syntax of the command is incorrect.\r\n");
        let extra = sort(&["a.txt", "b.txt"], "");
        assert_eq!(extra.err(), "Too many parameters - a.txt b.txt\r\n");
        assert_eq!(extra.code, 1);
    }

    #[test]
    fn help_is_printed_for_question_mark() {
        let result = sort(&["/?"], "");
        assert!(result.out().starts_with(
            "Sorts input and writes results to the screen, a file, or another device.\r\n"
        ));
        assert_eq!(result.code, 0);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
