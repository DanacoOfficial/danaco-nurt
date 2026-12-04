// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-interp-host::command_line
// Responsibility:   Removal of argv[0] from a Windows command line by the rules of CommandLineToArgvW.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Removal of the program name from a Windows command line.

const QUOTE: u16 = b'"' as u16;
const SPACE: u16 = b' ' as u16;
const TAB: u16 = b'\t' as u16;

/// Returns the command line without its first element, in UTF-16 code units.
///
/// The first element follows the rules of `CommandLineToArgvW` for `argv[0]`: a
/// name that starts with a double quote ends at the next double quote and
/// backslashes have no special meaning; any other name ends at the first space
/// or tab. The spaces and tabs that separate the name from the rest are
/// removed; the rest is returned byte for byte. A command line that holds only
/// the program name gives an empty slice.
pub fn strip_program_name(command_line: &[u16]) -> &[u16] {
    let after_name = if command_line.first() == Some(&QUOTE) {
        match command_line[1..].iter().position(|&unit| unit == QUOTE) {
            Some(closing) => &command_line[closing + 2..],
            None => &[],
        }
    } else {
        match command_line
            .iter()
            .position(|&unit| unit == SPACE || unit == TAB)
        {
            Some(end) => &command_line[end..],
            None => &[],
        }
    };
    let start = after_name
        .iter()
        .position(|&unit| unit != SPACE && unit != TAB)
        .unwrap_or(after_name.len());
    &after_name[start..]
}

/// Removes the first element of a raw command line held as an operating system
/// string.
///
/// Used for `nurt <name> ...`, where the raw command line without `argv[0]`
/// starts with the name of the interpreter. Only Windows has a raw command
/// line, so the function exists there.
#[cfg(windows)]
pub fn strip_first_word(rest: &std::ffi::OsStr) -> std::ffi::OsString {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let units: Vec<u16> = rest.encode_wide().collect();
    std::ffi::OsString::from_wide(strip_program_name(&units))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(text: &str) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        String::from_utf16_lossy(strip_program_name(&units))
    }

    #[test]
    fn plain_name_ends_at_the_first_space() {
        assert_eq!(strip("cmd.exe /c echo hi"), "/c echo hi");
    }

    #[test]
    fn plain_name_ends_at_the_first_tab() {
        assert_eq!(strip("cmd.exe\t/c"), "/c");
    }

    #[test]
    fn quoted_name_may_hold_spaces() {
        assert_eq!(strip(r#""C:\Program Files\Nurt\cmd.exe" /c dir"#), "/c dir");
    }

    #[test]
    fn backslashes_in_a_quoted_name_are_literal() {
        assert_eq!(strip(r#""C:\dir\" a b"#), "a b");
    }

    #[test]
    fn name_alone_gives_empty_rest() {
        assert_eq!(strip("cmd.exe"), "");
        assert_eq!(strip(r#""C:\Program Files\cmd.exe""#), "");
    }

    #[test]
    fn empty_command_line_gives_empty_rest() {
        assert_eq!(strip(""), "");
    }

    #[test]
    fn unterminated_quote_swallows_the_line() {
        assert_eq!(strip(r#""C:\Program Files\cmd.exe /c"#), "");
    }

    #[test]
    fn separating_blanks_are_removed_and_the_rest_is_kept() {
        assert_eq!(strip("nurt   \t  a  \"b c\"  "), "a  \"b c\"  ");
    }

    #[test]
    fn quote_directly_followed_by_text_keeps_the_text() {
        assert_eq!(strip(r#""nurt"x y"#), "x y");
    }

    #[test]
    fn non_ascii_text_is_preserved() {
        assert_eq!(
            strip("nurt.exe za\u{17c}\u{f3}\u{142}\u{107}"),
            "za\u{17c}\u{f3}\u{142}\u{107}"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
