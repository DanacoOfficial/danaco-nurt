// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-interp-host::command_line
// Responsibility:   Removal of argv[0] from a Windows command line by the rules of CommandLineToArgvW.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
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
        let inside = command_line.get(1..).unwrap_or_default();
        match inside.iter().position(|&unit| unit == QUOTE) {
            Some(closing) => command_line.get(closing + 2..).unwrap_or_default(),
            None => &[],
        }
    } else {
        match command_line
            .iter()
            .position(|&unit| unit == SPACE || unit == TAB)
        {
            Some(end) => command_line.get(end..).unwrap_or_default(),
            None => &[],
        }
    };
    let start = after_name
        .iter()
        .position(|&unit| unit != SPACE && unit != TAB)
        .unwrap_or(after_name.len());
    after_name.get(start..).unwrap_or_default()
}

/// Returns the command line without the path of the program, in UTF-16 code
/// units, where an unquoted path may hold blanks.
///
/// A quoted name follows [`strip_program_name`]. An unquoted name ends, as
/// `CreateProcessW` reads it, at the first space or tab before which the text
/// names an existing file according to `exists`; a caller such as Python
/// `subprocess` with `shell=True` writes `C:\Program Files\...\cmd.exe /c ...`
/// without quotes. Without such a blank the name ends at the first space or
/// tab, as in [`strip_program_name`].
pub fn strip_program_path<'a>(
    command_line: &'a [u16],
    exists: &dyn Fn(&[u16]) -> bool,
) -> &'a [u16] {
    if command_line.first() != Some(&QUOTE) {
        let blanks = command_line
            .iter()
            .enumerate()
            .filter(|&(_, &unit)| unit == SPACE || unit == TAB)
            .map(|(index, _)| index);
        for end in blanks {
            if command_line.get(..end).is_some_and(exists) {
                let after_name = command_line.get(end..).unwrap_or_default();
                let start = after_name
                    .iter()
                    .position(|&unit| unit != SPACE && unit != TAB)
                    .unwrap_or(after_name.len());
                return after_name.get(start..).unwrap_or_default();
            }
        }
    }
    strip_program_name(command_line)
}

/// Whether the UTF-16 text names an existing file, as given or with `.exe`
/// appended; a text without a directory separator or a drive is not probed.
#[cfg(windows)]
pub fn names_a_file(units: &[u16]) -> bool {
    use std::os::windows::ffi::OsStringExt;

    let separators = [u16::from(b'\\'), u16::from(b'/'), u16::from(b':')];
    if !units.iter().any(|unit| separators.contains(unit)) {
        return false;
    }
    let path = std::ffi::OsString::from_wide(units);
    let mut with_extension = path.clone();
    with_extension.push(".exe");
    std::path::Path::new(&path).is_file() || std::path::Path::new(&with_extension).is_file()
}

/// Removes the path of the program from a raw command line held as an
/// operating system string, by the rule of [`strip_program_path`].
///
/// Used for the image path that Windows passes to the debugger of
/// `cmd.exe` (Image File Execution Options).
#[cfg(windows)]
pub fn strip_first_path(rest: &std::ffi::OsStr) -> std::ffi::OsString {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let units: Vec<u16> = rest.encode_wide().collect();
    std::ffi::OsString::from_wide(strip_program_path(&units, &names_a_file))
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

    /// Returns the command line without the program name, converting through UTF-16.
    fn strip(text: &str) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        String::from_utf16_lossy(strip_program_name(&units))
    }

    /// Covers the case: plain name ends at the first space.
    #[test]
    fn plain_name_ends_at_the_first_space() {
        assert_eq!(strip("cmd.exe /c echo hi"), "/c echo hi");
    }

    /// Covers the case: plain name ends at the first tab.
    #[test]
    fn plain_name_ends_at_the_first_tab() {
        assert_eq!(strip("cmd.exe\t/c"), "/c");
    }

    /// Covers the case: quoted name may hold spaces.
    #[test]
    fn quoted_name_may_hold_spaces() {
        assert_eq!(strip(r#""C:\Program Files\Nurt\cmd.exe" /c dir"#), "/c dir");
    }

    /// Covers the case: backslashes in a quoted name are literal.
    #[test]
    fn backslashes_in_a_quoted_name_are_literal() {
        assert_eq!(strip(r#""C:\dir\" a b"#), "a b");
    }

    /// Covers the case: name alone gives empty rest.
    #[test]
    fn name_alone_gives_empty_rest() {
        assert_eq!(strip("cmd.exe"), "");
        assert_eq!(strip(r#""C:\Program Files\cmd.exe""#), "");
    }

    /// Covers the case: empty command line gives empty rest.
    #[test]
    fn empty_command_line_gives_empty_rest() {
        assert_eq!(strip(""), "");
    }

    /// Covers the case: unterminated quote swallows the line.
    #[test]
    fn unterminated_quote_swallows_the_line() {
        assert_eq!(strip(r#""C:\Program Files\cmd.exe /c"#), "");
    }

    #[test]
    fn separating_blanks_are_removed_and_the_rest_is_kept() {
        assert_eq!(strip("nurt   \t  a  \"b c\"  "), "a  \"b c\"  ");
    }

    /// Covers the case: quote directly followed by text keeps the text.
    #[test]
    fn quote_directly_followed_by_text_keeps_the_text() {
        assert_eq!(strip(r#""nurt"x y"#), "x y");
    }

    /// Returns the command line without the program path, where `existing` is the only name that exists as a file.
    fn strip_path(text: &str, existing: &str) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        let existing: Vec<u16> = existing.encode_utf16().collect();
        String::from_utf16_lossy(strip_program_path(&units, &|name| name == existing))
    }

    /// Covers the case: unquoted path with spaces ends after the existing file.
    #[test]
    fn unquoted_path_with_spaces_ends_after_the_existing_file() {
        assert_eq!(
            strip_path(
                r#"C:\Program Files\Nurt\bin\cmd.exe /c "echo %COMSPEC%""#,
                r"C:\Program Files\Nurt\bin\cmd.exe"
            ),
            r#"/c "echo %COMSPEC%""#
        );
    }

    /// Covers the case: unquoted path without an existing file ends at the first space.
    #[test]
    fn unquoted_path_without_an_existing_file_ends_at_the_first_space() {
        assert_eq!(
            strip_path(r"C:\Program Files\cmd.exe /c dir", ""),
            r"Files\cmd.exe /c dir"
        );
    }

    /// Covers the case: quoted path is not probed.
    #[test]
    fn quoted_path_is_not_probed() {
        assert_eq!(
            strip_path(r#""C:\Program Files\cmd.exe" /c dir"#, r"C:\Program"),
            "/c dir"
        );
    }

    /// Covers the case: non ascii text is preserved.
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
