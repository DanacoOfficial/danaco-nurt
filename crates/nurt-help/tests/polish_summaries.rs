// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-help/tests/polish_summaries.rs
// Responsibility:   Polish descriptions of the commands, command forms and groups in the help.
// Dependencies:     nurt_contracts, nurt_help
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Polish descriptions in the help: every command, command form and group of
//! the catalog has a one-sentence description in Polish that differs from the
//! English one, and the answers `help commands`, `help <command>` and
//! `help group:` are Polish throughout under `language: pl`.

mod common;

use std::collections::BTreeMap;

use nurt_contracts::envelope::Language;
use nurt_help::first_line_in;
use nurt_help::help::{self, HelpFormat, HelpQuery};
use nurt_help::signature::usages;
use nurt_help::summaries;

/// Line that once opened an answer available only in English; no Polish answer
/// may contain it any more.
const ENGLISH_ONLY_NOTICE: &str = "Ten temat jest dostępny tylko po angielsku.";

/// Commands whose Polish summary may equal the English one. No command needs
/// the exception: every summary of the catalog is a sentence that is
/// translated.
const SAME_IN_BOTH_LANGUAGES: &[&str] = &[];

fn text(query: &HelpQuery) -> String {
    help::render(query, &common::catalog()).unwrap().body
}

/// Lines `  name — summary` of the topic `commands`, by command name.
fn listed(language: Language) -> BTreeMap<String, String> {
    text(&HelpQuery::topic("commands").with_language(language))
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .filter_map(|line| line.split_once(" — "))
        .map(|(name, summary)| (name.to_owned(), summary.to_owned()))
        .collect()
}

#[test]
fn every_command_has_a_polish_summary_that_differs_from_the_english_one() {
    let catalog = common::catalog();
    let english = listed(Language::En);
    let polish = listed(Language::Pl);
    assert!(catalog.command_count() >= 187);
    assert_eq!(english.len(), catalog.command_count());
    assert_eq!(polish.len(), catalog.command_count());
    for command in catalog.commands() {
        let name = command.name.as_str();
        let shown = polish
            .get(name)
            .unwrap_or_else(|| panic!("{name} is missing"));
        assert_eq!(english[name], command.summary, "{name}");
        assert_eq!(shown, catalog.summary(command, Language::Pl), "{name}");
        if SAME_IN_BOTH_LANGUAGES.contains(&name) {
            continue;
        }
        assert_ne!(shown, &command.summary, "{name} has no Polish summary");
        assert!(shown.ends_with('.'), "{name}: {shown}");
        assert!(
            shown.chars().next().is_some_and(char::is_uppercase),
            "{name}: {shown}"
        );
    }
}

#[test]
fn every_command_page_has_a_polish_translation_that_the_parser_reads() {
    let catalog = common::catalog();
    for command in catalog.commands() {
        let name = command.name.as_str();
        let english = catalog.docs().page(name).unwrap();
        let polish = catalog
            .docs()
            .polish_page(name)
            .unwrap_or_else(|| panic!("{name} has no Polish page"));
        assert_eq!(polish.command, english.command, "{name}");
        assert_eq!(polish.group, english.group, "{name}");
        assert_eq!(
            polish.errors.is_empty(),
            english.errors.is_empty(),
            "{name}: the table of errors of the translation is not read"
        );
        assert_eq!(
            polish.parameters.is_empty(),
            english.parameters.is_empty(),
            "{name}: the table of parameters of the translation is not read"
        );
    }
}

#[test]
fn every_form_and_every_group_has_a_polish_summary() {
    let catalog = common::catalog();
    for command in catalog.commands() {
        for usage in usages(command)
            .iter()
            .filter(|usage| !usage.form.is_empty())
        {
            let polish = summaries::form(&command.name, &usage.form, &usage.summary, Language::Pl);
            assert_ne!(polish, usage.summary, "{} {}", command.name, usage.form);
        }
    }
    for file in catalog.groups() {
        let polish = summaries::group(&file.group, &file.summary, Language::Pl);
        assert_ne!(polish, file.summary, "{}", file.group);
    }
}

#[test]
fn the_tables_name_only_forms_and_groups_of_the_catalog() {
    let catalog = common::catalog();
    for (name, form, _) in summaries::FORMS {
        let command = catalog
            .command(name)
            .unwrap_or_else(|| panic!("{name} is not a command"));
        assert!(
            usages(command).iter().any(|usage| usage.form == *form),
            "{name} has no form {form}"
        );
    }
    for (name, _) in summaries::GROUPS {
        assert!(catalog.group(name).is_some(), "{name} is not a group");
    }
    assert_eq!(summaries::GROUPS.len(), catalog.groups().count());
}

#[test]
fn english_summaries_are_the_catalog_text() {
    let catalog = common::catalog();
    for command in catalog.commands() {
        assert_eq!(catalog.summary(command, Language::En), command.summary);
        for usage in usages(command)
            .iter()
            .filter(|usage| !usage.form.is_empty())
        {
            let shown = summaries::form(&command.name, &usage.form, &usage.summary, Language::En);
            assert_eq!(shown, usage.summary);
        }
    }
}

#[test]
fn a_name_without_an_entry_keeps_the_english_summary() {
    assert_eq!(
        summaries::form("read", "no.such", "English.", Language::Pl),
        "English."
    );
    assert_eq!(
        summaries::group("no.such", "English.", Language::Pl),
        "English."
    );
}

#[test]
fn the_list_of_commands_is_polish_throughout() {
    let body = text(&HelpQuery::topic("commands").with_language(Language::Pl));
    assert!(!body.contains(ENGLISH_ONLY_NOTICE));
    assert!(body.starts_with("polecenia według grup;"), "{body}");
    assert!(body.contains("  git.commit — Zapisuje rewizję i zgłasza jej gałąź oraz pliki."));
    assert!(body.contains("  replace — Zastępuje tekst w plikach lub w znalezionym tekście."));
    let english = text(&HelpQuery::topic("commands"));
    assert!(english.starts_with("commands by group;"));
    assert!(english.contains("  git.commit — Record a commit and report its branch and files."));
}

#[test]
fn the_json_list_of_commands_carries_the_polish_summaries() {
    let query = HelpQuery::topic("commands")
        .with_format(HelpFormat::Json)
        .with_language(Language::Pl);
    let body = help::render(&query, &common::catalog()).unwrap().body;
    let document: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(document.get("notice").is_none());
    assert!(document.get("language").is_none());
    let english = listed(Language::En);
    let mut count = 0;
    for group in document["groups"].as_array().unwrap() {
        for command in group["commands"].as_array().unwrap() {
            let name = command["name"].as_str().unwrap();
            assert_ne!(
                command["summary"].as_str().unwrap(),
                english[name],
                "{name}"
            );
            count += 1;
        }
    }
    assert_eq!(count, english.len());
}

#[test]
fn a_command_is_described_in_polish_with_polish_labels() {
    let body = text(&HelpQuery::topic("replace").with_language(Language::Pl));
    assert!(!body.contains(ENGLISH_ONLY_NOTICE));
    assert_eq!(
        body.lines().next().unwrap(),
        "replace — Zastępuje tekst w plikach lub w znalezionym tekście."
    );
    assert!(body.contains("\n  parametry: "), "{body}");
    assert!(
        body.contains("\n  skutek: zmienia pliki lokalne; odwracalne"),
        "{body}"
    );
    assert!(body.contains("\nprzykłady:"), "{body}");
    assert!(
        body.contains("  — Zastępuje wzorzec w podanych plikach."),
        "{body}"
    );
    assert!(
        !body.contains("Replace a pattern in the given files."),
        "{body}"
    );
    for english in [
        "\n  params: ",
        "\n  effect: ",
        "\nexamples:",
        "changes local files",
    ] {
        assert!(!body.contains(english), "{english}: {body}");
    }
}

#[test]
fn the_errors_of_a_command_are_given_with_the_meanings_of_the_polish_page() {
    let catalog = common::catalog();
    let page = catalog.docs().polish_page("git.commit").unwrap();
    assert!(!page.errors.is_empty());
    let body = text(&HelpQuery::topic("git.commit").with_language(Language::Pl));
    let line = body
        .lines()
        .find(|line| line.starts_with("błędy:"))
        .unwrap();
    for error in &page.errors {
        assert!(
            line.contains(&format!("{} ({})", error.code, error.meaning)),
            "{line}"
        );
    }
}

#[test]
fn the_json_of_a_command_carries_the_polish_texts_without_a_notice() {
    let query = HelpQuery::topic("git.commit")
        .with_format(HelpFormat::Json)
        .with_language(Language::Pl);
    let body = help::render(&query, &common::catalog()).unwrap().body;
    let document: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(document["command"], "git.commit");
    assert_eq!(
        document["summary"],
        "Zapisuje rewizję i zgłasza jej gałąź oraz pliki."
    );
    assert_eq!(document["effect"], "zmienia pliki lokalne; odwracalne");
    assert!(document.get("notice").is_none());
    let english = text(&HelpQuery::topic("git.commit").with_format(HelpFormat::Json));
    let english: serde_json::Value = serde_json::from_str(&english).unwrap();
    assert_eq!(english["effect"], "changes local files; reversible");
    let params = document["params"].as_array().unwrap();
    let message = params
        .iter()
        .find(|param| param["name"] == "message")
        .unwrap();
    let english_message = english["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|param| param["name"] == "message")
        .unwrap();
    assert_ne!(message["summary"], english_message["summary"]);
}

#[test]
fn a_group_is_described_in_polish() {
    let query = HelpQuery {
        group: Some("git".to_owned()),
        ..HelpQuery::new()
    };
    let body = text(&query.clone().with_language(Language::Pl));
    assert!(!body.contains(ENGLISH_ONLY_NOTICE));
    assert!(body.starts_with("GRUPA git\nRepozytoria Git."), "{body}");
    assert!(!body.contains("Git repositories."), "{body}");
    let english = text(&query);
    assert!(
        english.starts_with("GROUP git\nGit repositories."),
        "{english}"
    );
}

#[test]
fn the_overview_and_the_error_topics_have_no_english_only_notice() {
    let overview = text(&HelpQuery::new().with_language(Language::Pl));
    assert_eq!(
        overview.lines().next().unwrap(),
        first_line_in(Language::Pl)
    );
    let error = text(&HelpQuery::topic("E_ASSERT").with_language(Language::Pl));
    assert!(!error.contains(ENGLISH_ONLY_NOTICE));
    assert!(error.starts_with("E_ASSERT — "), "{error}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
