// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/natural_language.rs
// Responsibility:   A sentence in Polish or in English runs as the program of the rules of intents and names it in ran.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A sentence that is not a program runs as the program the rules of intents
//! give; the report names the program in `ran`. A sentence with several
//! meanings is an error that lists the programs as candidates, and a text that
//! the rules do not understand keeps its own error.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Language, Request, RequestOptions, Response};
use nurt_core::config::ConfigSources;
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// An engine with a state directory below `dir` and the language front end.
fn engine(dir: &Path) -> Engine {
    let space = nurt_core::config::toml_table("[space]\nreserve = \"1mib\"\n", "test")
        .expect("the space of the test is a table");
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(ConfigSources::isolated().with_embedded(space))
        .with_state_dir(dir.join("state"))
        .with_system_log()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

/// A tree with files of three sizes below `crates` and returns its root.
fn tree(dir: &Path) -> String {
    let root = dir.join("work");
    for (path, size) in [
        ("crates/a/big.txt", 1000),
        ("crates/a/small.txt", 10),
        ("crates/b/mid.txt", 100),
    ] {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, vec![b'x'; size]).unwrap();
    }
    root.to_string_lossy().replace('\\', "/")
}

/// Runs `sentence` with `base` as the base directory.
fn run(engine: &Engine, sentence: &str, base: &str) -> Response {
    let options = RequestOptions {
        base: Some(base.to_owned()),
        ..RequestOptions::default()
    };
    let response = engine.run(&Request::program(sentence).with_options(options));
    response.validate().unwrap();
    response
}

/// Runs `program` with the call option `answer` and the language `language`.
fn run_answering(
    engine: &Engine,
    program: &str,
    base: &str,
    answer: Option<bool>,
    language: Option<Language>,
) -> String {
    let options = RequestOptions {
        base: Some(base.to_owned()),
        answer,
        language,
        ..RequestOptions::default()
    };
    let response = engine.run(&Request::program(program).with_options(options));
    response.validate().unwrap();
    response.rendered.unwrap().text
}

/// The call option `answer` opens the result of a program with an answer in
/// the language of the call, and `answer: false` takes it from a sentence.
#[test]
fn the_call_option_answer_decides_whether_a_result_has_an_answer() {
    let temp = tempfile::tempdir().unwrap();
    let base = tree(temp.path());
    let engine = engine(temp.path());
    let program = "find \"crates\" type: file |> first 2";
    let plain = run_answering(&engine, program, &base, None, None);
    assert!(!plain.starts_with("Results:"), "{plain}");
    let english = run_answering(&engine, program, &base, Some(true), None);
    assert!(
        english.starts_with("Results: 2; the first is "),
        "{english}"
    );
    let polish = run_answering(&engine, program, &base, Some(true), Some(Language::Pl));
    assert!(
        polish.starts_with("Liczba wyników: 2; pierwszy: "),
        "{polish}"
    );
    let sentence = "show the 2 largest files in crates";
    let silent = run_answering(&engine, sentence, &base, Some(false), None);
    assert!(!silent.starts_with("Results:"), "{silent}");
}

/// The largest files of a place, asked in Polish, run and name their program.
#[test]
fn a_polish_sentence_runs_and_names_its_program() {
    let temp = tempfile::tempdir().unwrap();
    let base = tree(temp.path());
    let engine = engine(temp.path());
    let response = run(
        &engine,
        "poka\u{17c} 2 najwi\u{119}ksze pliki w crates",
        &base,
    );
    assert!(
        response.report.error.is_none(),
        "{:?}",
        response.report.error
    );
    assert_eq!(
        response.report.ran.as_deref(),
        Some("find \"crates\" type: file |> sort size order: desc |> first 2")
    );
    let rows = &response.report.records.as_ref().unwrap().rows;
    assert_eq!(rows.len(), 2);
    let text = &response.rendered.as_ref().unwrap().text;
    let first = text.lines().next().unwrap();
    assert!(
        first.starts_with("Liczba wyników: 2; pierwszy: "),
        "{first}"
    );
}

/// A program that is not a sentence has no answer above its result.
#[test]
fn a_program_has_no_answer_line() {
    let temp = tempfile::tempdir().unwrap();
    let base = tree(temp.path());
    let engine = engine(temp.path());
    let response = run(&engine, "find \"crates\" type: file |> first 2", &base);
    let text = &response.rendered.as_ref().unwrap().text;
    assert!(!text.starts_with("Results:"), "{text}");
    assert!(!text.starts_with("Liczba"), "{text}");
}

/// The same question in English gives the same program, and its answer is
/// in English.
#[test]
fn an_english_sentence_gives_the_same_program() {
    let temp = tempfile::tempdir().unwrap();
    let base = tree(temp.path());
    let engine = engine(temp.path());
    let response = run(&engine, "show the 2 largest files in crates", &base);
    assert!(
        response.report.error.is_none(),
        "{:?}",
        response.report.error
    );
    assert_eq!(
        response.report.ran.as_deref(),
        Some("find \"crates\" type: file |> sort size order: desc |> first 2")
    );
}

/// A question about lines of code that names no language has one program for
/// each common language.
#[test]
fn an_unclear_sentence_lists_its_programs_as_candidates() {
    let temp = tempfile::tempdir().unwrap();
    let base = tree(temp.path());
    let engine = engine(temp.path());
    let response = run(&engine, "ile wierszy kodu ma ka\u{17c}dy katalog", &base);
    let error = response
        .report
        .error
        .as_ref()
        .expect("an error with choices");
    assert_eq!(error.candidates.len(), 4, "{error:?}");
    assert!(
        error.candidates[0]
            .program
            .ends_with("|> summarize by: directory")
    );
}

/// The program of the lines for each directory binds and runs.
#[test]
fn the_program_of_the_lines_for_each_directory_runs() {
    let temp = tempfile::tempdir().unwrap();
    let base = tree(temp.path());
    std::fs::write(format!("{base}/crates/a/one.rs"), "fn a() {}\nfn b() {}\n").unwrap();
    let engine = engine(temp.path());
    let response = run(
        &engine,
        "search /^/ \".\" glob: \"**/*.rs\" |> summarize by: directory",
        &base,
    );
    assert!(
        response.report.error.is_none(),
        "{:?}",
        response.report.error
    );
}

/// A chain of steps runs as one `project.check`, which stops at the first
/// failure; `ran` names the program.
#[test]
fn a_chain_of_steps_runs_as_one_check() {
    let temp = tempfile::tempdir().unwrap();
    let base = tree(temp.path());
    let engine = engine(temp.path());
    let response = run(&engine, "zbuduj i przetestuj", &base);
    let text = &response.rendered.as_ref().unwrap().text;
    assert!(
        text.lines()
            .any(|line| line == "ran: project.check steps: [build, test]"),
        "{text}"
    );
}

/// A text that the rules do not understand keeps the error of its parsing.
#[test]
fn a_text_without_a_meaning_keeps_its_error() {
    let temp = tempfile::tempdir().unwrap();
    let base = tree(temp.path());
    let engine = engine(temp.path());
    let response = run(&engine, "dobry wiecz\u{f3}r wszystkim", &base);
    assert!(response.report.error.is_some());
    assert!(response.report.ran.is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
