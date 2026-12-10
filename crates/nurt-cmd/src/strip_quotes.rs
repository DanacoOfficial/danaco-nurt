// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::strip_quotes
// Responsibility:   Quote rule of the command line after cmd /C and cmd /K.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Quote rule of the command line after `cmd /C` and `cmd /K`.
//!
//! The text after the switch `/C` or `/K` is processed as one command line.
//! Before it is parsed, cmd.exe applies a rule to its quotation marks (the
//! rule is described in the output of `cmd /?`):
//!
//! 1. The quotation marks are kept when all of the following hold: the switch
//!    `/S` is absent; the line has exactly two quotation marks; no character
//!    of `& < > ( ) @ ^ |` stands between them; at least one white space
//!    character (a space or a tab) stands between them; the text between them
//!    is the name of an executable file.
//! 2. Otherwise, when the first character of the line (after any leading
//!    white space) is a quotation mark, that character and the last quotation
//!    mark of the line are removed; the text after the last quotation mark is
//!    kept. A line whose first character is not a quotation mark is not
//!    changed. A line with a single quotation mark, which is the first
//!    character, loses it.
//!
//! The switch `/S` selects rule 2 for every line; it does not remove quotation
//! marks from a line that does not start with one. The design document of the
//! package words the effect of `/S` as "the first and the last quotation mark
//! are always removed"; the behavior described here follows `cmd /?`, and
//! the recording of the reference interpreter (oracle) is to confirm it.
//!
//! Condition 5 of rule 1 depends on the file system, so the caller supplies it
//! as a predicate.

use std::borrow::Cow;

/// Characters that stop rule 1 when they stand between the two quotation marks.
const SPECIAL: [char; 8] = ['&', '<', '>', '(', ')', '@', '^', '|'];

/// White space characters of the rule: a space and a tab.
const WHITESPACE: [char; 2] = [' ', '\t'];

/// Applies the quote rule of `cmd /C` and `cmd /K` to `cmdline`, the text
/// that follows the switch, and returns the line that cmd.exe parses.
///
/// `s_flag` is true when the switch `/S` is present. `is_executable` receives
/// the text between the two quotation marks (without them) and tells whether
/// it is the name of an executable file; it is called only when the other
/// conditions of rule 1 hold. The result borrows `cmdline` when the line is
/// not changed. Leading white space is kept when quotation marks are removed.
pub(crate) fn strip_quotes<'a>(
    cmdline: &'a str,
    s_flag: bool,
    is_executable: &dyn Fn(&str) -> bool,
) -> Cow<'a, str> {
    let start = cmdline.len() - cmdline.trim_start_matches(WHITESPACE).len();
    if !cmdline[start..].starts_with('"') {
        return Cow::Borrowed(cmdline);
    }
    if !s_flag && quotes_are_kept(cmdline, is_executable) {
        return Cow::Borrowed(cmdline);
    }
    let last = cmdline.rfind('"').unwrap_or(start);
    let mut out = String::with_capacity(cmdline.len());
    out.push_str(&cmdline[..start]);
    if last > start {
        out.push_str(&cmdline[start + 1..last]);
    }
    out.push_str(&cmdline[last + 1..]);
    Cow::Owned(out)
}

/// Reports whether rule 1 keeps the quotation marks of `cmdline`, whose
/// conditions other than the absence of `/S` are checked here.
fn quotes_are_kept(cmdline: &str, is_executable: &dyn Fn(&str) -> bool) -> bool {
    let mut marks = cmdline.match_indices('"').map(|(index, _)| index);
    let (Some(first), Some(second), None) = (marks.next(), marks.next(), marks.next()) else {
        return false;
    };
    let inner = &cmdline[first + 1..second];
    inner.contains(WHITESPACE) && !inner.contains(SPECIAL) && is_executable(inner)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    /// Row of the case table.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        /// Identifier of the case.
        id: String,
        /// Text after the switch.
        cmdline: String,
        /// Whether the switch `/S` is present.
        s_flag: bool,
        /// Names that count as executable files.
        executables: Vec<String>,
        /// Expected line.
        expected: String,
    }

    /// Case table.
    #[derive(Deserialize)]
    struct Table {
        /// Rows.
        case: Vec<Case>,
    }

    /// Covers the case: table cases match.
    #[test]
    fn table_cases_match() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/cmd/units/strip-quotes.toml"
        );
        let text = std::fs::read_to_string(path).unwrap();
        let table: Table = toml::from_str(&text).unwrap();
        assert!(
            table.case.len() >= 40,
            "the table has {} cases",
            table.case.len()
        );
        let mut ids = BTreeSet::new();
        for case in &table.case {
            assert!(ids.insert(case.id.clone()), "duplicate id {}", case.id);
            let known = |name: &str| {
                case.executables
                    .iter()
                    .any(|e| e.eq_ignore_ascii_case(name))
            };
            let got = strip_quotes(&case.cmdline, case.s_flag, &known);
            assert_eq!(got, case.expected.as_str(), "case {}", case.id);
        }
    }

    /// Covers the case: unchanged line is borrowed.
    #[test]
    fn unchanged_line_is_borrowed() {
        let line = "echo \"a b\"";
        assert!(matches!(
            strip_quotes(line, false, &|_| false),
            Cow::Borrowed(_)
        ));
        let kept = "\"a b\" x";
        assert!(matches!(
            strip_quotes(kept, false, &|_| true),
            Cow::Borrowed(_)
        ));
    }

    /// Covers the case: changed line is owned.
    #[test]
    fn changed_line_is_owned() {
        assert!(matches!(
            strip_quotes("\"a b\" x", false, &|_| false),
            Cow::Owned(_)
        ));
    }

    /// Covers the case: predicate receives the text between the quotes.
    #[test]
    fn predicate_receives_the_text_between_the_quotes() {
        let seen = RefCell::new(Vec::new());
        let probe = |name: &str| {
            seen.borrow_mut().push(name.to_string());
            true
        };
        let out = strip_quotes("\"C:\\My Dir\\p.exe\" /x", false, &probe);
        assert_eq!(out, "\"C:\\My Dir\\p.exe\" /x");
        assert_eq!(*seen.borrow(), vec!["C:\\My Dir\\p.exe".to_string()]);
    }

    /// Covers the case: predicate is not called when another condition fails.
    #[test]
    fn predicate_is_not_called_when_another_condition_fails() {
        let calls = RefCell::new(0_u32);
        let probe = |_: &str| {
            *calls.borrow_mut() += 1;
            true
        };
        let lines = [
            "dir",
            "\"nospace\" x",
            "\"a b\" \"c d\"",
            "\"a&b c\"",
            "echo \"a b\"",
            "",
        ];
        for line in lines {
            let _ = strip_quotes(line, false, &probe);
        }
        let _ = strip_quotes("\"a b\" x", true, &probe);
        assert_eq!(*calls.borrow(), 0);
    }

    /// Covers the case: executable check is the last condition.
    #[test]
    fn executable_check_is_the_last_condition() {
        let calls = RefCell::new(0_u32);
        let probe = |_: &str| {
            *calls.borrow_mut() += 1;
            false
        };
        let out = strip_quotes("\"a b\" x", false, &probe);
        assert_eq!(out, "a b x");
        assert_eq!(*calls.borrow(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
