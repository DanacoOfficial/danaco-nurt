// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::program
// Responsibility:   Separation of the options of `run` written after the words of a program line.
// Dependencies:     catalog, lex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Separation of the options of `run` written after the words of a program
//! line.
//!
//! A program line such as `make test -j4 cwd: "/srv/app" timeout: 10m` is the
//! words of the program followed by named parameters of `run`. The words are
//! read with the quoting of the shell; the parameters are Nurt text and stay
//! as written.

use super::catalog::is_run_parameter;
use super::lex::{PosixTokenKind, lex};

/// Splits a program line at the first named parameter of `run`.
///
/// The parameter is a bare word `name:` after the program name, where `name`
/// is a parameter of `run`. Returns the words of the program and the text of
/// the parameters, which is empty when the line has none. A line of several
/// lines is not split.
pub(crate) fn split_run_options(source: &str) -> (&str, &str) {
    if source.contains('\n') {
        return (source, "");
    }
    let Ok(tokens) = lex(source) else {
        return (source, "");
    };
    let start = tokens
        .iter()
        .filter_map(|token| match &token.kind {
            PosixTokenKind::Word(word) => Some((word, token.span.column)),
            _ => None,
        })
        .skip(1)
        .find(|(word, _)| {
            word.is_bare() && word.raw.strip_suffix(':').is_some_and(is_run_parameter)
        })
        .and_then(|(_, column)| {
            let skipped = usize::try_from(column).ok()?.checked_sub(1)?;
            source.char_indices().nth(skipped).map(|(offset, _)| offset)
        });
    match start {
        Some(offset) => (source[..offset].trim_end(), &source[offset..]),
        None => (source, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::split_run_options;

    #[test]
    fn line_without_options_is_not_split() {
        assert_eq!(split_run_options("make test -j4"), ("make test -j4", ""));
    }

    #[test]
    fn options_start_at_the_first_parameter_of_run() {
        assert_eq!(
            split_run_options("make test cwd: \"/srv/app\" timeout: 10m"),
            ("make test", "cwd: \"/srv/app\" timeout: 10m")
        );
    }

    #[test]
    fn word_that_is_not_a_parameter_of_run_stays_a_word() {
        assert_eq!(split_run_options("echo error: x"), ("echo error: x", ""));
    }

    #[test]
    fn program_name_is_never_an_option() {
        assert_eq!(split_run_options("cwd: \"/a\""), ("cwd: \"/a\"", ""));
    }

    #[test]
    fn quoted_word_with_a_colon_is_a_word() {
        assert_eq!(
            split_run_options("echo \"cwd:\" timeout: 5s"),
            ("echo \"cwd:\"", "timeout: 5s")
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
