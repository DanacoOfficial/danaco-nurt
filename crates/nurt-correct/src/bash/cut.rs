// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::cut
// Responsibility:   Interpreter of `cut -d DELIMITER -f FIELDS`, a program that selects columns of lines.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Interpreter of `cut -d DELIMITER -f FIELDS`, a program that selects
//! columns of lines.
//!
//! The lines are split by `split` at the delimiter (a tab without `-d`), the
//! columns are named `f1`, `f2`, … (cells of the `row` records, as in the
//! translation of awk) and `select` keeps the ones that `-f` lists. The
//! option `-s` has no translation, because `split` keeps lines without the
//! delimiter. A list is numbers, commas and closed ranges (`1`, `1,3`, `2-4`).
//! Forms with characters or bytes (`-c`, `-b`), open ranges and delimiters of
//! more than one character have no translation, and the program runs as
//! written where the system has it.

use nurt_contracts::ast::{Expr, Stage};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::CorrectionClass;

use super::engine::{self, value_template};
use super::lex::Word;
use super::session::{Piece, Session, Variants, named, piece_text, positional};
use super::syntax::{Located, Simple};
use super::table::CommandEntry;

/// Largest column that a list may name; a larger one is not translated.
const MAX_FIELD: u32 = 256;

/// Translates the cut command to a pipeline.
pub(crate) fn translate(
    session: &Session<'_>,
    entry: &CommandEntry,
    simple: &Simple,
    words: &[Located<Word>],
    input: Option<&str>,
) -> Result<Variants, Error> {
    let parsed = engine::parse_options(session, entry, words)?;
    let delimiter = parsed
        .value_of(entry, "d")
        .and_then(|word| word.value.literal())
        .unwrap_or_else(|| "\t".to_owned());
    let list = parsed
        .value_of(entry, "f")
        .and_then(|word| word.value.literal());
    let fields = list.as_deref().and_then(parse_fields);
    let only_delimited = parsed.has(entry, "s");
    let (Some(fields), 1, false) = (fields, delimiter.chars().count(), only_delimited) else {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "no_translation",
            simple.span,
            &[("command", "cut")],
        ));
    };
    let bindings = engine::bind_operands(session, &parsed.operands, false)?;
    let mut stages = match (input, parsed.operands.as_slice()) {
        (None, [_]) => value_template(session, "cut", "source", &bindings, simple.span)?,
        (Some("line"), []) => Vec::new(),
        (None, []) => {
            return Err(session.error(
                ErrorCode::Uncorrectable,
                "standard_input",
                simple.span,
                &[("command", "cut")],
            ));
        }
        _ => {
            return Err(session.error(
                ErrorCode::Uncorrectable,
                "unsupported_stage",
                simple.span,
                &[("command", "cut")],
            ));
        }
    };
    stages.extend(columns(&delimiter, &fields));
    let piece = Piece {
        stages,
        kind: "other".to_owned(),
        why: Some("awk_fields".to_owned()),
    };
    session.assume(&entry.rule, "awk_fields");
    session.record(
        &entry.rule,
        CorrectionClass::Probable,
        simple.span,
        piece_text(&piece),
        "habit",
    );
    Ok(Variants(vec![piece]))
}

/// The stages `split DELIMITER names: [f1, …]` and `select f…` of a list of
/// columns.
fn columns(delimiter: &str, fields: &[u32]) -> Vec<Stage> {
    let last = fields.last().copied().unwrap_or(1);
    let names = (1..=last)
        .map(|number| Expr::Text {
            v: format!("f{number}"),
            span: None,
        })
        .collect();
    let split = Stage {
        name: "split".to_owned(),
        args: vec![
            positional(Expr::Text {
                v: delimiter.to_owned(),
                span: None,
            }),
            named(
                "names",
                Expr::List {
                    items: names,
                    span: None,
                },
            ),
        ],
        span: None,
    };
    let select = Stage {
        name: "select".to_owned(),
        args: fields
            .iter()
            .map(|number| {
                positional(Expr::Field {
                    name: format!("f{number}"),
                    of: Some(Box::new(Expr::Ident {
                        v: "cells".to_owned(),
                        span: None,
                    })),
                    span: None,
                })
            })
            .collect(),
        span: None,
    };
    vec![split, select]
}

/// The columns of a list such as `1`, `1,3` or `2-4`, ascending and without
/// repetitions; `None` for an empty, open or too large list.
fn parse_fields(list: &str) -> Option<Vec<u32>> {
    let mut fields = Vec::new();
    for part in list.split(',') {
        match part.split_once('-') {
            Some((from, to)) => {
                let (from, to) = (number(from)?, number(to)?);
                if from > to {
                    return None;
                }
                fields.extend(from..=to);
            }
            None => fields.push(number(part)?),
        }
    }
    fields.sort_unstable();
    fields.dedup();
    (!fields.is_empty()).then_some(fields)
}

/// A column number from 1 to [`MAX_FIELD`].
fn number(text: &str) -> Option<u32> {
    text.parse::<u32>()
        .ok()
        .filter(|value| (1..=MAX_FIELD).contains(value))
}

#[cfg(test)]
mod tests {
    use super::parse_fields;

    /// Covers the case: lists are numbers commas and closed ranges.
    #[test]
    fn lists_are_numbers_commas_and_closed_ranges() {
        assert_eq!(parse_fields("1"), Some(vec![1]));
        assert_eq!(parse_fields("3,1"), Some(vec![1, 3]));
        assert_eq!(parse_fields("2-4"), Some(vec![2, 3, 4]));
        assert_eq!(parse_fields("1,2-3,3"), Some(vec![1, 2, 3]));
    }

    /// Covers the case: open empty and oversized lists have no translation.
    #[test]
    fn open_empty_and_oversized_lists_have_no_translation() {
        for list in ["", "-3", "3-", "0", "4-2", "a", "1,", "1000"] {
            assert_eq!(parse_fields(list), None, "{list}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
