// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::pattern
// Responsibility:   Wildcard matching of file names with the rules of cmd.exe.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Wildcard matching of file names with the rules of cmd.exe.
//!
//! The commands `dir`, `del`, `copy`, `for` and others select files with the
//! wildcards `*` and `?` of the Win32 file search. This module reproduces the
//! rules of the name matching of the file system filter (the DOS wildcard
//! forms of `FsRtlIsNameInExpression`) that the Win32 search applies:
//!
//! * `*` matches any sequence of characters, also an empty one and also dots;
//! * `*` that is followed by the last dot of the pattern (`*.`, `*.txt`,
//!   `*.*`) matches the characters of the name up to its last dot, so `*.`
//!   matches only names without an extension and `*.*` matches every name,
//!   also a name without a dot;
//! * `?` matches one character that is not a dot, or no character when the
//!   name ends or a dot follows, so `a?` matches `a` and `ab`, and `?.txt`
//!   matches `.txt`;
//! * a dot at the end of the pattern or before `*` or `?` matches a dot or the
//!   end of the name, so `abc.` matches `abc` and `abc.`;
//! * every other character matches itself; characters such as `[`, `+` and
//!   `(` have no special meaning.
//!
//! Characters are compared without regard to case with the simple case
//! mapping of Unicode (one character to one character, as the up-case table of
//! the file system does). A pattern selects a file when it matches the long
//! name or the short name (8.3) of the file.

/// Element of a compiled pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    /// A character that matches itself; the character is case folded.
    Literal(char),
    /// `*`: any sequence of characters.
    Star,
    /// `*` before the last dot of the pattern: the characters of the name up
    /// to its last dot.
    DosStar,
    /// A dot before a wildcard or at the end: a dot, or the end of the name.
    DosDot,
    /// `?`: one character that is not a dot, or no character before a dot or
    /// the end of the name.
    DosQm,
}

/// Maps `c` to the character that is compared: its simple upper case mapping.
/// A character with no single-character mapping stays as it is.
fn fold(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(single), None) => single,
        _ => c,
    }
}

/// Compiles the text of a pattern to its elements.
fn compile(pattern: &str) -> Vec<Token> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::with_capacity(chars.len());
    for (index, &c) in chars.iter().enumerate() {
        let next = chars.get(index + 1).copied();
        let token = match c {
            '*' if next == Some('.') && chars.iter().skip(index + 2).all(|&x| x != '.') => {
                Token::DosStar
            }
            '*' => Token::Star,
            '?' => Token::DosQm,
            '.' if next.is_none() || matches!(next, Some('*' | '?')) => Token::DosDot,
            other => Token::Literal(fold(other)),
        };
        tokens.push(token);
    }
    tokens
}

/// Marks in `reached` the positions of the name that follow the element
/// `token` when the element starts at the position `at`.
///
/// `name` is the folded name, `dos_star_end` is the position at which a
/// [`Token::DosStar`] stops: the last dot of the name, or its end.
fn step(token: Token, name: &[char], at: usize, dos_star_end: usize, reached: &mut [bool]) {
    let here = name.get(at).copied();
    match token {
        Token::Literal(c) => {
            if here == Some(c) {
                mark(reached, at + 1);
            }
        }
        Token::Star => {
            if let Some(tail) = reached.get_mut(at..) {
                tail.fill(true);
            }
        }
        Token::DosStar => mark(reached, at.max(dos_star_end)),
        Token::DosDot => match here {
            Some('.') => mark(reached, at + 1),
            None => mark(reached, at),
            Some(_) => {}
        },
        Token::DosQm => match here {
            Some('.') | None => mark(reached, at),
            Some(_) => mark(reached, at + 1),
        },
    }
}

/// Marks the position `at` as reached; a position outside the table is
/// ignored.
fn mark(reached: &mut [bool], at: usize) {
    if let Some(flag) = reached.get_mut(at) {
        *flag = true;
    }
}

/// Reports whether the compiled pattern matches the whole `name`.
fn matches_name(tokens: &[Token], name: &str) -> bool {
    let name: Vec<char> = name.chars().map(fold).collect();
    let len = name.len();
    let dos_star_end = name.iter().rposition(|&c| c == '.').unwrap_or(len);
    let mut current = vec![false; len + 1];
    mark(&mut current, 0);
    for &token in tokens {
        let mut reached = vec![false; len + 1];
        for at in (0..=len).filter(|&at| current.get(at).copied().unwrap_or(false)) {
            step(token, &name, at, dos_star_end, &mut reached);
        }
        if !reached.iter().any(|&on| on) {
            return false;
        }
        current = reached;
    }
    current.get(len).copied().unwrap_or(false)
}

/// Reports whether `pattern` selects the file whose long name is `long_name`
/// and whose short name (8.3) is `short_name`, when the file has one.
///
/// The long name and the short name are names without a directory part. The
/// comparison ignores case. A pattern without wildcards selects only a file
/// whose name is equal to it.
pub(crate) fn matches(pattern: &str, long_name: &str, short_name: Option<&str>) -> bool {
    let tokens = compile(pattern);
    matches_name(&tokens, long_name) || short_name.is_some_and(|short| matches_name(&tokens, short))
}

/// Reports whether `s` contains the wildcard `*` or `?`.
pub(crate) fn has_wildcards(s: &str) -> bool {
    s.contains(['*', '?'])
}

/// Splits a Windows path into the directory part and the last element, which
/// can hold wildcards.
///
/// The directory part ends with its last separator (`\` or `/`), or with the
/// drive designator when the path is a drive letter followed by a name
/// (`C:x*` gives `C:` and `x*`). The directory part is empty when the path
/// has neither. The two parts always join to the original path.
pub(crate) fn split_dir_and_pattern(path: &str) -> (&str, &str) {
    let bytes = path.as_bytes();
    let cut = match path.rfind(['\\', '/']) {
        Some(index) => index + 1,
        None if matches!(bytes, [drive, b':', ..] if drive.is_ascii_alphabetic()) => 2,
        None => 0,
    };
    path.split_at(cut)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;

    /// Cases of `matches`: pattern, long name, short name, expected result.
    const CASES: &[(&str, &str, Option<&str>, bool)] = &[
        ("*", "abc", None, true),
        ("*", "a.b", None, true),
        ("*", "", None, true),
        ("*.*", "abc", None, true),
        ("*.*", "a.b", None, true),
        ("*.*", "a.b.c", None, true),
        ("*.*", ".hidden", None, true),
        ("*.*", "abc.", None, true),
        ("*.*", "", None, true),
        ("*.", "abc", None, true),
        ("*.", "a.b", None, false),
        ("*.", "abc.", None, true),
        ("*.", ".a", None, false),
        ("*.txt", "a.txt", None, true),
        ("*.txt", "A.TXT", None, true),
        ("*.txt", "a.txt.bak", None, false),
        ("*.txt", "atxt", None, false),
        ("*.txt", "a.b.txt", None, true),
        ("*.txt", ".txt", None, true),
        ("*.txt", "txt", None, false),
        ("*.tar.gz", "x.tar.gz", None, true),
        ("*.tar.gz", "a.b.tar.gz", None, true),
        ("*.tar.gz", "x.gz", None, false),
        ("*.*.txt", "a.b.txt", None, true),
        ("*.*.txt", "a.txt", None, false),
        ("data*.csv", "data_2024.csv", None, true),
        ("data*.csv", "data.csv", None, true),
        ("data*.csv", "data.bak.csv", None, true),
        ("data*.csv", "data.csv.bak", None, false),
        ("a?", "a", None, true),
        ("a?", "ab", None, true),
        ("a?", "abc", None, false),
        ("a?", "a.", None, false),
        ("?", "a", None, true),
        ("?", "ab", None, false),
        ("??", "a", None, true),
        ("??", "abc", None, false),
        ("a?c", "abc", None, true),
        ("a?c", "ac", None, false),
        ("a?c", "a.c", None, false),
        ("?.txt", "a.txt", None, true),
        ("?.txt", ".txt", None, true),
        ("?.txt", "ab.txt", None, false),
        ("???.txt", "ab.txt", None, true),
        ("???.txt", "abcd.txt", None, false),
        ("a.?", "a", None, true),
        ("a.?", "a.b", None, true),
        ("a.?", "a.", None, true),
        ("a.?", "a.bc", None, false),
        ("*.??", "a.bc", None, true),
        ("*.??", "a.bcd", None, false),
        ("abc", "abc", None, true),
        ("abc", "ABC", None, true),
        ("abc", "abcd", None, false),
        ("abc", "ab", None, false),
        ("abc.", "abc", None, true),
        ("abc.", "abc.", None, true),
        ("abc.", "abc.d", None, false),
        ("a*b", "ab", None, true),
        ("a*b", "axxb", None, true),
        ("a*b", "a.b", None, true),
        ("a*b", "abx", None, false),
        ("*a*", "bab", None, true),
        ("*a*", "bbb", None, false),
        ("a**", "abc", None, true),
        ("*?", "a", None, true),
        ("?*", "a", None, true),
        ("a*", "a", None, true),
        ("a*", "", None, false),
        ("*x", "", None, false),
        ("", "", None, true),
        ("", "a", None, false),
        ("a b", "A B", None, true),
        ("a+b", "a+b", None, true),
        ("[a]", "[a]", None, true),
        ("[a]", "a", None, false),
        ("a(b)", "a(b)", None, true),
        ("*~1*", "PROGRA~1", None, true),
        ("\u{105}*", "\u{104}bc", None, true),
        ("*\u{142}*", "za\u{17c}\u{f3}\u{142}\u{107}", None, true),
        ("*\u{141}*", "za\u{17c}\u{f3}\u{142}\u{107}", None, true),
        ("\u{3c3}", "\u{3a3}", None, true),
        ("\u{43f}\u{440}\u{438}", "\u{41f}\u{420}\u{418}", None, true),
        ("stra\u{df}e", "STRASSE", None, false),
        ("i", "\u{130}", None, false),
        ("progra~1", "Program Files", Some("PROGRA~1"), true),
        ("progra~1", "Program Files", None, false),
        ("progra~1", "Program Files", Some("PROGRA~2"), false),
        ("*.htm", "index.html", Some("INDEX~1.HTM"), true),
        ("*.htm", "index.html", None, false),
        ("*.*", "My Document.docx", Some("MYDOCU~1.DOC"), true),
        ("document*", "Document.pdf", Some("DOCUME~1.PDF"), true),
        ("docume~1.*", "Document.pdf", Some("DOCUME~1.PDF"), true),
        ("a?.txt", "abc.txt", Some("AB~1.TXT"), false),
        ("*.doc", "Report.docx", Some("REPORT~1.DOC"), true),
        ("*.", "Makefile", Some("MAKEFILE"), true),
    ];

    /// Covers the case: table cases match.
    #[test]
    fn table_cases_match() {
        assert!(CASES.len() >= 60, "the table has {} cases", CASES.len());
        for &(pattern, long, short, expected) in CASES {
            assert_eq!(
                matches(pattern, long, short),
                expected,
                "pattern {pattern:?} against {long:?} / {short:?}"
            );
        }
    }

    /// Covers the case: matching does not depend on the direction of case.
    #[test]
    fn matching_does_not_depend_on_the_direction_of_case() {
        assert!(matches("README.MD", "readme.md", None));
        assert!(matches("readme.md", "README.MD", None));
        assert!(matches("ReadMe.Md", "rEaDmE.mD", None));
    }

    /// Covers the case: many stars against a long name finish.
    #[test]
    fn many_stars_against_a_long_name_finish() {
        let name = "a".repeat(2000);
        assert!(matches("*a*a*a*b", &format!("{name}b"), None));
        assert!(!matches("*a*a*a*b", &name, None));
    }

    /// Covers the case: has wildcards detects star and question mark.
    #[test]
    fn has_wildcards_detects_star_and_question_mark() {
        assert!(has_wildcards("*"));
        assert!(has_wildcards("a?"));
        assert!(has_wildcards("dir\\*.txt"));
        assert!(!has_wildcards("file.txt"));
        assert!(!has_wildcards(""));
        assert!(!has_wildcards("[a]+(b)"));
    }

    /// Covers the case: split without directory.
    #[test]
    fn split_without_directory() {
        assert_eq!(split_dir_and_pattern("*.txt"), ("", "*.txt"));
        assert_eq!(split_dir_and_pattern(""), ("", ""));
        assert_eq!(split_dir_and_pattern("1:x"), ("", "1:x"));
    }

    /// Covers the case: split keeps the last separator in the directory.
    #[test]
    fn split_keeps_the_last_separator_in_the_directory() {
        assert_eq!(
            split_dir_and_pattern("C:\\dir\\*.txt"),
            ("C:\\dir\\", "*.txt")
        );
        assert_eq!(split_dir_and_pattern("dir/sub/x?"), ("dir/sub/", "x?"));
        assert_eq!(split_dir_and_pattern("a\\b/c*"), ("a\\b/", "c*"));
        assert_eq!(split_dir_and_pattern("\\x*"), ("\\", "x*"));
        assert_eq!(split_dir_and_pattern("..\\*"), ("..\\", "*"));
        assert_eq!(
            split_dir_and_pattern("\\\\srv\\share\\*"),
            ("\\\\srv\\share\\", "*")
        );
    }

    /// Covers the case: split handles drive designators.
    #[test]
    fn split_handles_drive_designators() {
        assert_eq!(split_dir_and_pattern("C:x*"), ("C:", "x*"));
        assert_eq!(split_dir_and_pattern("C:"), ("C:", ""));
        assert_eq!(split_dir_and_pattern("C:\\"), ("C:\\", ""));
        assert_eq!(split_dir_and_pattern("a:b\\c"), ("a:b\\", "c"));
        assert_eq!(split_dir_and_pattern("dir\\"), ("dir\\", ""));
    }

    /// Covers the case: split parts join to the path.
    #[test]
    fn split_parts_join_to_the_path() {
        for path in [
            "C:x*",
            "a\\b",
            "a/b/c?",
            "x",
            "",
            "C:\\a\\",
            "\u{142}\\\u{105}*",
        ] {
            let (dir, name) = split_dir_and_pattern(path);
            assert_eq!(format!("{dir}{name}"), path);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
