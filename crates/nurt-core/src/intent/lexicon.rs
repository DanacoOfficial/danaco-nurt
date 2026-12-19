// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::intent::lexicon
// Responsibility:   The dictionary of intents in Polish and English: the words of a sentence and the concepts they name.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The dictionary of intents in Polish and English.
//!
//! A sentence is cut into [`Token`]s. A word is folded to lower case without
//! Polish diacritics and looked up by its beginning in the table of stems, so
//! that the inflected forms of a word (`plik`, `pliki`, `plików`) name one
//! concept. A number, a size, a duration, a name of a language of source code
//! and a path are tokens of their own; every other word is a [`Token::Text`],
//! which the rules read as a path.

/// What a word of a sentence names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Concept {
    /// Ask to show something: `pokaż`, `show`.
    Show,
    /// Ask how many: `ile`, `policz`, `how many`.
    Count,
    /// The largest by size.
    Largest,
    /// The smallest by size.
    Smallest,
    /// The newest by the time of the change.
    Newest,
    /// The oldest by the time of the change.
    Oldest,
    /// Files.
    Files,
    /// Directories.
    Dirs,
    /// Lines.
    Lines,
    /// Source code.
    Code,
    /// Each one of a kind: `każdy`, `each`.
    Each,
    /// A place: `w`, `in`.
    In,
    /// Larger than a size.
    Greater,
    /// What changed.
    Changed,
    /// What failed.
    Failed,
    /// The session and its summary.
    Session,
    /// Build a project.
    Build,
    /// Test a project.
    Test,
    /// Lint a project.
    Lint,
    /// Check a project in every step.
    Check,
    /// Remove what the sentence names: `usuń`, `delete`.
    Remove,
}

/// A part of a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// A word that names a concept, with the word as written.
    Word(Concept, String),
    /// A whole number.
    Number(u64),
    /// A size written with its unit, `10mb`.
    Size(String),
    /// A duration written in words, as a program writes it: `7d`.
    Duration(String),
    /// A language of source code, as the extension of its files: `rs`.
    Language(&'static str),
    /// A text that the sentence gives, a path or a name.
    Text(String),
}

use super::words::{DURATION_UNITS, FILLER, LANGUAGES, PLACES, POLISH_STEMS, SIZE_UNITS, STEMS};
/// Whether a sentence is written in Polish: it has a Polish letter or a word
/// that begins with a stem of the Polish part of the dictionary.
pub(crate) fn is_polish(sentence: &str) -> bool {
    let polish_letter = sentence.chars().any(|c| {
        "\u{105}\u{107}\u{119}\u{142}\u{144}\u{f3}\u{15b}\u{17a}\u{17c}"
            .contains(c.to_lowercase().next().unwrap_or(c))
    });
    polish_letter
        || sentence
            .split_whitespace()
            .map(fold)
            .any(|word| POLISH_STEMS.iter().any(|stem| word.starts_with(stem)))
}

/// Folds a word to lower case and replaces the Polish letters with their
/// base letters.
pub(crate) fn fold(word: &str) -> String {
    word.chars()
        .flat_map(char::to_lowercase)
        .map(|letter| match letter {
            '\u{105}' => 'a',
            '\u{107}' => 'c',
            '\u{119}' => 'e',
            '\u{142}' => 'l',
            '\u{144}' => 'n',
            '\u{f3}' => 'o',
            '\u{15b}' => 's',
            '\u{17a}' | '\u{17c}' => 'z',
            other => other,
        })
        .collect()
}

/// Cuts a sentence into tokens. A word that holds `/`, `\` or `*`, that is
/// written in quotes or that is a name with an extension is kept whole as a
/// text, with its case.
pub(crate) fn tokenize(sentence: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    for raw in sentence.split_whitespace() {
        let word = raw.trim_matches([',', ';', '?', '!', ':']);
        let quoted = word.len() > 2
            && ((word.starts_with('"') && word.ends_with('"'))
                || (word.starts_with('\'') && word.ends_with('\'')));
        let bare = word.trim_matches(['"', '\'']);
        if bare.is_empty() {
            continue;
        }
        let folded = fold(bare);
        if quoted || bare.contains(['/', '\\', '*']) || is_file_name(bare) {
            tokens.push(Token::Text(bare.to_owned()));
        } else if let Some(token) = classify(&folded, bare) {
            tokens.push(token);
        } else if !FILLER.contains(&folded.as_str()) {
            tokens.push(Token::Text(bare.to_owned()));
        }
    }
    merge_durations(tokens)
}

/// Whether the word is a name with an extension, `main.rs` or `.gitignore`.
fn is_file_name(word: &str) -> bool {
    let Some((stem, extension)) = word.rsplit_once('.') else {
        return false;
    };
    !extension.is_empty()
        && extension.chars().all(|c| c.is_ascii_alphanumeric())
        && !stem.chars().all(|c| c.is_ascii_digit())
}

/// The token of a folded word that the dictionary knows; `written` is the
/// word as the sentence has it.
fn classify(word: &str, written: &str) -> Option<Token> {
    if let Ok(number) = word.parse::<u64>() {
        return Some(Token::Number(number));
    }
    if let Some(size) = size_of(word) {
        return Some(Token::Size(size));
    }
    if PLACES.contains(&word) {
        return Some(Token::Word(Concept::In, written.to_owned()));
    }
    if let Some((_, extension)) = LANGUAGES.iter().find(|(name, _)| *name == word) {
        return Some(Token::Language(extension));
    }
    STEMS
        .iter()
        .find(|(stem, _)| word.starts_with(stem))
        .map(|(_, concept)| Token::Word(*concept, written.to_owned()))
}

/// A size written as a number followed by a unit, `10mb`.
fn size_of(word: &str) -> Option<String> {
    let digits = word.chars().take_while(char::is_ascii_digit).count();
    let (number, unit) = word.split_at(digits);
    (digits > 0 && SIZE_UNITS.contains(&unit)).then(|| format!("{number}{unit}"))
}

/// Joins a number with the word for a unit of time that follows it, so that
/// `7 dni` and `7 days` become one duration, `7d`.
fn merge_durations(tokens: Vec<Token>) -> Vec<Token> {
    let mut merged: Vec<Token> = Vec::with_capacity(tokens.len());
    for token in tokens {
        // A number followed by the word of a size unit (`1 KiB`) is a size.
        if let (Token::Text(word), Some(Token::Number(number))) = (&token, merged.last()) {
            let folded = fold(word);
            if SIZE_UNITS.contains(&folded.as_str()) {
                let size = format!("{number}{folded}");
                merged.pop();
                merged.push(Token::Size(size));
                continue;
            }
        }
        let unit = match (&token, merged.last()) {
            (Token::Text(word), Some(Token::Number(number))) => {
                let folded = fold(word);
                DURATION_UNITS
                    .iter()
                    .find(|(name, _)| folded.starts_with(name))
                    .map(|(_, unit)| format!("{number}{unit}"))
            }
            _ => None,
        };
        match unit {
            Some(duration) => {
                merged.pop();
                merged.push(Token::Duration(duration));
            }
            None => merged.push(token),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The concept of the only token of a word, or `None`.
    fn concept_of(word: &str) -> Option<Concept> {
        match tokenize(word).as_slice() {
            [Token::Word(concept, _)] => Some(*concept),
            _ => None,
        }
    }

    /// The inflected forms of a Polish word name one concept.
    #[test]
    fn inflected_forms_name_one_concept() {
        for word in ["plik", "pliki", "plik\u{f3}w", "Plikach"] {
            assert_eq!(concept_of(word), Some(Concept::Files), "{word}");
        }
    }

    /// Polish diacritics are folded before the lookup.
    #[test]
    fn diacritics_are_folded() {
        assert_eq!(fold("Poka\u{17c} \u{141}\u{f3}d\u{17a}"), "pokaz lodz");
        assert_eq!(concept_of("najwi\u{119}kszych"), Some(Concept::Largest));
    }

    /// Numbers, sizes and durations are tokens of their own.
    #[test]
    fn numbers_sizes_and_durations_are_tokens() {
        assert_eq!(
            tokenize("10 1mb 7 dni"),
            [
                Token::Number(10),
                Token::Size("1mb".to_owned()),
                Token::Duration("7d".to_owned())
            ]
        );
        assert_eq!(tokenize("last 3 hours"), [Token::Duration("3h".to_owned())]);
    }

    /// A path and a name with an extension keep their case and stay whole.
    #[test]
    fn paths_stay_whole() {
        assert_eq!(
            tokenize("w crates/Nurt-core"),
            [
                Token::Word(Concept::In, "w".to_owned()),
                Token::Text("crates/Nurt-core".to_owned())
            ]
        );
        assert_eq!(tokenize("main.rs"), [Token::Text("main.rs".to_owned())]);
    }

    /// A sentence is Polish by a Polish letter or by a Polish stem.
    #[test]
    fn the_language_of_a_sentence_is_told_by_its_words() {
        assert!(is_polish("poka\u{17c} 10 plik\u{f3}w"));
        assert!(is_polish("ile plikow w src"));
        assert!(!is_polish("show the 10 largest files"));
    }

    /// The name of a language is the extension of its files.
    #[test]
    fn a_language_is_an_extension() {
        assert_eq!(tokenize("Rust"), [Token::Language("rs")]);
        assert_eq!(tokenize("python"), [Token::Language("py")]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
