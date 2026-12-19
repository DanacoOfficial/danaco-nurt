// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::intent::plan::tests
// Responsibility:   Tests of the rules that turn the sentences in Polish and in English into programs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::super::lexicon::tokenize;
use super::*;

/// The programs of a sentence.
fn programs(sentence: &str) -> Vec<String> {
    readings(&tokenize(sentence))
        .into_iter()
        .map(|reading| reading.program)
        .collect()
}

/// The largest files of a place, in Polish and in English.
#[test]
fn the_largest_files_of_a_place() {
    let expected = ["find \"crates\" type: file |> sort size order: desc |> first 10"];
    assert_eq!(
        programs("poka\u{17c} 10 najwi\u{119}kszych plik\u{f3}w w crates"),
        expected
    );
    assert_eq!(programs("show the 10 largest files in crates"), expected);
}

/// A count of the files of a language.
#[test]
fn a_count_of_the_files_of_a_language() {
    assert_eq!(
        programs("ile jest plik\u{f3}w txt w katalogu \"/srv/dane\""),
        ["find \"/srv/dane\" glob: \"**/*.txt\" type: file |> count"]
    );
    assert_eq!(
        programs("ile plik\u{f3}w rust w crates"),
        ["find \"crates\" glob: \"**/*.rs\" type: file |> count"]
    );
    assert_eq!(
        programs("how many python files in src"),
        ["find \"src\" glob: \"**/*.py\" type: file |> count"]
    );
}

/// The lines of code for each directory, with and without a language.
#[test]
fn the_lines_of_code_for_each_directory() {
    assert_eq!(
        programs("ile wierszy kodu rust ma ka\u{17c}dy katalog w crates"),
        ["search /^/ \"crates\" glob: \"**/*.rs\" |> summarize by: directory"]
    );
    let unclear = programs("ile wierszy kodu ma ka\u{17c}dy katalog");
    assert_eq!(unclear.len(), COMMON_LANGUAGES.len());
    assert!(unclear[0].ends_with("|> summarize by: directory"));
    assert_eq!(
        programs("ile wierszy kodu ma ka\u{17c}dy crate"),
        ["search /^/ \".\" glob: \"**/*.rs\" |> summarize by: directory"]
    );
}

/// Filters by size and by the time of the change.
#[test]
fn filters_by_size_and_by_time() {
    assert_eq!(
        programs("poka\u{17c} pliki wi\u{119}ksze ni\u{17c} 1mb w docs"),
        ["find \"docs\" type: file |> filter size > 1mb"]
    );
    assert_eq!(
        programs("show files changed in the last 7 days in src"),
        ["find \"src\" type: file |> filter modified > ago(7d)"]
    );
}

/// The facts of the session.
#[test]
fn the_facts_of_the_session() {
    assert_eq!(
        programs("co si\u{119} nie uda\u{142}o: nieudane wywo\u{142}ania"),
        ["@failed |> first 20"]
    );
    assert_eq!(programs("what failed"), ["@failed |> first 20"]);
    assert_eq!(programs("zmienione pliki"), ["@changed |> sort path"]);
    assert_eq!(programs("podsumuj sesj\u{119}"), ["context"]);
}

/// A question about how many gives a count of the facts of the session.
#[test]
fn the_facts_of_the_session_are_counted() {
    assert_eq!(programs("ile plik\u{f3}w zmieniono"), ["@changed |> count"]);
    assert_eq!(programs("how many calls failed"), ["@failed |> count"]);
}

/// A chain of steps is one `project.check` with the steps named in order.
#[test]
fn a_chain_of_steps_is_one_check() {
    let expected = ["project.check steps: [build, test]"];
    assert_eq!(programs("zbuduj i przetestuj"), expected);
    assert_eq!(programs("build and test"), expected);
    assert_eq!(
        programs("sprawd\u{17a} projekt w src"),
        ["project.check \"src\""]
    );
    // A sentence about files is not a chain, whatever words it holds.
    assert_eq!(
        programs("count the lint files"),
        ["find \".\" type: file |> count"]
    );
}

/// A sentence without a meaning for the rules gives nothing, and so does
/// the largest directories, which have no size.
#[test]
fn a_sentence_without_a_meaning_gives_nothing() {
    assert!(programs("dobry wiecz\u{f3}r").is_empty());
    assert!(programs("show the largest directories").is_empty());
}

/// A size written as a number and a unit word filters the files, in Polish
/// and in English.
#[test]
fn a_size_with_a_unit_word_filters_the_files() {
    let expected = ["find \".\" type: file |> filter size > 1kib |> sort path"];
    let polish = programs("poka\u{17c} pliki wi\u{119}ksze ni\u{17c} 1 KiB");
    let english = programs("show files larger than 1 KiB");
    assert!(polish.iter().all(|program| program.contains("filter size > 1kib")), "{polish:?}");
    assert!(english.iter().all(|program| program.contains("filter size > 1kib")), "{english:?}");
    assert!(!polish.is_empty() && !english.is_empty(), "{expected:?}");
}

/// A sentence that removes files gives a removal of the files of the
/// extension, never another action.
#[test]
fn a_removal_gives_a_removal() {
    let expected = ["find \".\" glob: \"**/*.log\" type: file |> remove"];
    assert_eq!(programs("usu\u{144} wszystkie pliki .log"), expected);
    assert_eq!(programs("usu\u{144} pliki *.log"), expected);
    assert_eq!(programs("delete all files .log"), expected);
    assert!(programs("usu\u{144} wszystko").is_empty());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
