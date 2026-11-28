// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-help/tests/describe_layers.rs
// Responsibility:   Tests of the generated description layers.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.1, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the generated description layers.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use nurt_contracts::envelope::Language;
use nurt_contracts::error::ErrorCode;
use nurt_help::describe::{
    self, CORE_TOKENS_EN, CORE_TOKENS_PL, Description, Layer, Length, MINIMAL_CHARS, TARGET_LENGTHS,
};
use nurt_help::tokens::TokenCounter;

fn layer(layer: Layer, name: &str, language: Language, length: Length) -> Description {
    describe::layer(&common::catalog(), layer, name, language, length).unwrap()
}

fn core(language: Language, length: Length) -> Description {
    layer(Layer::Core, "", language, length)
}

fn within_percent(actual: u32, target: u32, percent: u32) -> bool {
    actual.abs_diff(target) * 100 <= target * percent
}

#[test]
fn english_core_layer_has_the_reference_length() {
    let description = core(Language::En, Length::Default);
    assert!(description.estimate);
    assert!(
        within_percent(description.tokens, CORE_TOKENS_EN, 3),
        "{} tokens",
        description.tokens
    );
}

#[test]
fn polish_core_layer_is_longer_and_within_the_expected_range() {
    let description = core(Language::Pl, Length::Default);
    assert!(
        within_percent(description.tokens, CORE_TOKENS_PL, 3),
        "{} tokens",
        description.tokens
    );
    assert!((2560..=2720).contains(&description.tokens));
    assert!(description.text.contains("ZASADY"));
    assert!(description.text.contains("PRZYKŁADY"));
}

#[test]
fn core_layers_reach_each_target_length_in_both_languages() {
    for language in [Language::En, Language::Pl] {
        for target in TARGET_LENGTHS {
            let description = core(language, Length::Tokens(target));
            assert!(
                within_percent(description.tokens, target, 5),
                "{language:?} {target}: {} tokens",
                description.tokens
            );
        }
    }
}

#[test]
fn minimal_layer_fits_its_limit_in_both_languages() {
    for language in [Language::En, Language::Pl] {
        let description = layer(Layer::Minimal, "", language, Length::Default);
        let length = description.text.chars().count();
        assert!(length <= MINIMAL_CHARS, "{language:?}: {length} characters");
        assert!(
            length >= MINIMAL_CHARS / 2,
            "{language:?}: {length} characters"
        );
        assert_eq!(
            description,
            layer(Layer::Minimal, "", language, Length::Tokens(4000)),
            "{language:?}: the minimal layer has one length"
        );
    }
    let english = layer(Layer::Minimal, "", Language::En, Length::Default);
    let core = core(Language::En, Length::Default);
    assert!(
        english.tokens * 4 < core.tokens,
        "{} tokens",
        english.tokens
    );
    assert_ne!(
        english.text,
        layer(Layer::Minimal, "", Language::Pl, Length::Default).text
    );
}

#[test]
fn minimal_layer_names_every_core_command_and_every_group() {
    let catalog = common::catalog();
    let text = layer(Layer::Minimal, "", Language::En, Length::Default).text;
    let commands = text
        .lines()
        .find(|line| line.starts_with("Commands: "))
        .unwrap();
    let listed: Vec<&str> = commands
        .trim_start_matches("Commands: ")
        .trim_end_matches('.')
        .split_whitespace()
        .filter(|word| *word != "|")
        .collect();
    for command in catalog.core_commands() {
        let earlier_name = command.name == "next";
        assert_eq!(
            listed.contains(&command.name.as_str()),
            !earlier_name,
            "{}",
            command.name
        );
    }
    let groups = text
        .lines()
        .find(|line| line.starts_with("Groups: "))
        .unwrap();
    for file in catalog.groups().filter(|file| file.group != "core") {
        assert!(
            groups
                .split_whitespace()
                .any(|word| word.trim_end_matches('.') == file.group),
            "{}",
            file.group
        );
    }
}

#[test]
fn minimal_layer_tells_how_to_read_more() {
    for (language, name) in [(Language::En, "NAME"), (Language::Pl, "NAZWA")] {
        let text = layer(Layer::Minimal, "", language, Length::Default).text;
        assert!(text.contains(&format!("`help \"{name}\"`")), "{text}");
        assert!(
            text.contains(&format!("`help group: \"{name}\"`")),
            "{text}"
        );
        assert!(
            text.contains("`more`") && text.contains("`more all`"),
            "{text}"
        );
        assert!(text.contains("`base`") && text.contains("`undo`"), "{text}");
    }
}

/// Bound of the signature that an error gives, in characters. The longest
/// one is that of `search` with the names of its 28 named parameters, 304
/// characters; an error with it stays within the first part of a response
/// (500 characters).
const LONGEST_USAGE: usize = 320;

#[test]
fn the_signature_of_every_command_for_an_error_is_one_line_of_bounded_length() {
    use nurt_help::signature::{USAGE_CHARS, compact, named_params, usage};

    let catalog = common::catalog();
    let mut longest = (0, String::new());
    let mut shortened = 0;
    for command in catalog.commands() {
        let text = usage(command);
        let whole = compact(command, usize::MAX);
        assert!(text.starts_with(&command.name), "{text}");
        assert!(!text.contains('\n'), "{text}");
        if whole.chars().count() <= USAGE_CHARS {
            assert_eq!(text, whole);
        } else {
            shortened += 1;
            assert!(text.len() < whole.len(), "{text}");
            for param in named_params(command) {
                let name = format!(" {}:", param.name);
                assert!(text.contains(&name), "{name} is missing in {text}");
            }
        }
        let length = text.chars().count();
        if length > longest.0 {
            longest = (length, text);
        }
    }
    assert!(shortened > 0, "no command has a signature over the limit");
    assert!(
        longest.0 <= LONGEST_USAGE,
        "{} characters: {}",
        longest.0,
        longest.1
    );
}

#[test]
fn generation_is_deterministic() {
    for length in [Length::Default, Length::Tokens(1000), Length::Tokens(4000)] {
        assert_eq!(core(Language::En, length), core(Language::En, length));
    }
    let first = layer(Layer::Group, "git", Language::En, Length::Default);
    assert_eq!(
        first,
        layer(Layer::Group, "git", Language::En, Length::Default)
    );
}

#[test]
fn longer_layers_contain_the_shorter_ones() {
    let short = core(Language::En, Length::Tokens(1000)).text;
    let long = core(Language::En, Length::Tokens(3000)).text;
    for line in short.lines().filter(|line| line.starts_with("1. ")) {
        assert!(long.contains(line));
    }
    assert!(long.len() > short.len());
}

#[test]
fn every_core_command_is_listed_at_every_length() {
    let catalog = common::catalog();
    for length in [Length::Tokens(1000), Length::Default, Length::Tokens(4000)] {
        let text = core(Language::En, length).text;
        for command in catalog.core_commands() {
            let listed = text.lines().any(|line| {
                line == command.name || line.starts_with(&format!("{} ", command.name))
            });
            assert!(listed, "{} is missing at {length:?}", command.name);
        }
    }
}

#[test]
fn core_layer_states_the_rule_on_stages_after_the_effect() {
    let text = core(Language::En, Length::Default).text;
    assert!(
        text.contains(
            "after the effect by assert, filter, select, first, last, skip, count and sort"
        )
    );
    assert!(text.contains("only verify rolls back"));
}

#[test]
fn core_layer_mentions_partial_entries_and_selected_paths_without_a_window() {
    let text = core(Language::En, Length::Default).text.to_lowercase();
    assert!(text.contains("history state: partial"));
    assert!(text.contains("undo on_conflict: partial"));
    assert!(text.contains("undo paths:"));
    assert!(!text.contains("undo window"));
    assert!(!text.contains("within the last"));
}

#[test]
fn core_layer_presents_undo_as_the_repair_of_an_error() {
    let text = core(Language::En, Length::Default).text;
    assert!(text.contains("A mistake visible in the result can be repaired with undo"));
    assert!(text.contains("does not replace checking"));
}

#[test]
fn core_layer_has_no_brand_slogan_and_no_references_to_the_design() {
    for language in [Language::En, Language::Pl] {
        let text = core(language, Length::Tokens(4000)).text;
        assert!(!text.contains("command console"));
    }
}

#[test]
fn git_group_is_described_as_built_in() {
    let description = layer(Layer::Group, "git", Language::En, Length::Tokens(4000));
    let text = description.text;
    assert!(text.starts_with("GROUP git\n"));
    assert!(text.contains("All operations are built in"));
    assert!(!text.contains("external git program"));
    assert!(!text.contains("Through the external"));
    assert!(text.contains("git.status"));
    assert!(text.contains("git.push"));
}

#[test]
fn every_group_has_a_layer_of_moderate_length() {
    let catalog = common::catalog();
    let mut total = 0;
    for file in catalog.groups().filter(|file| file.group != "core") {
        let description = layer(Layer::Group, &file.group, Language::En, Length::Default);
        assert!(
            description
                .text
                .starts_with(&format!("GROUP {}\n", file.group))
        );
        for command in &file.commands {
            assert!(description.text.contains(&command.name), "{}", command.name);
        }
        assert!(
            (20..=400).contains(&description.tokens),
            "{}: {}",
            file.group,
            description.tokens
        );
        total += description.tokens;
    }
    assert!((1000..=5000).contains(&total), "{total}");
}

#[test]
fn group_layer_can_be_fitted_to_a_target() {
    let description = layer(Layer::Group, "git", Language::En, Length::Tokens(600));
    assert!(
        within_percent(description.tokens, 600, 5),
        "{}",
        description.tokens
    );
}

#[test]
fn polish_group_layer_translates_the_note() {
    let text = layer(Layer::Group, "git", Language::Pl, Length::Tokens(4000)).text;
    assert!(text.contains("Wszystkie operacje są wbudowane"));
}

#[test]
fn unknown_group_lists_the_nearest_groups() {
    let error = describe::layer(
        &common::catalog(),
        Layer::Group,
        "documnts",
        Language::En,
        Length::Default,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownName);
    assert!(
        error
            .expected
            .as_ref()
            .unwrap()
            .to_string()
            .contains("documents")
    );
}

#[test]
fn guide_layer_is_the_text_of_the_guide() {
    let description = layer(
        Layer::Guide,
        "powershell-migration",
        Language::En,
        Length::Default,
    );
    assert!(description.text.starts_with("powershell-migration — "));
    assert!(description.text.contains("Where-Object"));
    let error = describe::layer(
        &common::catalog(),
        Layer::Guide,
        "nothing",
        Language::En,
        Length::Default,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownName);
}

#[test]
fn reference_layer_describes_one_command_in_markdown() {
    let description = layer(Layer::Reference, "list", Language::En, Length::Default);
    assert!(description.text.starts_with("## list\n"));
    assert!(description.text.contains("| `path` | `path` | required |"));
    assert!(
        description
            .text
            .contains("| `type` | `enum(file\\|directory\\|link\\|any)` | `any` |")
    );
}

#[test]
fn reference_layer_without_a_name_covers_the_whole_catalog() {
    let catalog = common::catalog();
    let description = describe::layer(
        &catalog,
        Layer::Reference,
        "",
        Language::En,
        Length::Default,
    )
    .unwrap();
    for command in catalog.commands() {
        assert!(
            description.text.contains(&format!("## {}\n", command.name)),
            "{}",
            command.name
        );
    }
}

struct WordCounter;

impl TokenCounter for WordCounter {
    fn count(&self, text: &str) -> u32 {
        u32::try_from(text.split_whitespace().count()).unwrap()
    }

    fn is_estimate(&self) -> bool {
        false
    }

    fn tokenizer(&self) -> &str {
        "words"
    }
}

#[test]
fn another_token_counter_replaces_the_estimate() {
    let description = describe::layer_with_counter(
        &WordCounter,
        &common::catalog(),
        Layer::Core,
        "",
        Language::En,
        Length::Tokens(1500),
    )
    .unwrap();
    assert!(!description.estimate);
    assert!(
        within_percent(description.tokens, 1500, 5),
        "{}",
        description.tokens
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
