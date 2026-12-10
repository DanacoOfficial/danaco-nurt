// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::clip
// Responsibility:   Native replacement of the Windows program clip.exe.
// Dependencies:     os::clipboard, text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacement of the Windows program `clip.exe`.
//!
//! `clip` without arguments reads all of standard input, decodes it (UTF-16
//! with a byte order mark, otherwise the console code page) and places the text
//! on the clipboard; the exit code is 0. `clip /?` prints the help and returns
//! 0. Any other argument prints a message and returns 1. When the clipboard
//! cannot be written the program prints `ERROR: Clipboard is not available.`
//! and returns 1.

use std::io;

use super::text::{crlf, decode_input};
use super::{NativeContext, NativeIo};
use crate::os::clipboard;

const HELP: &str = "
CLIP

Description:
    Redirects output of command line tools to the Windows clipboard.
    This text output can then be pasted into other programs.

Parameter List:
    /?                  Displays this help message.

Examples:
    DIR | CLIP          Places a copy of the current directory
                        listing into the Windows clipboard.

    CLIP < README.TXT   Places a copy of the text from readme.txt
                        on to the Windows clipboard.
";

const CLIPBOARD_ERROR: &str = "ERROR: Clipboard is not available.\r\n";

/// Message printed for the unknown argument `argument`, ending with CRLF.
pub(crate) fn invalid_argument_message(argument: &str) -> String {
    format!("ERROR: Invalid argument/option - '{argument}'.\r\nType \"CLIP /?\" for usage.\r\n")
}

/// Prepares the text for the clipboard from the bytes of standard input: the
/// input is decoded and the zero characters that end the data are removed,
/// because the clipboard text ends at the first zero.
pub(crate) fn prepare_text(bytes: &[u8], codepage: u32) -> String {
    decode_input(bytes, codepage)
        .trim_end_matches('\0')
        .to_owned()
}

/// Runs `clip` with `args`, writing the text with `set_text`.
fn run_with(
    args: &[String],
    ctx: &NativeContext<'_>,
    io: &mut NativeIo<'_>,
    set_text: &dyn Fn(&str) -> io::Result<()>,
) -> i32 {
    let codepage = ctx.codepage;
    if let Some(argument) = args.first() {
        if argument == "/?" {
            io.write_text(&crlf(HELP), codepage);
            return 0;
        }
        io.write_error(&invalid_argument_message(argument), codepage);
        return 1;
    }
    let bytes = io.read_all();
    let text = prepare_text(&bytes, codepage);
    match set_text(&text) {
        Ok(()) => 0,
        Err(_) => {
            io.write_error(CLIPBOARD_ERROR, codepage);
            1
        }
    }
}

/// Runs `clip` with `args`.
pub(crate) fn run(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32 {
    run_with(args, ctx, io, &clipboard::set_text)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
    use std::cell::RefCell;
    use std::io;
    use std::path::Path;

    use super::{invalid_argument_message, prepare_text, run_with};
    use crate::native::{NativeContext, NativeIo};

    /// Runs `clip` with a recording clipboard; returns the code, stdout,
    /// stderr and the texts written to the clipboard.
    fn run_recorded(
        list: &[&str],
        stdin: &[u8],
        codepage: u32,
        clipboard_ok: bool,
    ) -> (i32, String, String, Vec<String>) {
        let env = |_: &str| None;
        let context = NativeContext {
            cwd: Path::new("."),
            env: &env,
            codepage,
            stdin_is_console: false,
            stdout_is_console: false,
        };
        let args: Vec<String> = list.iter().map(|item| (*item).to_owned()).collect();
        let mut input: &[u8] = stdin;
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let written: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let setter = |text: &str| {
            if clipboard_ok {
                written.borrow_mut().push(text.to_owned());
                Ok(())
            } else {
                Err(io::Error::from(io::ErrorKind::PermissionDenied))
            }
        };
        let code = {
            let mut handles = NativeIo {
                stdin: &mut input,
                stdout: &mut out,
                stderr: &mut err,
            };
            run_with(&args, &context, &mut handles, &setter)
        };
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
            written.into_inner(),
        )
    }

    /// Covers the case: utf8 input is decoded for the clipboard.
    #[test]
    fn utf8_input_is_decoded_for_the_clipboard() {
        assert_eq!(
            prepare_text("za\u{17c}\u{f3}\u{142}\u{107}".as_bytes(), 65001),
            "za\u{17c}\u{f3}\u{142}\u{107}"
        );
    }

    /// Covers the case: utf8 byte order mark is dropped.
    #[test]
    fn utf8_byte_order_mark_is_dropped() {
        assert_eq!(prepare_text(b"\xEF\xBB\xBFabc", 65001), "abc");
    }

    /// Covers the case: utf16 little endian input is detected by mark.
    #[test]
    fn utf16_little_endian_input_is_detected_by_mark() {
        let bytes = [0xFF, 0xFE, b'a', 0, b'b', 0];
        assert_eq!(prepare_text(&bytes, 437), "ab");
    }

    /// Covers the case: utf16 big endian input is detected by mark.
    #[test]
    fn utf16_big_endian_input_is_detected_by_mark() {
        let bytes = [0xFE, 0xFF, 0, b'a', 0, b'b'];
        assert_eq!(prepare_text(&bytes, 437), "ab");
    }

    /// Covers the case: code page 852 input is decoded with the context page.
    #[test]
    fn code_page_852_input_is_decoded_with_the_context_page() {
        assert_eq!(prepare_text(&[0xA4, 0x86], 852), "\u{104}\u{107}");
    }

    /// Covers the case: trailing zero characters are removed.
    #[test]
    fn trailing_zero_characters_are_removed() {
        assert_eq!(prepare_text(b"abc\0\0", 65001), "abc");
    }

    /// Covers the case: line breaks and empty input are preserved.
    #[test]
    fn line_breaks_and_empty_input_are_preserved() {
        assert_eq!(prepare_text(b"a\r\nb\r\n", 65001), "a\r\nb\r\n");
        assert_eq!(prepare_text(b"", 65001), "");
    }

    /// Covers the case: standard input is copied to the clipboard.
    #[test]
    fn standard_input_is_copied_to_the_clipboard() {
        let (code, out, err, written) = run_recorded(&[], b"hello\r\n", 65001, true);
        assert_eq!(code, 0);
        assert!(out.is_empty());
        assert!(err.is_empty());
        assert_eq!(written, vec!["hello\r\n".to_owned()]);
    }

    /// Covers the case: input is decoded with the code page of the context.
    #[test]
    fn input_is_decoded_with_the_code_page_of_the_context() {
        let (code, _, _, written) = run_recorded(&[], &[0xA4], 852, true);
        assert_eq!(code, 0);
        assert_eq!(written, vec!["\u{104}".to_owned()]);
    }

    /// Covers the case: help prints usage and returns zero.
    #[test]
    fn help_prints_usage_and_returns_zero() {
        let (code, out, err, written) = run_recorded(&["/?"], b"data", 65001, true);
        assert_eq!(code, 0);
        assert!(out.contains("Redirects output of command line tools to the Windows clipboard."));
        assert!(out.contains("\r\n"));
        assert!(!out.replace("\r\n", "").contains('\n'));
        assert!(err.is_empty());
        assert!(written.is_empty());
    }

    /// Covers the case: unknown argument returns one with a message.
    #[test]
    fn unknown_argument_returns_one_with_a_message() {
        let (code, out, err, written) = run_recorded(&["/x"], b"data", 65001, true);
        assert_eq!(code, 1);
        assert!(out.is_empty());
        assert_eq!(
            err,
            "ERROR: Invalid argument/option - '/x'.\r\nType \"CLIP /?\" for usage.\r\n"
        );
        assert!(written.is_empty());
    }

    /// Covers the case: invalid argument message quotes the argument.
    #[test]
    fn invalid_argument_message_quotes_the_argument() {
        assert_eq!(
            invalid_argument_message("file.txt"),
            "ERROR: Invalid argument/option - 'file.txt'.\r\nType \"CLIP /?\" for usage.\r\n"
        );
    }

    /// Covers the case: unavailable clipboard returns one with a message.
    #[test]
    fn unavailable_clipboard_returns_one_with_a_message() {
        let (code, out, err, written) = run_recorded(&[], b"data", 65001, false);
        assert_eq!(code, 1);
        assert!(out.is_empty());
        assert_eq!(err, "ERROR: Clipboard is not available.\r\n");
        assert!(written.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
