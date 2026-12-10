// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::ask
// Responsibility:   The command `ask`: a question to the user at a terminal, with a free answer or a choice.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `ask`: a question to the user at a terminal.
//!
//! `ask "Name: "` writes the question to the standard error output and reads
//! one line from the standard input, as `read -p` of a shell and `Read-Host`
//! do. With `choices` the question is a menu, as `select` of a shell is: the
//! answer is the number of a choice or its text, and the result is the text of
//! the choice. A call without a terminal for the user (an agent, a script that
//! runs from a pipe, a service) has nobody to ask, and `ask` ends with
//! `E_INTERACTIVE` and the form that works without a terminal: the value is a
//! parameter of the script.

use std::io::{BufRead, Write};
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::Evaluation;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageData, StageDescriptor,
    StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, Value};

/// Name of the parameter with the question.
const PROMPT: &str = "prompt";
/// Name of the parameter with the choices of a menu.
const CHOICES: &str = "choices";
/// Name of the parameter with the answer of an empty line.
const DEFAULT: &str = "default";
/// How many answers that are not a choice end the question.
const ATTEMPTS: usize = 3;

/// `ask prompt [choices: […]] [default: text]`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Ask;

impl StageImpl for Ask {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "ask".to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the stage and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        if args.expr(PROMPT).is_none() && args.value(PROMPT).is_none() {
            return Err(Error::new(
                ErrorCode::MissingParam,
                "`ask` needs the text of the question",
            ));
        }
        Ok(StaticInfo::default())
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Ask {
    /// Runs the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let prompt = text_of(args, PROMPT, ctx)?.ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                "`ask` needs the text of the question",
            )
        })?;
        let default = text_of(args, DEFAULT, ctx)?;
        let choices = choices_of(args, ctx)?;
        if !nurt_proc::terminal::session_is_interactive() {
            return Err(without_terminal(&prompt, &choices));
        }
        let stdin = std::io::stdin();
        let mut input = stdin.lock();
        let mut out = std::io::stderr();
        let answer = converse(&prompt, &choices, default.as_deref(), &mut input, &mut out)?;
        let record = Record::from(Evaluation {
            value: Value::Text(answer),
            kind: "text".to_owned(),
        });
        Ok(StageOutput {
            data: StageData::Records(RecordStream::from_records(vec![record])),
            header: None,
            order: None,
            render: None,
        })
    }
}

/// The text value of a parameter, when the call gives one.
fn text_of(args: &BoundArgs, name: &str, ctx: &ExecCtx) -> Result<Option<String>> {
    match args.eval(name, None, ctx)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text)) => Ok(Some(text)),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!("`{name}` of `ask` is text, found {}", other.type_name()),
        )),
    }
}

/// The choices of a menu; empty for a free question.
fn choices_of(args: &BoundArgs, ctx: &ExecCtx) -> Result<Vec<String>> {
    match args.eval(CHOICES, None, ctx)? {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::List(items)) => items
            .into_iter()
            .map(|item| match item {
                Value::Text(text) => Ok(text),
                other => Err(Error::new(
                    ErrorCode::Type,
                    format!("`choices` of `ask` holds text, found {}", other.type_name()),
                )),
            })
            .collect(),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!("`choices` of `ask` is a list, found {}", other.type_name()),
        )),
    }
}

/// The error of a question that nobody can answer.
fn without_terminal(prompt: &str, choices: &[String]) -> Error {
    let note = if choices.is_empty() {
        String::new()
    } else {
        format!(" and give `enum({})` as its type", choices.join(", "))
    };
    Error::new(
        ErrorCode::Interactive,
        format!(
            "`ask` needs a terminal and this call has none; make the answer to {prompt:?} a parameter of the script{note}, and give it on the command line: `nurt run script.nurt answer: \"value\"`"
        ),
    )
    .with_problem("ask_without_terminal")
    .with_fix("params {\n    answer: text\n}".to_owned())
}

/// Writes the question to `out` and reads the answer from `input`.
///
/// A free question returns the line without its line ending; an empty line
/// is the `default` when there is one. A menu lists the choices with their
/// numbers and returns the text of the choice that the answer names, by number
/// or by text; an empty line is the default when it is one of the choices.
/// An answer that is not a choice is asked again, up to [`ATTEMPTS`] times.
///
/// # Errors
///
/// `E_INTERACTIVE` when the input ends before an answer, `E_INVALID_VALUE`
/// when no answer is a choice, and the error of the input or of the output.
pub(crate) fn converse(
    prompt: &str,
    choices: &[String],
    default: Option<&str>,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<String> {
    let io_error = |error: std::io::Error| {
        Error::new(
            ErrorCode::Internal,
            format!("`ask` cannot use the terminal: {error}"),
        )
    };
    for (position, choice) in choices.iter().enumerate() {
        writeln!(out, "{}) {choice}", position + 1).map_err(io_error)?;
    }
    for attempt in 0..ATTEMPTS {
        let written = match default {
            Some(default) => write!(out, "{prompt} [{default}] "),
            None => write!(out, "{prompt}"),
        };
        written.and_then(|()| out.flush()).map_err(io_error)?;
        let mut line = String::new();
        let read = input.read_line(&mut line).map_err(io_error)?;
        if read == 0 {
            return Err(Error::new(
                ErrorCode::Interactive,
                "the input ended before the answer to `ask`",
            ));
        }
        let answer = line.trim_end_matches(['\n', '\r']);
        let chosen = if answer.is_empty() {
            default.map(str::to_owned)
        } else {
            Some(answer.to_owned())
        };
        if choices.is_empty() {
            return Ok(chosen.unwrap_or_default());
        }
        if let Some(text) = chosen.as_deref().and_then(|text| pick(choices, text)) {
            return Ok(text);
        }
        if attempt + 1 < ATTEMPTS {
            writeln!(out, "not a choice").map_err(io_error)?;
        }
    }
    Err(Error::new(
        ErrorCode::InvalidValue,
        format!(
            "no answer to `ask` was one of the {} choices",
            choices.len()
        ),
    ))
}

/// The choice that an answer names: its number from 1, or its text.
fn pick(choices: &[String], answer: &str) -> Option<String> {
    if let Ok(number) = answer.trim().parse::<usize>() {
        return number
            .checked_sub(1)
            .and_then(|index| choices.get(index))
            .cloned();
    }
    choices
        .iter()
        .find(|choice| choice.as_str() == answer)
        .cloned()
}

/// Registers the stage.
pub(crate) fn stage() -> Arc<dyn StageImpl> {
    Arc::new(Ask)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// Returns the menu of choices used by the tests.
    fn menu() -> Vec<String> {
        vec!["red".to_owned(), "green".to_owned(), "blue".to_owned()]
    }

    /// Runs the ask stage with the answers and returns its result and its output.
    fn ask(answers: &str, choices: &[String], default: Option<&str>) -> (Result<String>, String) {
        let mut input = Cursor::new(answers.as_bytes().to_vec());
        let mut out = Vec::new();
        let result = converse("Colour? ", choices, default, &mut input, &mut out);
        (result, String::from_utf8(out).unwrap())
    }

    /// Covers the case: a free question returns the line.
    #[test]
    fn a_free_question_returns_the_line() {
        let (answer, shown) = ask("Ada\n", &[], None);
        assert_eq!(answer.unwrap(), "Ada");
        assert_eq!(shown, "Colour? ");
    }

    /// Covers the case: an empty line is the default.
    #[test]
    fn an_empty_line_is_the_default() {
        let (answer, shown) = ask("\n", &[], Some("blue"));
        assert_eq!(answer.unwrap(), "blue");
        assert_eq!(shown, "Colour?  [blue] ");
    }

    /// Covers the case: a menu takes a number or a text.
    #[test]
    fn a_menu_takes_a_number_or_a_text() {
        assert_eq!(ask("2\n", &menu(), None).0.unwrap(), "green");
        assert_eq!(ask("blue\n", &menu(), None).0.unwrap(), "blue");
        let (_, shown) = ask("1\n", &menu(), None);
        assert!(shown.starts_with("1) red\n2) green\n3) blue\n"), "{shown}");
    }

    /// Covers the case: a menu asks again after an answer that is not a choice.
    #[test]
    fn a_menu_asks_again_after_an_answer_that_is_not_a_choice() {
        let (answer, shown) = ask("9\npurple\n3\n", &menu(), None);
        assert_eq!(answer.unwrap(), "blue");
        assert_eq!(shown.matches("not a choice").count(), 2);
    }

    /// Covers the case: a menu gives up after three answers that are not choices.
    #[test]
    fn a_menu_gives_up_after_three_answers_that_are_not_choices() {
        let error = ask("0\nx\ny\n", &menu(), None).0.unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: a menu takes the default on an empty line.
    #[test]
    fn a_menu_takes_the_default_on_an_empty_line() {
        assert_eq!(ask("\n", &menu(), Some("green")).0.unwrap(), "green");
    }

    /// Covers the case: an input that ends is an interactive error.
    #[test]
    fn an_input_that_ends_is_an_interactive_error() {
        let error = ask("", &[], None).0.unwrap_err();
        assert_eq!(error.code(), ErrorCode::Interactive);
    }

    /// Covers the case: the refusal without a terminal gives the parameter form.
    #[test]
    fn the_refusal_without_a_terminal_gives_the_parameter_form() {
        let error = without_terminal("Name: ", &[]);
        assert_eq!(error.code(), ErrorCode::Interactive);
        assert!(
            error.message.contains("a parameter of the script"),
            "{}",
            error.message
        );
        let menu = without_terminal("Colour? ", &menu());
        assert!(menu.message.contains("enum(red, green, blue)"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
