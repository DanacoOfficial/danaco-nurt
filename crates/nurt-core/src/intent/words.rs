// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::intent::words
// Responsibility:   The tables of the dictionary of intents: the stems of the words of both languages and the words that the rules skip.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The tables of the dictionary of intents.
//!
//! Words are written folded: lower case, without Polish diacritics. A stem
//! matches the beginning of a word, so one row covers the inflected forms.

use super::lexicon::Concept;

/// Stems of the words of a sentence and the concepts they name. A word is
/// matched by its beginning; the first row that fits decides.
#[rustfmt::skip]
pub(super) const STEMS: &[(&str, Concept)] = &[
    ("usun", Concept::Remove), ("skasuj", Concept::Remove), ("wykasuj", Concept::Remove),
    ("wyrzuc", Concept::Remove), ("delete", Concept::Remove), ("remove", Concept::Remove),
    ("erase", Concept::Remove),
    ("pokaz", Concept::Show), ("wyswietl", Concept::Show), ("wypisz", Concept::Show),
    ("podaj", Concept::Show), ("wylistuj", Concept::Show), ("znajdz", Concept::Show),
    ("szukaj", Concept::Show), ("wymien", Concept::Show), ("show", Concept::Show),
    ("display", Concept::Show), ("list", Concept::Show), ("find", Concept::Show),
    ("print", Concept::Show), ("give", Concept::Show),
    ("ile", Concept::Count), ("policz", Concept::Count), ("zlicz", Concept::Count),
    ("how", Concept::Count), ("count", Concept::Count),
    ("najwiek", Concept::Largest), ("largest", Concept::Largest), ("biggest", Concept::Largest),
    ("najmniejsz", Concept::Smallest), ("smallest", Concept::Smallest),
    ("najnowsz", Concept::Newest), ("newest", Concept::Newest), ("latest", Concept::Newest),
    ("najstarsz", Concept::Oldest), ("oldest", Concept::Oldest),
    ("plik", Concept::Files), ("file", Concept::Files),
    ("katalog", Concept::Dirs), ("podkatalog", Concept::Dirs), ("folder", Concept::Dirs),
    ("crate", Concept::Dirs), ("director", Concept::Dirs),
    ("wiersz", Concept::Lines), ("linii", Concept::Lines), ("linie", Concept::Lines),
    ("line", Concept::Lines),
    ("kod", Concept::Code), ("code", Concept::Code),
    ("kazd", Concept::Each), ("each", Concept::Each), ("every", Concept::Each),
    ("per", Concept::Each),
    ("wiekszych", Concept::Greater), ("wiekszy", Concept::Greater), ("wieksze", Concept::Greater),
    ("larger", Concept::Greater), ("bigger", Concept::Greater), ("over", Concept::Greater),
    ("zmieni", Concept::Changed), ("zmodyfikowan", Concept::Changed),
    ("changed", Concept::Changed), ("modified", Concept::Changed),
    ("blad", Concept::Failed), ("bled", Concept::Failed), ("nieudan", Concept::Failed),
    ("failed", Concept::Failed), ("failure", Concept::Failed),
    ("sesj", Concept::Session), ("podsumow", Concept::Session), ("podsumuj", Concept::Session),
    ("kontekst", Concept::Session), ("session", Concept::Session), ("summar", Concept::Session),
    ("context", Concept::Session),
    ("zbuduj", Concept::Build), ("buduj", Concept::Build), ("build", Concept::Build),
    ("kompil", Concept::Build), ("compile", Concept::Build),
    ("przetestuj", Concept::Test), ("testuj", Concept::Test), ("test", Concept::Test),
    ("lint", Concept::Lint),
    ("sprawdz", Concept::Check), ("zweryfikuj", Concept::Check), ("check", Concept::Check),
    ("verify", Concept::Check),
];

/// Words that name a place only when they are the whole word.
pub(super) const PLACES: &[&str] = &[
    "w", "we", "z", "ze", "na", "in", "from", "under", "inside", "pod",
];

/// Words that carry no meaning for the rules.
#[rustfmt::skip]
pub(super) const FILLER: &[&str] = &[
    "ma", "mi", "jest", "sa", "the", "a", "an", "of", "has", "have", "is", "are", "me", "my", "to",
    "i", "and", "oraz", "wszystkie", "all", "many", "much", "co", "what", "which", "jakie", "jaki",
    "niz", "than", "ostatnich", "last",
];

/// Names of languages of source code and of kinds of files, with the
/// extension of their files: `pliki txt` means the files `*.txt`.
#[rustfmt::skip]
pub(super) const LANGUAGES: &[(&str, &str)] = &[
    ("rust", "rs"), ("rs", "rs"), ("python", "py"), ("py", "py"), ("typescript", "ts"),
    ("ts", "ts"), ("javascript", "js"), ("js", "js"), ("go", "go"), ("golang", "go"),
    ("java", "java"), ("txt", "txt"), ("md", "md"), ("markdown", "md"), ("json", "json"),
    ("yaml", "yaml"), ("yml", "yml"), ("toml", "toml"), ("csv", "csv"), ("xml", "xml"),
    ("html", "html"), ("css", "css"), ("sh", "sh"), ("sql", "sql"), ("ini", "ini"),
    ("pdf", "pdf"), ("png", "png"), ("jpg", "jpg"), ("svg", "svg"),
];

/// Units of a size written after a number.
pub(super) const SIZE_UNITS: &[&str] = &["b", "kb", "mb", "gb", "kib", "mib", "gib"];

/// Words for a unit of time and the unit in a program.
pub(super) const DURATION_UNITS: &[(&str, &str)] = &[
    ("dni", "d"),
    ("dzien", "d"),
    ("day", "d"),
    ("godzin", "h"),
    ("hour", "h"),
    ("minut", "m"),
];

/// Stems of words that only Polish has; a sentence with one of them, or with a
/// Polish letter, is Polish.
#[rustfmt::skip]
pub(super) const POLISH_STEMS: &[&str] = &[
    "pokaz", "wyswietl", "wypisz", "podaj", "wylistuj", "znajdz", "szukaj", "wymien", "ile",
    "policz", "zlicz", "najwiek", "najmniejsz", "najnowsz", "najstarsz", "plik", "katalog",
    "podkatalog", "wiersz", "linii", "linie", "kazd", "wiekszych", "wiekszy", "wieksze", "zmieni",
    "zmodyfikowan", "blad", "bled", "nieudan", "sesj", "podsumow", "podsumuj", "kontekst", "dni",
    "zbuduj", "buduj", "kompil", "przetestuj", "testuj", "sprawdz", "zweryfikuj", "usun",
    "skasuj", "wykasuj", "wyrzuc",
];

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
