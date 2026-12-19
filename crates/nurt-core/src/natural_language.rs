// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::natural_language
// Responsibility:   Sentences in Polish and English that are not programs run as the program that the rules of intents give.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Sentences that are not programs.
//!
//! A text that does not compile and is a sentence in Polish or in English
//! (`pokaż 10 największych plików w crates`) is given to the rules of
//! [`crate::intent`]. When exactly one program that the rules give compiles,
//! the call runs it and the report names it in `ran`. When several compile,
//! the error of the call lists them as `candidates`, which `accept` runs. When
//! none does, the error stands as it was.

use nurt_contracts::error::{Candidate, Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;

use crate::engine::{Engine, Prepared, request_config};
use crate::frontend::Compiled;
use crate::intent::{Reading, interpret};

/// Errors of a text that is not a program of Nurt: the words of a sentence are
/// not commands, parameters or values.
const SENTENCE_ERRORS: [ErrorCode; 10] = [
    ErrorCode::Ambiguous,
    ErrorCode::Syntax,
    ErrorCode::Lexical,
    ErrorCode::UnknownCommand,
    ErrorCode::UnknownParam,
    ErrorCode::UnknownValue,
    ErrorCode::InvalidValue,
    ErrorCode::MissingParam,
    ErrorCode::Type,
    ErrorCode::UnknownName,
];

/// Characters that a program has and a sentence has not.
const PROGRAM_CHARACTERS: [char; 9] = ['{', '}', '=', '[', ']', '(', ')', '@', '$'];

/// What the rules made of a text that does not compile.
pub(crate) enum Understood {
    /// One program that compiles; the call runs it.
    Program(Box<Compiled>),
    /// Several programs that compile; the error offers them.
    Choices(Vec<Candidate>),
    /// The rules give no program that compiles.
    Nothing,
}

/// Whether `text` with the error of its compilation can be a sentence: at
/// least two words, none of the marks of a program, an error that a sentence
/// gives, and a first word that is not the name of a command of a group: a word
/// of a sentence has no dot, so `git.commit "/repo"` without its message keeps
/// its own error. An error that already offers programs to resend (a command
/// name with a likely typing error, `remvoe "old.log"`) is the reading of a
/// program: it keeps its candidates, and no rule of the sentences may run
/// another program in their place.
fn can_be_a_sentence(error: &Error, text: &str) -> bool {
    SENTENCE_ERRORS.contains(&error.code())
        && error.candidates.is_empty()
        && text.split_whitespace().count() >= 2
        && !text.split_whitespace().next().is_some_and(is_group_command)
        && !text.contains("|>")
        && !text.contains(PROGRAM_CHARACTERS)
        && !text.split_whitespace().any(|word| word.ends_with(':'))
        && !text.trim_start().starts_with(['#', '"'])
}

/// Whether `word` has the form of the name of a command of a group: two or
/// more names joined by dots, for example `git.commit` or `archive.extract`.
fn is_group_command(word: &str) -> bool {
    let mut parts = word.split('.');
    let named = |part: &str| {
        part.starts_with(|first: char| first.is_ascii_lowercase())
            && part.chars().all(|letter| {
                letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_'
            })
    };
    word.contains('.') && parts.all(named)
}

impl Engine {
    /// Gives a text that does not compile to the rules of intents. The error
    /// of the compilation is the one that the caller keeps when the rules
    /// understand nothing.
    pub(crate) fn natural_language(
        &self,
        error: &Error,
        text: &str,
        variant: Option<SyntaxVariant>,
        prepared: &Prepared,
    ) -> Understood {
        if !can_be_a_sentence(error, text) {
            return Understood::Nothing;
        }
        let config = request_config(prepared);
        let mut compiling: Vec<(Reading, Compiled)> = interpret(text)
            .into_iter()
            .filter_map(|reading| {
                let compiled = self
                    .inner
                    .frontend
                    .compile(&reading.program, variant, &config)
                    .ok()?;
                Some((reading, compiled))
            })
            .collect();
        // A program that changes the world is offered and never run from a
        // sentence: the caller sees it and accepts it.
        if compiling.len() > 1
            || compiling
                .iter()
                .any(|(_, compiled)| crate::context_fill::changes_the_world(compiled))
        {
            return Understood::Choices(candidates(compiling));
        }
        match compiling.pop() {
            Some((reading, mut compiled)) => {
                compiled.ran = Some(reading.program);
                Understood::Program(Box::new(compiled))
            }
            None => Understood::Nothing,
        }
    }
}

/// The readings as the ranked programs that `accept` runs.
fn candidates(readings: Vec<(Reading, Compiled)>) -> Vec<Candidate> {
    (1..)
        .zip(readings)
        .map(|(rank, (reading, _))| Candidate {
            rank,
            reference: None,
            program: reading.program,
            why: Some(reading.why),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An error of the kind that a sentence gives.
    fn unknown_command() -> Error {
        Error::new(ErrorCode::UnknownCommand, "unknown command")
    }

    /// A sentence of words is a candidate; a program with marks is not.
    #[test]
    fn a_sentence_is_told_from_a_program() {
        let error = unknown_command();
        assert!(can_be_a_sentence(&error, "show the largest files"));
        assert!(!can_be_a_sentence(&error, "show"));
        assert!(!can_be_a_sentence(&error, "find \"/x\" |> count"));
        assert!(!can_be_a_sentence(&error, "find /x glob: foo"));
        assert!(!can_be_a_sentence(&error, "let a = 1"));
    }

    /// A command of a group without a required parameter is a program, not a
    /// sentence: it keeps the error of the binder.
    #[test]
    fn a_command_of_a_group_is_not_a_sentence() {
        let error = Error::new(ErrorCode::MissingParam, "missing parameter");
        assert!(!can_be_a_sentence(&error, "git.commit \"/srv/repo\""));
        assert!(!can_be_a_sentence(&error, "git.stage /srv/repo"));
        assert!(!can_be_a_sentence(&error, "archive.extract /tmp/a.zip"));
        assert!(can_be_a_sentence(&error, "show the largest files in docs"));
        assert!(!is_group_command("file.txt."));
        assert!(is_group_command("session.summary"));
    }

    /// An error that a sentence does not give leaves the text alone.
    #[test]
    fn other_errors_leave_the_text_alone() {
        let error = Error::new(ErrorCode::NotFound, "no such file");
        assert!(!can_be_a_sentence(&error, "show the largest files"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
