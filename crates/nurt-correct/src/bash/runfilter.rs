// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::runfilter
// Responsibility:   `head`, `tail` and `grep` after a program as the parameters `head`, `tail` and `filter` of `run`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `head`, `tail` and `grep` after a program as the parameters `head`,
//! `tail` and `filter` of `run`.
//!
//! The output of a program is not a list of line records, so a stage of the
//! table cannot follow it. The three commands that shells put after a program
//! to shorten its output are the parameters of `run` that do the same:
//! `make | tail -20` is `run ["make"] tail: 20`, `… | head -5` is `head: 5`
//! and `… | grep -i error` is `filter: /error/i`. A form with another flag,
//! with a file, with a number that is not a count of lines from the start or
//! the end, with a pattern that is not a plain regular expression, or with a
//! parameter that the program already has, has no such translation.

use nurt_contracts::ast::Expr;
use nurt_contracts::report::CorrectionClass;

use super::session::{Session, Variants, named};
use super::syntax::Simple;

/// Rule of a stage that is folded into the preceding stage.
const PIPE_RULE: &str = "B24";

/// Count of lines that `head` and `tail` show without `-n`.
const DEFAULT_LINES: i64 = 10;

/// Largest count of lines that is translated.
const MAX_LINES: i64 = 100_000;

/// Characters that have a meaning in an extended regular expression and are
/// plain characters in a basic one.
const EXTENDED_ONLY: [char; 6] = ['+', '?', '|', '(', ')', '{'];

/// Folds the command `name` (`head`, `tail` or `grep`) into the preceding
/// `run` stage; `false`, with `previous` unchanged, when the form has no such
/// translation.
pub(crate) fn fold(
    session: &Session<'_>,
    simple: &Simple,
    name: &str,
    previous: &mut Variants,
) -> bool {
    if !simple.redirects.is_empty()
        || !simple.assignments.is_empty()
        || simple
            .words
            .iter()
            .any(|word| word.value.has_unquoted_glob())
    {
        return false;
    }
    let Some(words) = simple
        .words
        .iter()
        .skip(1)
        .map(|word| word.value.literal())
        .collect::<Option<Vec<String>>>()
    else {
        return false;
    };
    let Some((parameter, value, text)) = parameter(name, &words) else {
        return false;
    };
    let follows_run = previous.0.iter().all(|piece| {
        piece.kind == "exec"
            && piece.stages.last().is_some_and(|stage| {
                stage.name == "run"
                    && !stage
                        .args
                        .iter()
                        .any(|arg| arg.name.as_deref() == Some(parameter))
            })
    });
    if !follows_run {
        return false;
    }
    for piece in &mut previous.0 {
        if let Some(stage) = piece.stages.last_mut() {
            stage.args.push(named(parameter, value.clone()));
        }
    }
    session.record(
        PIPE_RULE,
        CorrectionClass::Certain,
        simple.span,
        text,
        "pipe",
    );
    true
}

/// The parameter of `run`, its value and its written form for the words of
/// the command.
fn parameter(name: &str, words: &[String]) -> Option<(&'static str, Expr, String)> {
    match name {
        "head" | "tail" => {
            let count = lines(words)?;
            let parameter = if name == "head" { "head" } else { "tail" };
            Some((
                parameter,
                Expr::Int {
                    v: count,
                    span: None,
                },
                format!("{parameter}: {count}"),
            ))
        }
        "grep" => {
            let (pattern, ignore_case) = pattern(words)?;
            let flags = if ignore_case { "i" } else { "" };
            let text = format!("filter: /{}/{flags}", pattern.replace('/', "\\/"));
            Some((
                "filter",
                Expr::Regex {
                    v: pattern,
                    flags: flags.to_owned(),
                    span: None,
                },
                text,
            ))
        }
        _ => None,
    }
}

/// The count of lines of `head` or `tail`: none, `-n N`, `-nN`, `-N` or
/// `--lines=N`; a count with a sign (`tail -n +5`) is another meaning.
fn lines(words: &[String]) -> Option<i64> {
    let number = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| text.parse::<i64>().ok())
            .flatten()
            .filter(|count| (1..=MAX_LINES).contains(count))
    };
    match words {
        [] => Some(DEFAULT_LINES),
        [one] => one
            .strip_prefix("--lines=")
            .or_else(|| one.strip_prefix("-n"))
            .or_else(|| one.strip_prefix('-'))
            .and_then(number),
        [flag, value] if matches!(flag.as_str(), "-n" | "--lines") => number(value),
        _ => None,
    }
}

/// The pattern of `grep [-i] [-E] PATTERN` and whether it ignores case; the
/// pattern is a plain regular expression, the same in the basic and the
/// extended notation unless `-E` is given.
fn pattern(words: &[String]) -> Option<(String, bool)> {
    let mut ignore_case = false;
    let mut extended = false;
    let mut operands = Vec::new();
    for word in words {
        match word.as_str() {
            "-i" | "--ignore-case" => ignore_case = true,
            "-E" | "--extended-regexp" => extended = true,
            flag if flag.starts_with('-') && flag.len() > 1 => return None,
            operand => operands.push(operand),
        }
    }
    let [pattern] = operands.as_slice() else {
        return None;
    };
    let plain = !pattern.is_empty()
        && !pattern.contains('\\')
        && (extended || !pattern.contains(EXTENDED_ONLY));
    plain.then(|| ((*pattern).to_owned(), ignore_case))
}

#[cfg(test)]
mod tests {
    use super::{lines, pattern};

    /// Converts the words to owned texts for the tests.
    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|word| (*word).to_owned()).collect()
    }

    /// Covers the case: a count of lines has the four spellings.
    #[test]
    fn a_count_of_lines_has_the_four_spellings() {
        assert_eq!(lines(&words(&[])), Some(10));
        assert_eq!(lines(&words(&["-20"])), Some(20));
        assert_eq!(lines(&words(&["-n20"])), Some(20));
        assert_eq!(lines(&words(&["-n", "20"])), Some(20));
        assert_eq!(lines(&words(&["--lines=20"])), Some(20));
        assert_eq!(lines(&words(&["--lines", "20"])), Some(20));
    }

    /// Covers the case: other counts have no translation.
    #[test]
    fn other_counts_have_no_translation() {
        for list in [
            &["-n", "+5"][..],
            &["-n"],
            &["-n", "0"],
            &["-n", "1000000"],
            &["-c", "5"],
            &["-f"],
            &["a.log"],
            &["-n", "5", "a.log"],
        ] {
            assert_eq!(lines(&words(list)), None, "{list:?}");
        }
    }

    /// Covers the case: a plain pattern is a regular expression.
    #[test]
    fn a_plain_pattern_is_a_regular_expression() {
        assert_eq!(
            pattern(&words(&["error"])),
            Some(("error".to_owned(), false))
        );
        assert_eq!(
            pattern(&words(&["-i", "warn.*disk"])),
            Some(("warn.*disk".to_owned(), true))
        );
        assert_eq!(
            pattern(&words(&["-E", "a|b"])),
            Some(("a|b".to_owned(), false))
        );
    }

    /// Covers the case: other patterns have no translation.
    #[test]
    fn other_patterns_have_no_translation() {
        for list in [
            &["a|b"][..],
            &["a\\(b"],
            &["-v", "a"],
            &["-c", "a"],
            &["-e", "a"],
            &["a", "file"],
            &[],
        ] {
            assert_eq!(pattern(&words(list)), None, "{list:?}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
