// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/program_commands.rs
// Responsibility:   Tests of a line that starts with a program of the system: `make test -j4` runs as `run ["make", "test", "-j4"]`.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of a line that starts with a program of the system: `make test -j4`
//! runs as `run ["make", "test", "-j4"]`.

use nurt_contracts::config::{CorrectionConfig, SyntaxConfig};
use nurt_correct::lexical::{ArgumentShape, CatalogView, front};
use nurt_correct::tables::load_embedded;

/// Nurt commands that the tests know.
const COMMANDS: [&str; 5] = ["find", "list", "run", "search", "lines"];

/// Programs found in the search path of the tests.
const PROGRAMS: [&str; 6] = ["make", "find", "list", "tool", "node", "git"];

struct World;

impl CatalogView for World {
    fn is_command(&self, name: &str) -> bool {
        COMMANDS.contains(&name)
    }

    fn command_names(&self) -> &[&str] {
        &COMMANDS
    }

    fn is_mutating(&self, name: &str) -> bool {
        name == "run"
    }

    fn can_take_argument(&self, _: &str, _: usize, _: ArgumentShape) -> bool {
        false
    }

    fn is_program(&self, name: &str) -> bool {
        PROGRAMS.contains(&name)
    }
}

/// The program text after the correction, or the message of the error.
fn corrected(input: &str) -> Result<String, String> {
    let tables = load_embedded().expect("embedded tables");
    front(
        input,
        &SyntaxConfig::default(),
        &CorrectionConfig::default(),
        &tables,
        &World,
    )
    .map(|result| result.source)
    .map_err(|error| error.data().message.clone())
}

/// The rules of the corrections of a program text.
fn rules(input: &str) -> Vec<String> {
    let tables = load_embedded().expect("embedded tables");
    front(
        input,
        &SyntaxConfig::default(),
        &CorrectionConfig::default(),
        &tables,
        &World,
    )
    .expect("a program")
    .corrections
    .iter()
    .map(|correction| correction.rule.to_string())
    .collect()
}

#[test]
fn program_of_the_search_path_runs_as_a_list_of_arguments() {
    assert_eq!(
        corrected("make test -j4").unwrap(),
        "run [\"make\", \"test\", \"-j4\"]"
    );
    assert_eq!(rules("make test -j4"), ["B62"]);
}

#[test]
fn a_program_that_the_table_does_not_know_is_a_program_line() {
    assert_eq!(
        corrected("tool test -j4").unwrap(),
        "run [\"tool\", \"test\", \"-j4\"]"
    );
    assert_eq!(rules("tool test -j4"), ["B60"]);
}

#[test]
fn quotes_group_words_and_nothing_else_splits_them() {
    assert_eq!(
        corrected("tool \"a b\" 'c d' e\\ f").unwrap(),
        "run [\"tool\", \"a b\", \"c d\", \"e f\"]"
    );
}

#[test]
fn an_unquoted_pattern_is_not_expanded() {
    let message = corrected("tool *.rs").unwrap_err();
    assert!(message.contains("*.rs"), "{message}");
    assert_eq!(
        corrected("tool \"*.rs\"").unwrap(),
        "run [\"tool\", \"*.rs\"]"
    );
}

#[test]
fn options_of_run_stay_as_written() {
    assert_eq!(
        corrected("make test cwd: \"/srv/app\" timeout: 10m").unwrap(),
        "run [\"make\", \"test\"] cwd: \"/srv/app\" timeout: 10m"
    );
}

#[test]
fn a_command_of_nurt_wins_over_a_program_of_the_same_name() {
    assert_eq!(corrected("list \"/srv/app\"").unwrap(), "list \"/srv/app\"");
    assert!(rules("list \"/srv/app\"").is_empty());
}

#[test]
fn the_prefix_runs_the_program_of_a_name_that_is_a_command() {
    assert_eq!(
        corrected("^list -la /srv/app").unwrap(),
        "run [\"list\", \"-la\", \"/srv/app\"]"
    );
    assert_eq!(
        corrected("^find /srv/app -name x").unwrap(),
        "run [\"find\", \"/srv/app\", \"-name\", \"x\"]"
    );
    assert_eq!(rules("^find /srv/app -name x"), ["B60"]);
}

#[test]
fn a_habit_of_another_shell_keeps_its_translation() {
    assert_eq!(
        corrected("find /srv/app -name \"*.tmp\"").unwrap(),
        "find \"/srv/app\" glob: \"**/*.tmp\" type: any"
    );
}

#[test]
fn a_name_that_is_not_a_program_is_not_run() {
    assert_eq!(corrected("nothing here").unwrap(), "nothing here");
    assert!(rules("nothing here").is_empty());
}

#[test]
fn a_call_is_not_a_program() {
    assert_eq!(corrected("make(1)").unwrap(), "make(1)");
    assert!(rules("make(1)").is_empty());
}

#[test]
fn a_keyword_of_the_language_is_not_a_program() {
    let tables = load_embedded().expect("embedded tables");
    let result = front(
        "let x = list \"/a\"",
        &SyntaxConfig::default(),
        &CorrectionConfig::default(),
        &tables,
        &World,
    )
    .expect("a program");
    assert!(result.corrections.is_empty());
}

#[test]
fn the_first_stage_is_run_and_the_rest_of_the_pipeline_stays() {
    assert_eq!(
        corrected("make test |> lines").unwrap(),
        "run [\"make\", \"test\"] |> lines"
    );
}

#[test]
fn a_program_with_a_dot_or_a_dash_in_its_name_is_a_program() {
    let tables = load_embedded().expect("embedded tables");
    struct Dashed;
    impl CatalogView for Dashed {
        fn is_command(&self, _: &str) -> bool {
            false
        }
        fn command_names(&self) -> &[&str] {
            &[]
        }
        fn is_mutating(&self, _: &str) -> bool {
            false
        }
        fn can_take_argument(&self, _: &str, _: usize, _: ArgumentShape) -> bool {
            false
        }
        fn is_program(&self, name: &str) -> bool {
            name == "cargo-nextest" || name == "python3.12"
        }
    }
    for name in ["cargo-nextest", "python3.12"] {
        let result = front(
            &format!("{name} run"),
            &SyntaxConfig::default(),
            &CorrectionConfig::default(),
            &tables,
            &Dashed,
        )
        .expect("a program");
        assert_eq!(result.source, format!("run [\"{name}\", \"run\"]"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
