// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::form_candidates
// Responsibility:   Ready programs for the form errors of a program: the values that the error accepts written in its place.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Ready programs for the form errors of a program.
//!
//! An unknown value, parameter or field, or an invalid value, names the
//! fragment it rejects (`found`, at the place `at`) and the names or values
//! it accepts (`expected`). Each accepted one written in place of the
//! fragment is a program; the programs that compile are offered, the
//! closest to the fragment first and those that remove or overwrite last,
//! at most three. A syntax
//! error offers the tokens of its `expected` written before `found`. One program
//! is the `fix` of the error; several are its `candidates`, which `accept`
//! runs. The code of the error stays as it is.

use std::ops::Range;

use nurt_contracts::error::{Candidate, Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;

use crate::engine::{Engine, Prepared, request_config};

/// Most programs offered for one error.
const MAX_PROGRAMS: usize = 3;

/// Accepted values that remove, overwrite or stop something; they are
/// offered after the values that only read or add.
const DESTRUCTIVE: [&str; 12] = [
    "remove",
    "delete",
    "erase",
    "drop",
    "clear",
    "reset",
    "kill",
    "stop",
    "overwrite",
    "prune",
    "purge",
    "abort",
];

/// Form errors whose `expected` lists what replaces `found`, and the syntax
/// error, whose `expected` lists the tokens that may stand before `found`.
const FORM_ERRORS: [ErrorCode; 5] = [
    ErrorCode::UnknownValue,
    ErrorCode::UnknownParam,
    ErrorCode::UnknownField,
    ErrorCode::InvalidValue,
    ErrorCode::Syntax,
];

impl Engine {
    /// Gives the form error `error` of the program `text` the programs that
    /// write one accepted value in place of `found` and compile: one program
    /// as its `fix`, several as its `candidates`. The error stays as it is
    /// when it already has a fix or candidates, or when no program compiles.
    pub(crate) fn add_form_candidates(
        &self,
        error: &mut Error,
        text: &str,
        variant: Option<SyntaxVariant>,
        prepared: &Prepared,
    ) {
        if !FORM_ERRORS.contains(&error.code())
            || !error.fix.is_empty()
            || !error.candidates.is_empty()
        {
            return;
        }
        let Some(range) = found_range(error, text) else {
            return;
        };
        let config = request_config(prepared);
        let insert = error.code() == ErrorCode::Syntax;
        let rest = if insert { range.start } else { range.end };
        let mut values = accepted(error);
        if !insert {
            let found = &text[range.clone()];
            // A name of which the written word is a whole part (`id` of
            // `checkpoint_id`) is the likeliest meaning, though far by
            // spelling, so it goes before the names that are only near.
            values.sort_by_cached_key(|value| {
                let destructive = DESTRUCTIVE.contains(&value.as_str());
                (
                    destructive,
                    !is_whole_part(found, value),
                    crate::refusal::edit_distance(found, value),
                )
            });
            if error.code() == ErrorCode::UnknownField {
                let stage = stage_around(text, &range);
                values.retain(|value| !selects_already(stage, value));
            }
        }
        let programs: Vec<(String, String)> = values
            .into_iter()
            .map(|value| {
                let program = format!("{}{value}{}", &text[..range.start], &text[rest..]);
                (value, program)
            })
            .filter(|(_, program)| {
                self.inner
                    .frontend
                    .compile(program, variant, &config)
                    .is_ok()
            })
            .map(|(value, program)| (value, self.on_one_line(program, variant, &config)))
            .take(MAX_PROGRAMS)
            .collect();
        let found = text[range].to_owned();
        if let [(_, only)] = programs.as_slice() {
            error.fix.push(only.clone());
            return;
        }
        let place = if insert { "before" } else { "for" };
        for (rank, (value, program)) in (1..).zip(programs) {
            error.candidates.push(Candidate {
                rank,
                reference: None,
                program,
                why: Some(format!("Writes `{value}` {place} `{found}`.")),
            });
        }
    }
}

impl Engine {
    /// The program printed on one line when its text spans several lines
    /// only because a text literal holds a line break: a report shows a ready
    /// program on one line with the line break written `\n`, which in a raw
    /// literal `r#"…"#` would read back as the two characters `\` and `n`.
    /// The printed form quotes such a literal with escapes. The program stays
    /// as written when it does not parse or its printed form has several
    /// lines too.
    pub(crate) fn on_one_line(
        &self,
        program: String,
        variant: Option<SyntaxVariant>,
        config: &nurt_contracts::config::Config,
    ) -> String {
        if !program.trim_end().contains('\n') {
            return program;
        }
        let frontend = &self.inner.frontend;
        let Ok(tree) = frontend.parse(&program, variant, config) else {
            return program;
        };
        match frontend.print_on_one_line(&tree, variant.unwrap_or(config.syntax.variant)) {
            Ok(printed) if !printed.trim_end().contains('\n') => printed.trim_end().to_owned(),
            _ => program,
        }
    }
}

/// Whether `written` is a whole part of the name `name`, whose parts are
/// joined with `_`: `id` of `checkpoint_id`, not `id` of `hidden`.
fn is_whole_part(written: &str, name: &str) -> bool {
    name != written && name.split('_').any(|part| part == written)
}

/// The text of the stage that holds `range`: from the pipe sign before it, or
/// the start of its line, to the pipe sign after it, or the end of its line.
fn stage_around<'t>(text: &'t str, range: &Range<usize>) -> &'t str {
    let before = text.get(..range.start).unwrap_or_default();
    let piped = before.rfind("|>").map_or(0, |at| at + 2);
    let line = before.rfind('\n').map_or(0, |at| at + 1);
    let start = piped.max(line);
    let after = text.get(range.end..).unwrap_or_default();
    let piped = after.find("|>").unwrap_or(after.len());
    let line = after.find('\n').unwrap_or(after.len());
    let end = range.end + piped.min(line);
    text.get(start..end).unwrap_or_default()
}

/// Whether the stage `stage` is a `select` that already names the field
/// `field`: writing the field once more in place of an unknown one would
/// give a program that lists it twice.
fn selects_already(stage: &str, field: &str) -> bool {
    let mut words = stage
        .split(|sign: char| !(sign.is_alphanumeric() || sign == '_' || sign == '.'))
        .filter(|word| !word.is_empty());
    words.next() == Some("select") && words.any(|word| word == field)
}

/// Byte range of `found` at the line and the column of the error in `text`;
/// `None` when the error has no place or the text there is not `found`.
fn found_range(error: &Error, text: &str) -> Option<Range<usize>> {
    let found = error.found.as_deref().filter(|found| !found.is_empty())?;
    let at = error.at?;
    let line = usize::try_from(at.line?).ok()?.checked_sub(1)?;
    let column = usize::try_from(at.column?).ok()?.checked_sub(1)?;
    let line_start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    let offset = text
        .get(line_start..)?
        .char_indices()
        .nth(column)
        .map(|(offset, _)| offset)?;
    let start = line_start + offset;
    text.get(start..)?
        .starts_with(found)
        .then(|| start..start + found.len())
}

/// The names or values that `expected` of the error lists as text; for the
/// syntax error only the tokens written between backticks, without them,
/// since its other entries name a kind of element, such as `command`.
fn accepted(error: &Error) -> Vec<String> {
    let syntax = error.code() == ErrorCode::Syntax;
    error
        .expected
        .as_ref()
        .and_then(serde_json::Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(serde_json::Value::as_str)
                .filter_map(|value| {
                    if !syntax {
                        return Some(value.to_owned());
                    }
                    let token = value.strip_prefix('`')?.strip_suffix('`')?;
                    (!token.is_empty() && !token.contains('`')).then(|| token.to_owned())
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a written word is a whole part of a name joined with underscores.
    #[test]
    fn a_written_word_is_a_whole_part_of_a_name() {
        assert!(is_whole_part("id", "checkpoint_id"));
        assert!(is_whole_part("type", "start_type"));
        assert!(!is_whole_part("id", "hidden"));
        assert!(!is_whole_part("id", "id"));
    }

    /// Covers the case: the stage around a place ends at the pipe signs and the line ends.
    #[test]
    fn the_stage_around_a_place_ends_at_the_pipe_signs() {
        let text = "services |> select name state enabled |> first 3";
        let at = text.find("enabled").unwrap();
        let stage = stage_around(text, &(at..at + "enabled".len()));
        assert_eq!(stage.trim(), "select name state enabled");
        let lines = "services\nfind \"/a\" sort: nmae\ncount";
        let at = lines.find("nmae").unwrap();
        assert_eq!(stage_around(lines, &(at..at + 4)), "find \"/a\" sort: nmae");
    }

    /// Covers the case: a field that a select already names is not offered a second time.
    #[test]
    fn a_field_that_a_select_names_is_not_offered_again() {
        let stage = " select name state enabled ";
        assert!(selects_already(stage, "name"));
        assert!(selects_already(stage, "state"));
        assert!(!selects_already(stage, "start_type"));
        // A part of a longer word is not the field.
        assert!(!selects_already(" select file_name size ", "name"));
        // Another stage may name a field twice: a condition compares it.
        assert!(!selects_already(
            " filter name == \"a\" and nmae != \"b\" ",
            "name"
        ));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
