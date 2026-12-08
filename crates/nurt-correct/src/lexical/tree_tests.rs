// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/src/lexical/tree_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tree_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_syntax::parse::{ParseOptions, parse};
use nurt_syntax::print::print;

use super::*;

struct Commands;

impl CatalogView for Commands {
    fn is_command(&self, name: &str) -> bool {
        self.command_names().contains(&name)
    }
    fn command_names(&self) -> &[&str] {
        &["find", "search", "count", "sort", "verify", "run"]
    }
    fn is_mutating(&self, _: &str) -> bool {
        false
    }
    fn can_take_argument(&self, command: &str, _: usize, _: ArgumentShape) -> bool {
        command == "sort"
    }
}

fn parsed(text: &str) -> AstDocument {
    parse(text, Variant::A, &ParseOptions::default()).expect("valid program")
}

fn printed(document: &AstDocument) -> String {
    print(document, Variant::A).trim_end().to_owned()
}

#[test]
fn splits_a_stage_inside_a_sub_pipeline() {
    let mut document = parsed("verify (find \"/a\" glob: \"*.go\" search /x/)");
    let changes = split_missing_pipes(&mut document, &Commands);
    assert_eq!(changes.len(), 1, "{}", printed(&document));
    assert_eq!(changes[0].rule, TreeRule::MissingPipe);
    assert!(
        printed(&document).contains("|> search /x/"),
        "{}",
        printed(&document)
    );
}

#[test]
fn moves_positional_arguments_before_named_ones() {
    let mut document = parsed("find glob: \"*.go\" \"/srv/app\" hidden: true");
    let changes = reorder_arguments(&mut document, Variant::A);
    assert_eq!(
        printed(&document),
        "find \"/srv/app\" glob: \"*.go\" hidden: true"
    );
    assert_eq!(changes[0].rule, TreeRule::ArgumentOrder);
    assert_eq!(
        changes[0].from,
        "find glob: \"*.go\" \"/srv/app\" hidden: true"
    );
}

#[test]
fn keeps_arguments_already_in_order() {
    let mut document = parsed("find \"/srv\" glob: \"*.go\" |> first 5");
    assert!(reorder_arguments(&mut document, Variant::A).is_empty());
}

#[test]
fn reorders_arguments_inside_sub_pipelines() {
    let mut document = parsed("verify (run cwd: \"/a\" [\"go\", \"test\"])");
    let changes = reorder_arguments(&mut document, Variant::A);
    assert_eq!(changes.len(), 1);
    assert_eq!(
        printed(&document),
        "verify (run [\"go\", \"test\"] cwd: \"/a\")"
    );
}

#[test]
fn splits_a_stage_before_a_command_name() {
    let mut document = parsed("find \"/a\" search /x/ |> count");
    let changes = split_missing_pipes(&mut document, &Commands);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].to, "|> search");
    assert_eq!(printed(&document), "find \"/a\"\n|> search /x/\n|> count");
}

#[test]
fn splits_a_stage_inside_a_let_statement() {
    let mut document = parsed("let r = find \"/a\" search /x/");
    let changes = split_missing_pipes(&mut document, &Commands);
    assert_eq!(changes.len(), 1);
    let Some(Statement::Let(binding)) = document.program.statements.first() else {
        panic!("a let statement is expected");
    };
    assert_eq!(binding.value.stages.len(), 1);
    assert_eq!(binding.value.stages[0].name, "search");
}

#[test]
fn does_not_split_before_the_first_argument() {
    let mut document = parsed("find search");
    assert!(split_missing_pipes(&mut document, &Commands).is_empty());
}

#[test]
fn keeps_command_names_that_the_stage_takes_as_values() {
    let mut document = parsed("find \"/a\" |> sort count");
    assert!(split_missing_pipes(&mut document, &Commands).is_empty());
    let mut first = parsed("count");
    assert!(split_missing_pipes(&mut first, &Commands).is_empty());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
