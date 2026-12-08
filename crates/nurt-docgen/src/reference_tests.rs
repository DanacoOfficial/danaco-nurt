// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-docgen/src/reference_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (reference_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::catalog::fixtures::catalog;

#[test]
fn synopsis_lists_positional_and_options() {
    let catalog = catalog();
    let find = catalog.command("find").expect("fixture command");
    assert_eq!(synopsis(find), "find <path> [<glob>] [name: value]...");
}

#[test]
fn synopsis_marks_stage_commands_with_input() {
    let catalog = catalog();
    let filter = catalog.command("filter").expect("fixture command");
    assert_eq!(synopsis(filter), "any |> filter <condition>");
}

#[test]
fn synopsis_of_command_without_parameters_is_its_name() {
    let catalog = catalog();
    let count = catalog.command("count").expect("fixture command");
    assert_eq!(synopsis(count), "any |> count");
}

#[test]
fn parameter_table_puts_required_first_and_escapes_pipes() {
    let catalog = catalog();
    let find = catalog.command("find").expect("fixture command");
    let table = parameters_table(find, &HashMap::new());
    let rows: Vec<&str> = table.lines().skip(2).collect();
    assert!(rows[0].starts_with("| `path` | `path` | required |"));
    assert!(rows[1].contains("`glob \\| list<glob>`"));
    assert!(rows[1].contains("`\"**\"`"));
    assert!(rows[3].contains("| none |"));
}

#[test]
fn escape_cell_keeps_a_cell_on_one_row() {
    assert_eq!(escape_cell("a|b\r\nc"), "a\\|b  c");
    assert_eq!(
        escape_cell("za\u{17c}\u{f3}\u{142}\u{107}"),
        "za\u{17c}\u{f3}\u{142}\u{107}"
    );
}

#[test]
fn written_descriptions_override_summaries() {
    let catalog = catalog();
    let find = catalog.command("find").expect("fixture command");
    let page = "| Parameter | Type | Default | Description |\n|---|---|---|---|\n| `depth` | `int` | none | Longer text. |\n";
    let descriptions = written_descriptions(page);
    let table = parameters_table(find, &descriptions);
    assert!(table.contains("| Longer text. |"));
    assert!(table.contains("Directory to search."));
}

#[test]
fn io_section_lists_kinds() {
    let catalog = catalog();
    let remove = catalog.command("remove").expect("fixture command");
    assert!(io_section(remove).contains("| default | `none`, `entry` | `effect` |"));
}

#[test]
fn effect_section_lists_keywords() {
    let catalog = catalog();
    let remove = catalog.command("remove").expect("fixture command");
    let text = effect_section(remove);
    assert!(text.contains("| Category | `change` |"));
    assert!(text.contains("| Reversibility | `reversible` |"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
