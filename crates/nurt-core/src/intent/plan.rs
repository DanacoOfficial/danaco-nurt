// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::intent::plan
// Responsibility:   The rules that turn the tokens of a sentence into programs of Nurt.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The rules that turn the tokens of a sentence into programs.
//!
//! The rules read what the sentence says ([`Facts`]) and not the order of its
//! words, so that the Polish and the English sentence of one meaning give one
//! program. The first rule that finds a meaning gives its programs; a rule
//! that cannot tell between several programs gives all of them, and the
//! caller offers them as the choices.

use super::lexicon::{Concept, Token, fold};

/// Number of records of a list of the largest, the newest and the like when
/// the sentence gives no number.
const DEFAULT_COUNT: u64 = 10;

/// Languages of source code that a sentence about lines of code can mean when
/// it names none.
const COMMON_LANGUAGES: [&str; 4] = ["rs", "py", "ts", "go"];

/// Words that name a directory and not the directory the sentence means.
const GENERIC_DIRECTORY_WORDS: [&str; 4] = ["katalog", "podkatalog", "folder", "director"];

/// A program that a sentence can mean, with the reason it was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// The program of Nurt.
    pub program: String,
    /// One sentence that says what the program does.
    pub why: String,
}

impl Reading {
    /// A reading of a program and its reason.
    fn new(program: String, why: &str) -> Self {
        Self {
            program,
            why: why.to_owned(),
        }
    }
}

/// What the tokens of a sentence say, collected for the rules.
#[derive(Debug, Default)]
struct Facts {
    /// The concepts the sentence names, in order.
    concepts: Vec<Concept>,
    /// The first number.
    number: Option<u64>,
    /// The first size.
    size: Option<String>,
    /// The first duration.
    duration: Option<String>,
    /// The extension of the first language of source code.
    language: Option<&'static str>,
    /// The place: the text after a word of place, or the first path.
    path: Option<String>,
    /// The name of a file, `main.rs`.
    name: Option<String>,
}

impl Facts {
    /// Collects the facts of the tokens of a sentence.
    fn of(tokens: &[Token]) -> Self {
        let mut facts = Self::default();
        for token in tokens {
            facts.note(token);
        }
        if let Some(place) = path_after_place(tokens) {
            facts.path = Some(place);
        }
        // A crate is a unit of Rust, so lines of code of crates are lines of
        // `rs` files; a place called `crates` alone says nothing of a language.
        let about_crates = tokens
            .iter()
            .any(|token| matches!(token, Token::Word(Concept::Dirs, word) if is_crate(word)));
        if about_crates && facts.has(Concept::Lines) && facts.language.is_none() {
            facts.language = Some("rs");
        }
        facts
    }

    /// Adds what one token says; the first number, size, duration, language,
    /// path and name of the sentence are the ones the rules use.
    fn note(&mut self, token: &Token) {
        match token {
            Token::Word(concept, _) => self.concepts.push(*concept),
            Token::Number(number) => self.number = self.number.or(Some(*number)),
            Token::Size(size) => self.size = self.size.take().or_else(|| Some(size.clone())),
            Token::Duration(text) => {
                self.duration = self.duration.take().or_else(|| Some(text.clone()));
            }
            Token::Language(extension) => self.language = self.language.or(Some(*extension)),
            Token::Text(text) if is_name(text) => {
                self.name = self.name.take().or_else(|| Some(text.clone()));
            }
            Token::Text(text) => self.path = self.path.take().or_else(|| Some(text.clone())),
        }
    }

    /// Whether the sentence names the concept.
    fn has(&self, concept: Concept) -> bool {
        self.concepts.contains(&concept)
    }

    /// The place of the sentence, or the current directory.
    fn place(&self) -> String {
        self.path.clone().unwrap_or_else(|| ".".to_owned())
    }
}

/// Whether a text is the name of a file (a dot and no separator).
fn is_name(text: &str) -> bool {
    text.contains('.') && !text.contains(['/', '\\']) && text != "."
}

/// The place after the first word of place: the next text, or the next word
/// for a directory that is not a word for a directory in general
/// (`w katalogu crates` is `crates`).
fn path_after_place(tokens: &[Token]) -> Option<String> {
    let place = tokens
        .iter()
        .position(|token| matches!(token, Token::Word(Concept::In, _)))?;
    tokens
        .get(place + 1..)?
        .iter()
        .find_map(|token| match token {
            Token::Text(text) if !is_name(text) => Some(text.clone()),
            Token::Word(Concept::Dirs, written) if !is_generic_directory(written) => {
                Some(written.clone())
            }
            _ => None,
        })
}

/// Whether a word is `crate` or `crates`.
fn is_crate(word: &str) -> bool {
    fold(word).starts_with("crate")
}

/// Whether a word names a directory in general, `katalogu` or `folder`.
fn is_generic_directory(word: &str) -> bool {
    let folded = fold(word);
    GENERIC_DIRECTORY_WORDS
        .iter()
        .any(|stem| folded.starts_with(stem))
}

/// A text as a literal of a program, in quotes.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The programs that a sentence can mean; empty when the rules find no
/// meaning.
pub(crate) fn readings(tokens: &[Token]) -> Vec<Reading> {
    let facts = Facts::of(tokens);
    if facts.has(Concept::Remove) {
        return removal(&facts);
    }
    let rules: [fn(&Facts) -> Vec<Reading>; 4] = [session, lines_of_code, chain, files];
    rules
        .iter()
        .map(|rule| rule(&facts))
        .find(|found| !found.is_empty())
        .unwrap_or_default()
}

/// The removal of the files a sentence names: the files of a name or of an
/// extension in a place, found and removed into the trash. A sentence that
/// names no files gives no program, so that a removal is never read as
/// another action.
fn removal(facts: &Facts) -> Vec<Reading> {
    let Some(glob) = glob_of(facts) else {
        return Vec::new();
    };
    let mut program = format!("find {} glob: {} type: file", quote(&facts.place()), quote(&glob));
    if facts.has(Concept::Greater)
        && let Some(size) = &facts.size
    {
        program.push_str(&format!(" |> filter size > {size}"));
    }
    program.push_str(" |> remove");
    vec![Reading::new(
        program,
        "Removes the files into the trash; undo restores them.",
    )]
}

/// The facts of the session: what changed, what failed, the summary.
fn session(facts: &Facts) -> Vec<Reading> {
    let about_files = facts.has(Concept::Files) || facts.has(Concept::Lines);
    let counting = facts.has(Concept::Count);
    if facts.has(Concept::Failed) && !about_files {
        return vec![if counting {
            Reading::new(
                "@failed |> count".to_owned(),
                "Counts the calls of the session that failed.",
            )
        } else {
            Reading::new(
                "@failed |> first 20".to_owned(),
                "Lists the calls of the session that failed.",
            )
        }];
    }
    if facts.has(Concept::Changed) && facts.path.is_none() && facts.duration.is_none() {
        return vec![if counting {
            Reading::new(
                "@changed |> count".to_owned(),
                "Counts the files the session changed.",
            )
        } else {
            Reading::new(
                "@changed |> sort path".to_owned(),
                "Lists the files the session changed.",
            )
        }];
    }
    if facts.has(Concept::Session) && !about_files {
        return vec![Reading::new(
            "context".to_owned(),
            "Summarizes the facts of the session.",
        )];
    }
    Vec::new()
}

/// A chain of steps of one project: build, lint and test in this order, with
/// the first failure diagnosed and the rest of the chain in the background.
/// A sentence that only says to check has every step of the project.
fn chain(facts: &Facts) -> Vec<Reading> {
    let steps: Vec<&str> = [
        (Concept::Build, "build"),
        (Concept::Lint, "lint"),
        (Concept::Test, "test"),
    ]
    .into_iter()
    .filter(|(concept, _)| facts.has(*concept))
    .map(|(_, step)| step)
    .collect();
    let about_files = [
        Concept::Files,
        Concept::Lines,
        Concept::Count,
        Concept::Largest,
    ]
    .iter()
    .any(|concept| facts.has(*concept));
    if about_files || (steps.is_empty() && !facts.has(Concept::Check)) {
        return Vec::new();
    }
    let mut program = String::from("project.check");
    if let Some(path) = &facts.path {
        program.push_str(&format!(" {}", quote(path)));
    }
    if !steps.is_empty() {
        program.push_str(&format!(" steps: [{}]", steps.join(", ")));
    }
    let why = if steps.is_empty() {
        "Runs every step of the project and stops at the first failure."
    } else {
        "Runs the steps in order and stops at the first failure."
    };
    vec![Reading::new(program, why)]
}

/// The lines of source code: in total, or for each directory. A sentence that
/// names no language has one program for each common language.
fn lines_of_code(facts: &Facts) -> Vec<Reading> {
    if !facts.has(Concept::Lines) {
        return Vec::new();
    }
    let place = quote(&facts.place());
    let each = facts.has(Concept::Each);
    let languages: Vec<&str> = facts
        .language
        .map_or_else(|| COMMON_LANGUAGES.to_vec(), |language| vec![language]);
    languages
        .into_iter()
        .map(|extension| {
            let source = format!("search /^/ {place} glob: \"**/*.{extension}\"");
            if each {
                let why = format!("Counts the lines of the .{extension} files for each directory.");
                Reading::new(format!("{source} |> summarize by: directory"), &why)
            } else {
                let why = format!("Counts the lines of the .{extension} files.");
                Reading::new(format!("{source} |> count"), &why)
            }
        })
        .collect()
}

/// The files or the directories of a place: listed, counted, the largest,
/// the smallest, the newest or the oldest, with the filters the sentence
/// gives.
fn files(facts: &Facts) -> Vec<Reading> {
    let wanted = facts.has(Concept::Files) || facts.has(Concept::Dirs) || facts.name.is_some();
    let extreme = extreme(facts);
    if !wanted && extreme.is_none() {
        return Vec::new();
    }
    let directories = facts.has(Concept::Dirs) && !facts.has(Concept::Files);
    let kind = if directories { "directory" } else { "file" };
    let mut program = format!("find {}", quote(&facts.place()));
    if let Some(glob) = glob_of(facts) {
        program.push_str(&format!(" glob: {}", quote(&glob)));
    }
    program.push_str(&format!(" type: {kind}"));
    if facts.has(Concept::Greater)
        && let Some(size) = &facts.size
    {
        program.push_str(&format!(" |> filter size > {size}"));
    }
    if facts.has(Concept::Changed)
        && let Some(duration) = &facts.duration
    {
        program.push_str(&format!(" |> filter modified > ago({duration})"));
    }
    let (tail, why) = ending(facts, extreme, directories);
    let Some(tail) = tail else {
        return Vec::new();
    };
    program.push_str(&tail);
    vec![Reading::new(program, &why)]
}

/// The glob of the files the sentence means: the name of a file, or the files
/// of a language.
fn glob_of(facts: &Facts) -> Option<String> {
    match (&facts.name, facts.language) {
        // `pliki .log`, `files .log`: the files of the extension.
        (Some(name), _)
            if facts.has(Concept::Files)
                && name.starts_with('.')
                && name.len() > 1
                && !name[1..].contains('.') =>
        {
            Some(format!("**/*{name}"))
        }
        (Some(name), _) => Some(format!("**/{name}")),
        (None, Some(extension)) => Some(format!("**/*.{extension}")),
        (None, None) => None,
    }
}

/// The ordering that the sentence asks: the field and the order.
fn extreme(facts: &Facts) -> Option<(&'static str, &'static str)> {
    [
        (Concept::Largest, ("size", "desc")),
        (Concept::Smallest, ("size", "asc")),
        (Concept::Newest, ("modified", "desc")),
        (Concept::Oldest, ("modified", "asc")),
    ]
    .into_iter()
    .find(|(concept, _)| facts.has(*concept))
    .map(|(_, order)| order)
}

/// The last stages of the program and the reason: a count, an ordered list
/// that is cut to the number the sentence gives, or nothing for a plain list.
/// The tail is `None` for a request that has no meaning, the largest
/// directories, because a directory has no size.
fn ending(
    facts: &Facts,
    extreme: Option<(&'static str, &'static str)>,
    directories: bool,
) -> (Option<String>, String) {
    if let Some((field, order)) = extreme {
        if directories && field == "size" {
            return (None, String::new());
        }
        let count = facts.number.unwrap_or(DEFAULT_COUNT);
        let tail = format!(" |> sort {field} order: {order} |> first {count}");
        let why = format!("Lists the first {count} by {field}, in {order}ending order.");
        return (Some(tail), why);
    }
    if facts.has(Concept::Count) {
        let what = if directories { "directories" } else { "files" };
        return (Some(" |> count".to_owned()), format!("Counts the {what}."));
    }
    let what = if directories { "directories" } else { "files" };
    (Some(String::new()), format!("Lists the {what}."))
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
