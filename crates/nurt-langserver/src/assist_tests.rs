// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-langserver/src/assist_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (assist_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::fs;
use std::path::Path;

use lsp_types::{DiagnosticSeverity, Range as Span};
use nurt_bind::INDEX_FILE;
use nurt_help::docs::Docs;

use super::*;
use crate::catalog::tests::sample;

fn labels(items: &[CompletionItem]) -> Vec<&str> {
    items.iter().map(|item| item.label.as_str()).collect()
}

fn request<'a>(text: &'a str, variant: Variant, commands: &'a Commands) -> Request<'a> {
    Request {
        text,
        variant,
        encoding: Encoding::Utf16,
        commands,
        help: None,
        diagnostics: &[],
    }
}

fn new_text(item: &CompletionItem) -> (&str, lsp_types::Range) {
    match &item.text_edit {
        Some(CompletionTextEdit::Edit(edit)) => (edit.new_text.as_str(), edit.range),
        other => panic!("unexpected edit {other:?}"),
    }
}

/// The help catalog of the catalog files of the workspace, without
/// documentation pages.
fn help_catalog() -> HelpCatalog {
    let dir = Path::new(
        std::env::var("CARGO_MANIFEST_DIR")
            .as_deref()
            .unwrap_or(env!("CARGO_MANIFEST_DIR")),
    )
    .join("../../catalog");
    let index = fs::read_to_string(dir.join(INDEX_FILE)).unwrap();
    let mut files: Vec<(String, String)> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
                && path.file_name().is_some_and(|name| name != INDEX_FILE)
        })
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read_to_string(&path).unwrap())
        })
        .collect();
    files.sort();
    let sources: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    HelpCatalog::from_sources(&index, &sources, Docs::empty()).unwrap()
}

#[test]
fn completes_command_names_with_their_group() {
    let commands = sample();
    let items = completion(
        request("count |> so", Variant::A, &commands),
        Position::new(0, 11),
    );
    assert_eq!(labels(&items), ["count", "find", "sort"]);
    assert_eq!(items[2].detail.as_deref(), Some("core"));
    let (text, range) = new_text(&items[2]);
    assert_eq!(text, "sort");
    assert_eq!((range.start.character, range.end.character), (9, 11));
}

#[test]
fn completes_parameters_not_yet_written() {
    let commands = sample();
    let items = completion(
        request("sort size ", Variant::A, &commands),
        Position::new(0, 10),
    );
    assert_eq!(labels(&items), ["by", "order"]);
    assert_eq!(new_text(&items[1]).0, "order: ");
    assert_eq!(items[1].sort_text.as_deref(), Some("0001"));
    let named = completion(
        request("sort by=size ", Variant::C, &commands),
        Position::new(0, 13),
    );
    assert_eq!(labels(&named), ["order"]);
    assert_eq!(new_text(&named[0]).0, "order=");
}

#[test]
fn completes_fields_of_the_input_records() {
    let commands = sample();
    let text = "find \"/srv\" |> sort ";
    let items = completion(request(text, Variant::A, &commands), Position::new(0, 20));
    let size = items.iter().find(|item| item.label == "size").unwrap();
    assert_eq!(size.kind, Some(CompletionItemKind::FIELD));
    assert_eq!(size.detail.as_deref(), Some("field of entry"));
    assert_eq!(size.sort_text.as_deref(), Some("~size"));
    assert!(labels(&items).starts_with(&["by", "order"]));
    let value = "find \"/srv\" |> sort by: ";
    let values = completion(request(value, Variant::A, &commands), Position::new(0, 24));
    assert!(labels(&values).contains(&"path"));
    let logical = "find \"/srv\" |> sort size and ";
    let fields = completion(
        request(logical, Variant::A, &commands),
        Position::new(0, 29),
    );
    assert!(
        fields
            .iter()
            .all(|item| item.kind == Some(CompletionItemKind::FIELD))
    );
    assert!(labels(&fields).contains(&"name"));
    let headless = completion(request("sort ", Variant::A, &commands), Position::new(0, 5));
    assert_eq!(labels(&headless), ["by", "order"]);
}

#[test]
fn completes_enumeration_values_and_references() {
    let commands = sample();
    let values = completion(
        request("sort size order: ", Variant::A, &commands),
        Position::new(0, 17),
    );
    assert_eq!(labels(&values), ["asc", "desc"]);
    let text = "let all = count\n@";
    let references = completion(request(text, Variant::A, &commands), Position::new(1, 1));
    assert_eq!(labels(&references), ["all"]);
    for (text, character) in [("frobnicate \"/srv\" ", 18), ("frobnicate x: ", 14)] {
        let unknown = completion(
            request(text, Variant::A, &commands),
            Position::new(0, character),
        );
        assert!(unknown.is_empty(), "{text}");
    }
    let other = completion(
        request("filter size > ", Variant::A, &commands),
        Position::new(0, 14),
    );
    assert!(other.is_empty());
}

#[test]
fn describes_commands_and_parameters_on_hover() {
    let commands = sample();
    let text = "count |> sort size order: desc";
    let command = hover(request(text, Variant::A, &commands), Position::new(0, 10)).unwrap();
    let HoverContents::Markup(markup) = &command.contents else {
        panic!("expected markup")
    };
    assert!(markup.value.starts_with("```nurt\nsort <by>\n```"));
    assert_eq!(command.range.map(|range| range.start.character), Some(9));
    let param = hover(request(text, Variant::A, &commands), Position::new(0, 20)).unwrap();
    let HoverContents::Markup(markup) = &param.contents else {
        panic!("expected markup")
    };
    assert!(markup.value.contains("Parameter of `sort`"));
    assert!(hover(request(text, Variant::A, &commands), Position::new(0, 15)).is_none());
    assert!(
        hover(
            request("frobnicate \"/srv\"", Variant::A, &commands),
            Position::new(0, 1)
        )
        .is_none()
    );
}

#[test]
fn describes_commands_and_error_codes_from_the_help() {
    let commands = sample();
    let help = help_catalog();
    let diagnostic = Diagnostic {
        range: Span::new(Position::new(0, 6), Position::new(0, 7)),
        severity: Some(DiagnosticSeverity::ERROR),
        code: Some(NumberOrString::String("E_SYNTAX".to_owned())),
        ..Diagnostic::default()
    };
    let correction = Diagnostic {
        code: Some(NumberOrString::String("L03".to_owned())),
        ..diagnostic.clone()
    };
    let diagnostics = [correction, diagnostic];
    let request = Request {
        help: Some(&help),
        diagnostics: &diagnostics,
        ..request("count ) |> sort size", Variant::A, &commands)
    };
    let command = hover(request, Position::new(0, 1)).unwrap();
    let HoverContents::Markup(markup) = &command.contents else {
        panic!("expected markup")
    };
    assert!(
        markup
            .value
            .starts_with("```nurt\ncount\n```\n\n```text\ncount — "),
        "{}",
        markup.value
    );
    let error = hover(request, Position::new(0, 6)).unwrap();
    let HoverContents::Markup(markup) = &error.contents else {
        panic!("expected markup")
    };
    assert!(
        markup.value.starts_with("```text\nE_SYNTAX"),
        "{}",
        markup.value
    );
    assert_eq!(error.range, Some(diagnostics[1].range));
    assert!(hover(request, Position::new(0, 8)).is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
