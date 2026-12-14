// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::findstr
// Responsibility:   Native replacement of the Windows program findstr.exe.
// Dependencies:     findstr_pattern, glob, text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacement of the Windows program `findstr.exe`.
//!
//! `findstr [options] [/C:string | /G:file | strings] [files]` prints the lines
//! of the files, or of standard input, that match the search strings. Without
//! `/C:` and `/G:` the first argument that is not a switch holds the search
//! strings, separated by spaces, and each of them is an alternative. The
//! strings are expressions as in `/R` unless `/L` is given. Switches can be
//! combined (`/IN`). The exit code is 0 when a line matched, 1 when none
//! matched and 2 on an error.

use super::findstr_pattern::Pattern;
use super::glob::{self, Expanded};
use super::text::{self, Line};
use super::{NativeContext, NativeIo};

const HELP: &str = "Searches for strings in files.

FINDSTR [/B] [/E] [/L] [/R] [/S] [/I] [/X] [/V] [/N] [/M] [/O] [/P] [/F:file]
        [/C:string] [/G:file] [/D:dir list] [/A:color attributes] [/OFF[LINE]]
        strings [[drive:][path]filename[ ...]]

  /B         Matches pattern if at the beginning of a line.
  /E         Matches pattern if at the end of a line.
  /L         Uses search strings literally.
  /R         Uses search strings as regular expressions.
  /S         Searches for matching files in the current directory and all
             subdirectories.
  /I         Specifies that the search is not to be case-sensitive.
  /X         Prints lines that match exactly and entirely.
  /V         Prints only lines that do not contain a match.
  /N         Prints the line number before each line that matches.
  /M         Prints only the filename if a file contains a match.
  /O         Prints character offset before each matching line.
  /P         Skip files with non-printable characters.
  /OFF[LINE] Do not skip files with offline attribute set.
  /A:attr    Specifies color attribute with two hex digits.
  /F:file    Reads file list from the specified file(/ stands for console).
  /C:string  Uses specified string as a literal search string.
  /G:file    Gets search strings from the specified file(/ stands for console).
  /D:dir     Search a semicolon delimited list of directories
  strings    Text to be searched for.
  [drive:][path]filename
             Specifies a file or files to search.

Use spaces to separate multiple search strings unless the argument is prefixed
with /C.
";

const BAD_COMMAND_LINE: &str = "FINDSTR: Bad command line";

/// Switches and values of one command line.
#[derive(Default)]
struct Options {
    begin: bool,
    end: bool,
    literal: bool,
    recursive: bool,
    ignore_case: bool,
    exact: bool,
    invert: bool,
    numbers: bool,
    only_names: bool,
    offsets: bool,
    printable_only: bool,
    strings: Vec<String>,
    strings_file: Option<String>,
    files_file: Option<String>,
    dirs: Vec<String>,
    operands: Vec<String>,
}

enum Parsed {
    Help,
    Search(Options),
}

/// Applies the switch `body` (the text after the slash) to `options`; returns
/// whether it is the help switch.
fn apply_switch(body: &str, options: &mut Options) -> Result<bool, &'static str> {
    if body == "?" {
        return Ok(true);
    }
    let upper = body.to_ascii_uppercase();
    if upper == "OFF" || upper == "OFFLINE" {
        return Ok(false);
    }
    for (index, character) in body.char_indices() {
        match character.to_ascii_uppercase() {
            'B' => options.begin = true,
            'E' => options.end = true,
            'L' => options.literal = true,
            'R' => options.literal = false,
            'S' => options.recursive = true,
            'I' => options.ignore_case = true,
            'X' => options.exact = true,
            'V' => options.invert = true,
            'N' => options.numbers = true,
            'M' => options.only_names = true,
            'O' => options.offsets = true,
            'P' => options.printable_only = true,
            'C' | 'G' | 'F' | 'D' | 'A' => {
                let value = body[index + 1..]
                    .strip_prefix(':')
                    .ok_or(BAD_COMMAND_LINE)?;
                store_value(character.to_ascii_uppercase(), value, options)?;
                return Ok(false);
            }
            _ => return Err(BAD_COMMAND_LINE),
        }
    }
    Ok(false)
}

/// Stores the value of the option of the kind.
fn store_value(kind: char, value: &str, options: &mut Options) -> Result<(), &'static str> {
    match kind {
        'C' => options.strings.push(value.to_owned()),
        'G' => options.strings_file = Some(value.to_owned()),
        'F' => options.files_file = Some(value.to_owned()),
        'D' => options.dirs.extend(
            value
                .split(';')
                .filter(|dir| !dir.is_empty())
                .map(str::to_owned),
        ),
        _ => {
            let valid =
                (1..=2).contains(&value.len()) && value.chars().all(|c| c.is_ascii_hexdigit());
            if !valid {
                return Err(BAD_COMMAND_LINE);
            }
        }
    }
    Ok(())
}

/// Parses the arguments of the findstr command.
fn parse(args: &[String]) -> Result<Parsed, &'static str> {
    let mut options = Options::default();
    for argument in args {
        match argument.strip_prefix('/') {
            Some(body) if super::is_switch(argument) => {
                if apply_switch(body, &mut options)? {
                    return Ok(Parsed::Help);
                }
            }
            _ => options.operands.push(argument.clone()),
        }
    }
    Ok(Parsed::Search(options))
}

/// Reads the file `name` relative to the current directory.
fn read_named(ctx: &NativeContext<'_>, name: &str) -> Result<Vec<u8>, String> {
    std::fs::read(glob::resolve(ctx.cwd, name)).map_err(|_| format!("FINDSTR: Cannot open {name}"))
}

/// Source of the lines of a list file: the file `name`, or standard input for
/// the name `/`.
fn read_list(
    ctx: &NativeContext<'_>,
    io: &mut NativeIo<'_>,
    name: &str,
) -> Result<Vec<String>, String> {
    let bytes = if name == "/" {
        io.read_all()
    } else {
        read_named(ctx, name)?
    };
    Ok(text::lines_of(&bytes, ctx.codepage)
        .into_iter()
        .map(|line| line.text)
        .collect())
}

/// Search strings and file specifications resolved from the command line.
struct Plan {
    strings: Vec<String>,
    specs: Vec<String>,
}

/// Resolves where the search strings and the file specifications come from.
fn plan(options: &Options, ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> Result<Plan, String> {
    let mut strings = options.strings.clone();
    let mut operands = options.operands.iter();
    if let Some(name) = &options.strings_file {
        strings.extend(
            read_list(ctx, io, name)?
                .into_iter()
                .filter(|text| !text.is_empty()),
        );
    } else if strings.is_empty() {
        let first = operands.next().ok_or(BAD_COMMAND_LINE)?;
        strings.extend(
            first
                .split(' ')
                .filter(|word| !word.is_empty())
                .map(str::to_owned),
        );
    }
    if strings.is_empty() || strings.iter().any(String::is_empty) {
        return Err(BAD_COMMAND_LINE.to_owned());
    }
    let mut specs: Vec<String> = operands.cloned().collect();
    if let Some(name) = &options.files_file {
        specs.extend(
            read_list(ctx, io, name)?
                .into_iter()
                .map(|line| line.trim().to_owned())
                .filter(|line| !line.is_empty()),
        );
    }
    Ok(Plan { strings, specs })
}

/// Compiles the search strings according to the switches.
fn build_patterns(options: &Options, strings: &[String]) -> Vec<Pattern> {
    let begin = options.begin || options.exact;
    let end = options.end || options.exact;
    strings
        .iter()
        .map(|text| {
            let pattern = if options.literal {
                Pattern::literal(text, options.ignore_case)
            } else {
                Pattern::regex(text, options.ignore_case)
            };
            pattern.anchored(begin, end)
        })
        .collect()
}

/// A file to search, or the specification that matched no file.
enum Target {
    Found(Expanded),
    Missing(String),
}

/// Expands the file specifications, honouring `/S` and `/D`.
fn expand_targets(ctx: &NativeContext<'_>, options: &Options, specs: &[String]) -> Vec<Target> {
    let wildcard = vec!["*".to_owned()];
    let specs = if specs.is_empty() {
        wildcard.as_slice()
    } else {
        specs
    };
    let roots: Vec<Option<&str>> = if options.dirs.is_empty() {
        vec![None]
    } else {
        options.dirs.iter().map(|dir| Some(dir.as_str())).collect()
    };
    let mut targets = Vec::new();
    for spec in specs {
        for root in &roots {
            let found = glob::expand(ctx.cwd, spec, options.recursive, *root);
            if found.is_empty() {
                if !options.recursive {
                    targets.push(Target::Missing(spec.clone()));
                }
            } else {
                targets.extend(found.into_iter().map(Target::Found));
            }
        }
    }
    targets
}

/// Whether `bytes` hold characters that findstr treats as non-printable.
fn has_unprintable(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return false;
    }
    bytes
        .iter()
        .any(|&byte| byte < 0x20 && !matches!(byte, b'\t' | b'\n' | b'\r' | 0x0C | 0x1A))
}

/// Searches one source and writes its report; returns whether a line matched.
fn scan(
    name: Option<&str>,
    bytes: &[u8],
    patterns: &[Pattern],
    options: &Options,
    prefix: bool,
    ctx: &NativeContext<'_>,
    io: &mut NativeIo<'_>,
) -> bool {
    if options.printable_only && has_unprintable(bytes) {
        return false;
    }
    let lines: Vec<Line> = text::lines_of(bytes, ctx.codepage);
    let mut report = String::new();
    let mut matched = false;
    for (index, line) in lines.iter().enumerate() {
        let hit = patterns.iter().any(|pattern| pattern.is_match(&line.text));
        if hit == options.invert {
            continue;
        }
        matched = true;
        if options.only_names {
            break;
        }
        if let (true, Some(name)) = (prefix, name) {
            report.push_str(&format!("{name}:"));
        }
        if options.numbers {
            report.push_str(&format!("{}:", index + 1));
        }
        if options.offsets {
            report.push_str(&format!("{}:", line.offset));
        }
        report.push_str(&line.text);
        report.push_str("\r\n");
    }
    if options.only_names && matched {
        report.push_str(&format!("{}\r\n", name.unwrap_or("(standard input)")));
    }
    io.write_text(&report, ctx.codepage);
    matched
}

/// Runs `findstr` with `args`.
pub(crate) fn run(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32 {
    let codepage = ctx.codepage;
    let options = match parse(args) {
        Ok(Parsed::Help) => {
            io.write_text(&text::crlf(HELP), codepage);
            return 0;
        }
        Ok(Parsed::Search(options)) => options,
        Err(message) => {
            io.write_error(&format!("{message}\r\n"), codepage);
            return 2;
        }
    };
    let plan = match plan(&options, ctx, io) {
        Ok(plan) => plan,
        Err(message) => {
            io.write_error(&format!("{message}\r\n"), codepage);
            return 2;
        }
    };
    let patterns = build_patterns(&options, &plan.strings);
    let mut matched = false;
    let mut failed = false;
    if plan.specs.is_empty() && options.dirs.is_empty() && !options.recursive {
        let bytes = io.read_all();
        matched = scan(None, &bytes, &patterns, &options, false, ctx, io);
    } else {
        let targets = expand_targets(ctx, &options, &plan.specs);
        let prefix = options.recursive || !options.dirs.is_empty() || targets.len() > 1;
        for target in targets {
            match target {
                Target::Found(file) => match std::fs::read(&file.path) {
                    Ok(bytes) => {
                        let found = scan(
                            Some(&file.display),
                            &bytes,
                            &patterns,
                            &options,
                            prefix,
                            ctx,
                            io,
                        );
                        matched |= found;
                    }
                    Err(_) => {
                        failed = true;
                        let message = format!("FINDSTR: Cannot open {}\r\n", file.display);
                        io.write_error(&message, codepage);
                    }
                },
                Target::Missing(spec) => {
                    failed = true;
                    io.write_error(&format!("FINDSTR: Cannot open {spec}\r\n"), codepage);
                }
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

    /// Runs the findstr command with the arguments and the input for the tests.
    fn findstr(args: &[&str], stdin: &str) -> Outcome {
        run(super::run, args, stdin.as_bytes())
    }

    /// Runs the findstr command in the directory for the tests.
    fn findstr_in(dir: &std::path::Path, args: &[&str]) -> Outcome {
        run_in(super::run, args, b"", dir, &Config::default())
    }

    /// Creates the directory with sample files for the tests.
    fn sample() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "alpha\nbeta\ngamma\n").unwrap();
        std::fs::write(dir.path().join("b.txt"), "beta\ndelta\n").unwrap();
        dir
    }

    /// Covers the case: prints matching lines from standard input.
    #[test]
    fn prints_matching_lines_from_standard_input() {
        let result = findstr(&["be"], "alpha\nbeta\nbeer\n");
        assert_eq!(result.out(), "beta\r\nbeer\r\n");
        assert_eq!(result.code, 0);
    }

    /// Covers the case: no match returns one.
    #[test]
    fn no_match_returns_one() {
        let result = findstr(&["zzz"], "a\nb\n");
        assert_eq!(result.out(), "");
        assert_eq!(result.code, 1);
    }

    /// Covers the case: several words are alternatives.
    #[test]
    fn several_words_are_alternatives() {
        let result = findstr(&["one three"], "one\ntwo\nthree\n");
        assert_eq!(result.out(), "one\r\nthree\r\n");
    }

    /// Covers the case: c option is one expression with spaces.
    #[test]
    fn c_option_is_one_expression_with_spaces() {
        let result = findstr(&["/C:two words"], "two words\ntwo\nwords\n");
        assert_eq!(result.out(), "two words\r\n");
    }

    /// Covers the case: default mode uses expressions.
    #[test]
    fn default_mode_uses_expressions() {
        let result = findstr(&["^a.*z$"], "abcz\nabc\nxabz\n");
        assert_eq!(result.out(), "abcz\r\n");
    }

    /// Covers the case: literal switch disables expressions.
    #[test]
    fn literal_switch_disables_expressions() {
        let result = findstr(&["/L", "a.c"], "a.c\nabc\n");
        assert_eq!(result.out(), "a.c\r\n");
    }

    /// Covers the case: ignore case switch matches any case.
    #[test]
    fn ignore_case_switch_matches_any_case() {
        let result = findstr(&["/I", "HELLO"], "Hello\nbye\n");
        assert_eq!(result.out(), "Hello\r\n");
        assert_eq!(findstr(&["HELLO"], "Hello\n").code, 1);
    }

    /// Covers the case: invert prints lines without match.
    #[test]
    fn invert_prints_lines_without_match() {
        let result = findstr(&["/V", "a"], "a\nb\nc\n");
        assert_eq!(result.out(), "b\r\nc\r\n");
    }

    /// Covers the case: combined switches are accepted.
    #[test]
    fn combined_switches_are_accepted() {
        let result = findstr(&["/IN", "B"], "a\nb\nc\nB\n");
        assert_eq!(result.out(), "2:b\r\n4:B\r\n");
    }

    /// Covers the case: begin end and exact anchor literal strings.
    #[test]
    fn begin_end_and_exact_anchor_literal_strings() {
        assert_eq!(findstr(&["/B", "ab"], "abc\ncab\n").out(), "abc\r\n");
        assert_eq!(findstr(&["/E", "ab"], "abc\ncab\n").out(), "cab\r\n");
        assert_eq!(findstr(&["/X", "ab"], "ab\nabc\n").out(), "ab\r\n");
    }

    /// Covers the case: offset is the byte position of the line.
    #[test]
    fn offset_is_the_byte_position_of_the_line() {
        let result = findstr(&["/O", "b"], "aa\nbb\nab\n");
        assert_eq!(result.out(), "3:bb\r\n6:ab\r\n");
    }

    /// Covers the case: several files get a name prefix.
    #[test]
    fn several_files_get_a_name_prefix() {
        let dir = sample();
        let result = findstr_in(dir.path(), &["beta", "a.txt", "b.txt"]);
        assert_eq!(result.out(), "a.txt:beta\r\nb.txt:beta\r\n");
        assert_eq!(result.code, 0);
    }

    /// Covers the case: single file has no prefix.
    #[test]
    fn single_file_has_no_prefix() {
        let dir = sample();
        let result = findstr_in(dir.path(), &["/N", "gamma", "a.txt"]);
        assert_eq!(result.out(), "3:gamma\r\n");
    }

    /// Covers the case: wildcards select files.
    #[test]
    fn wildcards_select_files() {
        let dir = sample();
        let result = findstr_in(dir.path(), &["delta", "*.txt"]);
        assert_eq!(result.out(), "b.txt:delta\r\n");
    }

    /// Covers the case: m option prints only file names.
    #[test]
    fn m_option_prints_only_file_names() {
        let dir = sample();
        let result = findstr_in(dir.path(), &["/M", "beta", "a.txt", "b.txt"]);
        assert_eq!(result.out(), "a.txt\r\nb.txt\r\n");
    }

    /// Covers the case: recursive search descends into directories.
    #[test]
    fn recursive_search_descends_into_directories() {
        let dir = sample();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub").join("c.txt"), "beta\n").unwrap();
        let result = findstr_in(dir.path(), &["/S", "beta", "*.txt"]);
        let separator = std::path::MAIN_SEPARATOR;
        let expected = format!("a.txt:beta\r\nb.txt:beta\r\nsub{separator}c.txt:beta\r\n");
        assert_eq!(result.out(), expected);
    }

    /// Covers the case: g option reads strings from a file.
    #[test]
    fn g_option_reads_strings_from_a_file() {
        let dir = sample();
        std::fs::write(dir.path().join("pat.txt"), "alpha\ndelta\n").unwrap();
        let result = findstr_in(dir.path(), &["/G:pat.txt", "a.txt", "b.txt"]);
        assert_eq!(result.out(), "a.txt:alpha\r\nb.txt:delta\r\n");
    }

    /// Covers the case: f option reads file names from a file.
    #[test]
    fn f_option_reads_file_names_from_a_file() {
        let dir = sample();
        std::fs::write(dir.path().join("list.txt"), "a.txt\nb.txt\n").unwrap();
        let result = findstr_in(dir.path(), &["/F:list.txt", "/C:gamma"]);
        assert_eq!(result.out(), "a.txt:gamma\r\n");
    }

    /// Covers the case: d option searches listed directories.
    #[test]
    fn d_option_searches_listed_directories() {
        let dir = sample();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub").join("c.txt"), "gamma\n").unwrap();
        let result = findstr_in(dir.path(), &["/D:sub", "gamma", "c.txt"]);
        let separator = std::path::MAIN_SEPARATOR;
        assert_eq!(result.out(), format!("sub{separator}c.txt:gamma\r\n"));
    }

    /// Covers the case: p option skips files with control characters.
    #[test]
    fn p_option_skips_files_with_control_characters() {
        let dir = sample();
        std::fs::write(dir.path().join("bin.dat"), b"beta\x01\n").unwrap();
        let result = findstr_in(dir.path(), &["/P", "beta", "bin.dat"]);
        assert_eq!(result.out(), "");
        assert_eq!(result.code, 1);
    }

    /// Covers the case: missing file is reported and returns two.
    #[test]
    fn missing_file_is_reported_and_returns_two() {
        let dir = sample();
        let result = findstr_in(dir.path(), &["x", "missing.txt"]);
        assert_eq!(result.err(), "FINDSTR: Cannot open missing.txt\r\n");
        assert_eq!(result.code, 2);
    }

    /// Covers the case: missing strings file returns two.
    #[test]
    fn missing_strings_file_returns_two() {
        let dir = sample();
        let result = findstr_in(dir.path(), &["/G:none.txt", "a.txt"]);
        assert_eq!(result.err(), "FINDSTR: Cannot open none.txt\r\n");
        assert_eq!(result.code, 2);
    }

    /// Covers the case: missing string is a bad command line.
    #[test]
    fn missing_string_is_a_bad_command_line() {
        let result = findstr(&[], "");
        assert_eq!(result.err(), "FINDSTR: Bad command line\r\n");
        assert_eq!(result.code, 2);
    }

    /// Covers the case: unknown switch is a bad command line.
    #[test]
    fn unknown_switch_is_a_bad_command_line() {
        let result = findstr(&["/Z", "a"], "a\n");
        assert_eq!(result.err(), "FINDSTR: Bad command line\r\n");
        assert_eq!(result.code, 2);
    }

    /// Covers the case: help switch prints usage.
    #[test]
    fn help_switch_prints_usage() {
        let result = findstr(&["/?"], "");
        assert!(
            result
                .out()
                .starts_with("Searches for strings in files.\r\n")
        );
        assert_eq!(result.code, 0);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
