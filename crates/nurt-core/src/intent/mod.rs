// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::intent
// Responsibility:   Natural-language commands in Polish and English turned into programs of Nurt by rules and a dictionary of intents.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Natural-language commands in Polish and English.
//!
//! A sentence such as `pokaż 10 największych plików w crates` or `how many
//! python files in src` becomes a program of Nurt. The engine of Nurt does it
//! with a dictionary of intents (`lexicon`) and rules (`plan`): no model of
//! a language takes part, the same sentence gives the same program on every
//! system, and a program that the rules give is an ordinary program that the
//! binder checks like any other.
//!
//! [`interpret`] returns the programs a sentence can mean: none when the
//! rules do not understand it, one when it is clear, several when it is not
//! (a question about lines of code that names no language).

mod lexicon;
mod plan;
mod words;

pub use plan::Reading;

/// Language of a sentence of the dictionary of intents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tongue {
    /// Polish.
    Polish,
    /// English.
    English,
}

/// The language that a sentence is written in.
#[must_use]
pub fn tongue_of(sentence: &str) -> Tongue {
    if lexicon::is_polish(sentence) {
        Tongue::Polish
    } else {
        Tongue::English
    }
}

/// The programs that `sentence` can mean, best first; empty when the rules do
/// not understand the sentence.
///
/// # Examples
///
/// ```
/// use nurt_core::intent::interpret;
///
/// let readings = interpret("show the 3 largest files in docs");
/// assert_eq!(readings.len(), 1);
/// assert_eq!(
///     readings[0].program,
///     "find \"docs\" type: file |> sort size order: desc |> first 3"
/// );
/// assert!(interpret("good evening").is_empty());
/// ```
///
/// Each reading is an ordinary program, which the binder checks like any other.
#[must_use]
pub fn interpret(sentence: &str) -> Vec<Reading> {
    plan::readings(&lexicon::tokenize(sentence))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
