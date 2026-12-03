// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::more
// Responsibility:   Native replacement of the Windows program more.com.
// Dependencies:     glob, text
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacement of the Windows program `more.com`.
//!
//! `more [/E] [/C] [/P] [/S] [/Tn] [+n] [file...]` displays the files, or
//! standard input, one screen at a time. `/S` squeezes consecutive blank lines
//! into one, `/Tn` expands tabs to `n` spaces (default 8), `+n` skips the
//! first `n` lines of every file, `/P` makes a form feed end the page and `/C`
//! clears the screen before every page. When standard output is not the
//! console the text is copied without paging. On the console a page has as
//! many lines as the variable `LINES` gives, 25 by default, minus the prompt
//! line `-- More --`. At the prompt the key `q` ends the output, Enter shows one
//! more line and any other key shows the next page; the end of the keyboard
//! input shows the next page.

use std::io::Read;

use super::glob;
use super::text::{self, Line};
use super::{NativeContext, NativeIo};

const HELP: &str = "Displays output one screen at a time.

MORE [/E [/C] [/P] [/S] [/Tn] [+n]] < [drive:][path]filename
command-name | MORE [/E [/C] [/P] [/S] [/Tn] [+n]]
MORE /E [/C] [/P] [/S] [/Tn] [+n] [files]

    [drive:][path]filename  Specifies a file to display one
                            screen at a time.

    command-name            Specifies a command whose output
                            will be displayed.

    /E      Enable extended features
    /C      Clear screen before displaying page
    /P      Expand FormFeed characters
    /S      Squeeze multiple blank lines into a single line
    /Tn     Expand tabs to n spaces (default 8)

    +n      Start displaying the first file at line n

    files   List of files to be displayed. Files in the list
            are separated by blanks.

    If extended features are enabled, the following commands
    are accepted at the -- More -- prompt:

    Q           Quit
    <space>     Display next page
    <ret>       Display next line
";

const PROMPT: &str = "-- More --";
const CLEAR_SCREEN: &str = "\u{1b}[2J\u{1b}[H";
const DEFAULT_ROWS: usize = 25;
const DEFAULT_TAB: usize = 8;

/// Parsed command line of `more`.
struct Options {
    clear: bool,
    form_feed: bool,
    squeeze: bool,
    tab: Option<usize>,
    skip: usize,
    files: Vec<String>,
}

/// Result of parsing: the help request or the options.
enum Parsed {
    Help,
    Show(Options),
}

fn parse_count(digits: &str) -> Option<usize> {
    if digits.is_empty() {
        return Some(0);
    }
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn parse(args: &[String]) -> Result<Parsed, String> {
    let mut options = Options {
        clear: false,
        form_feed: false,
        squeeze: false,
        tab: None,
        skip: 0,
        files: Vec::new(),
    };
    for argument in args {
        if argument.starts_with('/') && argument.chars().count() > 1 {
            let upper = argument.to_ascii_uppercase();
            match upper.as_str() {
                "/?" => return Ok(Parsed::Help),
                "/E" => {}
                "/C" => options.clear = true,
                "/P" => options.form_feed = true,
                "/S" => options.squeeze = true,
                other => match other.strip_prefix("/T").map(parse_count) {
                    Some(Some(width)) => {
                        options.tab = Some(if width == 0 { DEFAULT_TAB } else { width });
                    }
                    _ => return Err(format!("Invalid switch - {argument}")),
                },
            }
        } else if let Some(digits) = argument.strip_prefix('+') {
            match parse_count(digits) {
                Some(count) if !digits.is_empty() => options.skip = count,
                _ => return Err(format!("Invalid switch - {argument}")),
            }
        } else {
            options.files.push(argument.clone());
        }
    }
    Ok(Parsed::Show(options))
}

/// Applies `+n`, `/S` and `/Tn` to the lines of one source.
fn prepare(lines: Vec<Line>, options: &Options) -> Vec<String> {
    let mut prepared = Vec::new();
    let mut previous_blank = false;
    for line in lines.into_iter().skip(options.skip) {
        let blank = line.text.trim().is_empty();
        if options.squeeze && blank && previous_blank {
            continue;
        }
        previous_blank = blank;
        match options.tab {
            Some(width) => prepared.push(line.text.replace('\t', &" ".repeat(width))),
            None => prepared.push(line.text),
        }
    }
    prepared
}

/// Rows of the screen: the variable `LINES` or 25.
fn screen_rows(ctx: &NativeContext<'_>) -> usize {
    (ctx.env)("LINES")
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|rows| *rows >= 2)
        .unwrap_or(DEFAULT_ROWS)
}

/// Key pressed at the prompt.
enum Key {
    Quit,
    Line,
    Page,
}

fn read_key(io: &mut NativeIo<'_>) -> Key {
    let mut entered = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match io.stdin.read(&mut byte) {
            Ok(1) => {
                if byte[0] == b'\n' {
                    break;
                }
                entered.push(byte[0]);
            }
            _ => {
                if entered.is_empty() {
                    return Key::Page;
                }
                break;
            }
        }
    }
    while entered.last() == Some(&b'\r') {
        entered.pop();
    }
    match entered.first() {
        None => Key::Line,
        Some(b'q' | b'Q') => Key::Quit,
        Some(_) => Key::Page,
    }
}

/// Writes `lines` one screen at a time; returns whether the write succeeded.
fn page(
    lines: &[String],
    options: &Options,
    ctx: &NativeContext<'_>,
    io: &mut NativeIo<'_>,
) -> bool {
    let height = screen_rows(ctx) - 1;
    let codepage = ctx.codepage;
    let mut shown = 0;
    let mut clear_pending = options.clear;
    let total = lines.len();
    for (index, line) in lines.iter().enumerate() {
        let mut content = line.as_str();
        let mut break_after = false;
        let cleaned;
        if options.form_feed && content.contains('\u{c}') {
            cleaned = content.replace('\u{c}', "");
            content = &cleaned;
            break_after = true;
        }
        let mut chunk = String::new();
        if clear_pending {
            chunk.push_str(CLEAR_SCREEN);
            clear_pending = false;
        }
        chunk.push_str(content);
        chunk.push_str("\r\n");
        if !io.write_text(&chunk, codepage) {
            return false;
        }
        shown += 1;
        if (shown >= height || break_after) && index + 1 < total {
            if !io.write_text(PROMPT, codepage) {
                return false;
            }
            let key = read_key(io);
            let erase = format!("\r{}\r", " ".repeat(PROMPT.len()));
            if !io.write_text(&erase, codepage) {
                return false;
            }
            match key {
                Key::Quit => return true,
                Key::Line => shown = height.saturating_sub(1),
                Key::Page => shown = 0,
            }
            clear_pending = options.clear && matches!(key, Key::Page);
        }
    }
    true
}

/// Runs `more` with `args`.
pub(crate) fn run(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32 {
    let codepage = ctx.codepage;
    let options = match parse(args) {
        Ok(Parsed::Help) => {
            io.write_text(&text::crlf(HELP), codepage);
            return 0;
        }
        Ok(Parsed::Show(options)) => options,
        Err(message) => {
            io.write_error(&format!("{message}\r\n"), codepage);
            return 1;
        }
    };
    let mut lines: Vec<String> = Vec::new();
    let mut failed = false;
    if options.files.is_empty() {
        let bytes = io.read_all();
        lines.extend(prepare(text::lines_of(&bytes, codepage), &options));
    }
    for spec in &options.files {
        let found = glob::expand(ctx.cwd, spec, false, None);
        if found.is_empty() {
            failed = true;
            io.write_error(&format!("Cannot access file {spec}\r\n"), codepage);
        }
        for file in found {
            match std::fs::read(&file.path) {
                Ok(bytes) => lines.extend(prepare(text::lines_of(&bytes, codepage), &options)),
                Err(_) => {
                    failed = true;
                    let message = format!("Cannot access file {}\r\n", file.display);
                    io.write_error(&message, codepage);
                }
            }
        }
    }
    let written = if ctx.stdout_is_console {
        page(&lines, &options, ctx, io)
    } else {
        let mut content = String::new();
        for line in &lines {
            content.push_str(line);
            content.push_str("\r\n");
        }
        io.write_text(&content, codepage)
    };
    if failed || !written { 1 } else { 0 }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
    use crate::native::testing::{Config, Outcome, run, run_in};

    const ERASE: &str = "\r          \r";

    fn more(args: &[&str], stdin: &str) -> Outcome {
        run(super::run, args, stdin.as_bytes())
    }

    fn console(lines: &str) -> Config {
        let env = if lines.is_empty() {
            Vec::new()
        } else {
            vec![("LINES".to_owned(), lines.to_owned())]
        };
        Config {
            env,
            stdout_console: true,
            ..Config::default()
        }
    }

    fn paged(args: &[&str], stdin: &str, lines: &str) -> Outcome {
        run_in(
            super::run,
            args,
            stdin.as_bytes(),
            std::path::Path::new("."),
            &console(lines),
        )
    }

    #[test]
    fn copies_standard_input_without_paging_when_not_a_console() {
        let numbers: String = (1..=60).map(|number| format!("{number}\n")).collect();
        let result = more(&[], &numbers);
        assert_eq!(result.out(), numbers.replace('\n', "\r\n"));
        assert_eq!(result.code, 0);
    }

    #[test]
    fn plus_n_skips_the_first_lines() {
        let result = more(&["+2"], "a\nb\nc\nd\n");
        assert_eq!(result.out(), "c\r\nd\r\n");
    }

    #[test]
    fn squeeze_merges_consecutive_blank_lines() {
        let result = more(&["/S"], "a\n\n\n\nb\n\nc\n");
        assert_eq!(result.out(), "a\r\n\r\nb\r\n\r\nc\r\n");
    }

    #[test]
    fn squeeze_treats_whitespace_only_lines_as_blank() {
        let result = more(&["/s"], "a\n  \n\t\nb\n");
        assert_eq!(result.out(), "a\r\n  \r\nb\r\n");
    }

    #[test]
    fn blank_lines_stay_without_squeeze() {
        let result = more(&[], "a\n\n\nb\n");
        assert_eq!(result.out(), "a\r\n\r\n\r\nb\r\n");
    }

    #[test]
    fn tabs_expand_to_eight_spaces_by_default() {
        let result = more(&["/T"], "a\tb\n");
        assert_eq!(result.out(), "a        b\r\n");
    }

    #[test]
    fn tabs_expand_to_the_given_width() {
        let result = more(&["/T4"], "a\tb\t\n");
        assert_eq!(result.out(), "a    b    \r\n");
    }

    #[test]
    fn tabs_stay_without_the_switch() {
        let result = more(&[], "a\tb\n");
        assert_eq!(result.out(), "a\tb\r\n");
    }

    #[test]
    fn switches_combine_with_extended_flag() {
        let result = more(&["/E", "/S", "/T2", "+1"], "x\n\n\ny\tz\n");
        assert_eq!(result.out(), "\r\ny  z\r\n");
    }

    #[test]
    fn files_are_shown_in_order() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(dir.path().join("b.txt"), "three\n").unwrap();
        let result = run_in(
            super::run,
            &["a.txt", "b.txt"],
            b"",
            dir.path(),
            &Config::default(),
        );
        assert_eq!(result.out(), "one\r\ntwo\r\nthree\r\n");
        assert_eq!(result.code, 0);
    }

    #[test]
    fn missing_file_is_reported_with_exit_code_one() {
        let dir = tempfile::tempdir().unwrap();
        let result = run_in(
            super::run,
            &["absent.txt"],
            b"",
            dir.path(),
            &Config::default(),
        );
        assert_eq!(result.err(), "Cannot access file absent.txt\r\n");
        assert_eq!(result.code, 1);
    }

    #[test]
    fn invalid_switch_is_rejected() {
        let result = more(&["/Q"], "a\n");
        assert_eq!(result.err(), "Invalid switch - /Q\r\n");
        assert_eq!(result.out(), "");
        assert_eq!(result.code, 1);
        assert_eq!(more(&["/Tx"], "a\n").code, 1);
        assert_eq!(more(&["+x"], "a\n").code, 1);
    }

    #[test]
    fn help_is_printed_for_question_mark() {
        let result = more(&["/?"], "");
        assert!(
            result
                .out()
                .starts_with("Displays output one screen at a time.\r\n")
        );
        assert_eq!(result.code, 0);
    }

    #[test]
    fn console_output_is_paged_by_the_lines_variable() {
        let result = paged(&[], "1\n2\n3\n4\n5\n", "4");
        assert_eq!(
            result.out(),
            format!("1\r\n2\r\n3\r\n-- More --{ERASE}4\r\n5\r\n")
        );
        assert_eq!(result.code, 0);
    }

    #[test]
    fn default_page_has_twenty_four_lines_and_a_prompt() {
        let numbers: String = (1..=30).map(|number| format!("{number}\n")).collect();
        let result = paged(&[], &numbers, "");
        let out = result.out();
        assert!(out.contains(&format!("\r\n24\r\n-- More --{ERASE}25\r\n")));
        assert!(out.ends_with("30\r\n"));
    }

    #[test]
    fn no_prompt_when_the_text_fits_on_one_page() {
        let result = paged(&[], "1\n2\n3\n", "4");
        assert_eq!(result.out(), "1\r\n2\r\n3\r\n");
    }

    #[test]
    fn key_q_ends_the_output() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("n.txt"), "1\n2\n3\n4\n5\n").unwrap();
        let result = run_in(super::run, &["n.txt"], b"q\n", dir.path(), &console("4"));
        assert_eq!(result.out(), format!("1\r\n2\r\n3\r\n-- More --{ERASE}"));
        assert_eq!(result.code, 0);
    }

    #[test]
    fn enter_shows_one_more_line() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("n.txt"), "1\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
        let result = run_in(super::run, &["n.txt"], b"\nq\n", dir.path(), &console("4"));
        assert_eq!(
            result.out(),
            format!("1\r\n2\r\n3\r\n-- More --{ERASE}4\r\n-- More --{ERASE}")
        );
    }

    #[test]
    fn clear_switch_clears_the_screen_before_the_first_page() {
        let result = paged(&["/C"], "1\n2\n", "4");
        assert_eq!(result.out(), "\u{1b}[2J\u{1b}[H1\r\n2\r\n");
    }

    #[test]
    fn form_feed_ends_the_page_with_the_p_switch() {
        let result = paged(&["/P"], "a\u{c}b\nc\n", "10");
        assert_eq!(result.out(), format!("ab\r\n-- More --{ERASE}c\r\n"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
