// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-help/src/signature_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (signature_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use nurt_contracts::spec::CatalogFile;

const FILE: &str = r#"
format = "nurt-catalog/1"
group = "core"
summary = "Core commands."

[[command]]
name = "list"
category = "source"
reversibility = "read"
effect = "read"
implementation = "builtin"
input = ["none"]
output = ["entry"]
summary = "List the entries of a directory."

[[command.param]]
name = "path"
type = "path"
position = 1
required = true
summary = "Directory."

[[command.param]]
name = "type"
type = "enum(file|directory|any)"
default = "any"
values = ["file", "directory", "any"]
summary = "Kind of entry."

[[command.param]]
name = "hidden"
type = "bool"
default = "true"
summary = "Include hidden entries."

[[command.param]]
name = "depth"
type = "int"
summary = "Depth."
"#;

const FORMS: &str = r#"
format = "nurt-catalog/1"
group = "core"
summary = "Core commands."

[[command]]
name = "read"
category = "source"
reversibility = "read"
effect = "read"
implementation = "builtin"
input = ["none", "entry"]
output = ["entry"]
summary = "Read file content."

[[command.param]]
name = "path"
type = "path"
position = 1
summary = "File."

[[command.param]]
name = "ranges"
type = "list<path>"
position = 2
repeated = true
required = true
summary = "Line ranges."

[[command.form]]
name = "source"
input = ["none"]
positional = ["path", "ranges"]
required = ["path"]
summary = "Read a file."

[[command.form]]
name = "stage"
input = ["entry"]
positional = ["ranges"]
summary = "Read the input files."

[[command]]
name = "push"
category = "change"
reversibility = "irreversible"
effect = "external"
implementation = "builtin"
input = ["none"]
output = ["entry"]
summary = "Push."
"#;

const SELECTION: &str = r#"
format = "nurt-catalog/1"
group = "git"
summary = "Git."

[[command]]
name = "commit"
category = "change"
reversibility = "reversible"
effect = "local"
implementation = "builtin"
input = ["none"]
output = ["effect"]
summary = "Commit."

[[command.param]]
name = "repo"
type = "path"
position = 1
required = true
summary = "Repository."

[[command.param]]
name = "sign"
type = "bool"
default = "false"
summary = "Sign."

[[command.param]]
name = "message"
type = "text"
required = true
summary = "Message."

[[command.param]]
name = "paths"
type = "list<path>"
exclusive_group = "selection"
summary = "Files."

[[command.param]]
name = "all"
type = "bool"
default = "false"
exclusive_group = "selection"
summary = "Everything."

[[command.param]]
name = "staged"
type = "bool"
default = "false"
exclusive_group = "selection"
summary = "Index."

[[command.param]]
name = "amend"
type = "bool"
default = "false"
summary = "Amend."

[[command]]
name = "run"
category = "run"
reversibility = "irreversible"
effect = "external"
implementation = "builtin"
input = ["none"]
output = ["job"]
summary = "Run."

[[command.param]]
name = "command"
type = "list<text>"
position = 1
summary = "Command."

[[command.param]]
name = "line"
type = "text"
summary = "Line."

[[command.param]]
name = "cwd"
type = "path"
summary = "Directory."

[[command.param]]
name = "stdin"
type = "text"
summary = "Input."

[[command.param]]
name = "background"
type = "bool"
default = "false"
summary = "Background."

[[command.param]]
name = "show"
type = "text"
default = "auto"
summary = "Show."

[[command.param]]
name = "tail"
type = "int"
summary = "Tail."

[[command.param]]
name = "watch"
type = "path"
summary = "Watch."
"#;

fn selection() -> Vec<StageSpec> {
    let file: CatalogFile = toml::from_str(SELECTION).unwrap();
    file.commands
}

fn list() -> StageSpec {
    let file: CatalogFile = toml::from_str(FILE).unwrap();
    file.commands.into_iter().next().unwrap()
}

fn with_forms() -> Vec<StageSpec> {
    let file: CatalogFile = toml::from_str(FORMS).unwrap();
    file.commands
}

#[test]
fn required_positional_parameter_is_capitalised_and_marked() {
    let spec = list();
    assert_eq!(positional_label(&spec.params[0], true), "PATH*");
    assert_eq!(positional_label(&spec.params[0], false), "PATH");
}

#[test]
fn enumeration_hint_lists_the_default_first() {
    let spec = list();
    assert_eq!(value_hint(&spec.params[1]), "any|file|directory");
}

#[test]
fn literal_default_and_missing_default_are_shown() {
    let spec = list();
    assert_eq!(named_label(&spec.params[2]), "hidden:true");
    assert_eq!(named_label(&spec.params[3]), "depth:");
}

#[test]
fn compact_signature_limits_the_named_parameters() {
    let spec = list();
    assert_eq!(compact(&spec, 0), "list PATH*");
    assert_eq!(
        compact(&spec, 2),
        "list PATH* type:any|file|directory hidden:true"
    );
}

#[test]
fn short_signature_puts_required_parameters_and_exclusive_groups_first() {
    let specs = selection();
    let names = |count: usize| -> Vec<&str> {
        priority_params(&specs[0]).0[..count]
            .iter()
            .map(|param| param.name.as_str())
            .collect()
    };
    assert_eq!(
        names(5),
        ["message", "paths", "all", "staged", "sign"],
        "required first, then the group, then the rest in catalog order"
    );
    assert_eq!(priority_params(&specs[0]).1, 0);
    assert_eq!(short(&specs[0], 1), "commit REPO* message:* …");
    assert_eq!(
        short(&specs[0], 2),
        "commit REPO* message:* paths: all:false staged:false …",
        "a limit that falls inside a group takes the whole group"
    );
}

#[test]
fn short_signature_never_cuts_an_exclusive_group() {
    let specs = selection();
    for limit in 0..=5 {
        let text = short(&specs[0], limit);
        let shown = ["paths:", "all:", "staged:"]
            .iter()
            .filter(|label| text.contains(**label))
            .count();
        assert!(shown == 0 || shown == 3, "{limit}: {text}");
    }
    assert_eq!(short(&specs[0], 0), "commit REPO* …");
    assert_eq!(
        short(&specs[0], 5),
        "commit REPO* message:* paths: all:false staged:false sign:false …"
    );
    assert_eq!(
        short(&specs[0], usize::MAX),
        "commit REPO* message:* paths: all:false staged:false sign:false amend:false"
    );
}

#[test]
fn short_signature_always_shows_the_key_parameters_of_run() {
    let specs = selection();
    let (ordered, forced) = priority_params(&specs[1]);
    assert_eq!(forced, 4);
    let names: Vec<&str> = ordered.iter().map(|param| param.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "background",
            "show",
            "tail",
            "watch",
            "line",
            "cwd",
            "stdin"
        ]
    );
    assert_eq!(
        short(&specs[1], 0),
        "run COMMAND background:false show:auto tail: watch: …"
    );
    assert!(!short(&specs[1], usize::MAX).ends_with(MORE_MARK));
}

#[test]
fn command_without_forms_has_one_usage() {
    let usages = usages(&list());
    assert_eq!(usages.len(), 1);
    assert_eq!(usages[0].text, "list PATH*");
}

#[test]
fn wrap_breaks_lines_at_the_width() {
    let items: Vec<String> = ["aaaa", "bbbb", "cccc"].map(str::to_owned).to_vec();
    assert_eq!(wrap(&items, "  ", 11), "  aaaa bbbb\n  cccc");
}

#[test]
fn effect_text_states_reversibility() {
    assert_eq!(effect_text(&list()), "reads only");
}

#[test]
fn effect_text_of_a_reading_command_with_a_note_does_not_claim_reads_only() {
    let mut command = list();
    command.reversibility_note = Some("With parameters it changes the settings.".to_owned());
    assert_eq!(
        effect_text(&command),
        "reads by default; With parameters it changes the settings."
    );
    assert!(effect_text_in(&command, Language::Pl).starts_with("domy\u{15b}lnie tylko odczyt"));
}

#[test]
fn effect_text_states_an_external_irreversible_effect() {
    assert_eq!(
        effect_text(&with_forms()[1]),
        "acts outside the local file system; irreversible"
    );
}

#[test]
fn usages_of_a_command_with_forms_name_the_forms_and_the_input_prefix() {
    let specs = with_forms();
    let usages = usages(&specs[0]);
    assert_eq!(usages.len(), 2);
    assert_eq!(usages[0].form, "source");
    assert_eq!(usages[0].text, "read PATH* RANGES…");
    assert_eq!(usages[1].form, "stage");
    assert_eq!(usages[1].text, "… |> read RANGES…");
    assert_eq!(usages[1].summary, "Read the input files.");
}

#[test]
fn repeated_required_positional_parameter_has_both_marks() {
    let specs = with_forms();
    assert_eq!(positional_label(&specs[0].params[1], true), "RANGES…*");
    assert_eq!(compact(&specs[0], 0), "read PATH RANGES…*");
}

#[test]
fn category_names_are_the_names_of_the_catalog() {
    assert_eq!(category_name(Category::Source), "source");
    assert_eq!(category_name(Category::Log), "log");
    assert_eq!(category_name(Category::Help), "help");
}

#[test]
fn wrap_keeps_an_item_longer_than_the_width_on_one_line() {
    let items = vec!["abcdefghijkl".to_owned(), "x".to_owned()];
    assert_eq!(wrap(&items, "", 5), "abcdefghijkl\nx");
    assert_eq!(wrap(&[], "  ", 10), "");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
