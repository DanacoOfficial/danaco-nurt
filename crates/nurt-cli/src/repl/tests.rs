// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::repl::tests
// Responsibility:   Tests of repl.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;

/// Builds the vocabulary used by the tests.
fn vocabulary() -> Vocabulary {
    Vocabulary::from_documents(&[json!({
        "format": "nurt-catalog-result/1",
        "commands": [{"name": "find", "params": [{"name": "path"}]}]
    })])
}

/// Covers the case: interrupt is taken once.
#[test]
fn interrupt_is_taken_once() {
    let interrupt = Interrupt::new();
    assert!(!interrupt.take());
    interrupt.raise();
    assert!(interrupt.is_raised());
    assert!(interrupt.take());
    assert!(!interrupt.is_raised());
    assert!(!interrupt.take());
}

/// Covers the case: interrupt clones share the event.
#[test]
fn interrupt_clones_share_the_event() {
    let interrupt = Interrupt::new();
    interrupt.clone().raise();
    assert!(interrupt.take());
}

/// Checks that causes of a log problem are listed once and bounded.
#[test]
fn causes_of_a_log_problem_are_listed_once_and_bounded() {
    use nurt_contracts::error::{Error, ErrorCode};
    let problem = Error::new(ErrorCode::Io, "entries could not be recovered")
        .with_detail("causes", json!(["a", "a", "b", "c", "d", "e", "f"]));
    assert_eq!(recovery_causes(&problem), ["a", "b", "c", "d", "e"]);
    let plain = Error::new(ErrorCode::Io, "the trash directory cannot be read");
    assert!(recovery_causes(&plain).is_empty());
}

/// Covers the case: the prompt names the base directory of the session.
#[test]
fn the_prompt_names_the_base_directory_of_the_session() {
    assert_eq!(prompt_text(None), "nurt");
    assert_eq!(prompt_text(Some("/srv/app")), "nurt /srv/app");
}

/// Covers the case: a base directory is resolved without dot segments.
#[test]
fn a_base_directory_is_resolved_without_dot_segments() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("a/b")).unwrap();
    std::fs::write(root.join("file"), b"x").unwrap();
    assert_eq!(
        resolve_base(Some(&root), Path::new("a/./b/..")),
        Ok(root.join("a"))
    );
    assert_eq!(resolve_base(None, &root.join("a/b")), Ok(root.join("a/b")));
    assert!(
        resolve_base(Some(&root), Path::new("file"))
            .unwrap_err()
            .ends_with("is not a directory")
    );
    assert!(
        resolve_base(None, Path::new("a"))
            .unwrap_err()
            .contains("the session has no base directory")
    );
}

/// Covers the case: a file is translated by its extension.
#[test]
fn a_file_is_translated_by_its_extension() {
    assert_eq!(source_dialect(Path::new("/a/init.nurt")), None);
    assert_eq!(source_dialect(Path::new("/a/INIT.NURT")), None);
    assert_eq!(
        source_dialect(Path::new("/a/profile.ps1")),
        Some(Dialect::PowerShell)
    );
    assert_eq!(source_dialect(Path::new("/a/.bashrc")), Some(Dialect::Bash));
    assert_eq!(
        source_dialect(Path::new("/a/setup.sh")),
        Some(Dialect::Bash)
    );
}

/// Covers the case: a habit is a session statement that changes the line.
#[test]
fn a_habit_is_a_session_statement_that_changes_the_line() {
    assert_eq!(
        habit("set -o vi").map(|found| found.text),
        Some("edit_mode vi".to_owned())
    );
    assert_eq!(habit("history 5"), None);
    assert_eq!(habit("fc -l -n 1 1"), None);
    assert_eq!(habit("edit_mode vi"), None);
    assert_eq!(habit("list \"/srv\""), None);
}

/// Covers the case: the prompt function gets the facts it declares.
#[test]
fn the_prompt_function_gets_the_facts_it_declares() {
    let facts = prompt::PromptFacts {
        dir: "/srv".to_owned(),
        code: 3,
        jobs: 2,
        ..prompt::PromptFacts::default()
    };
    assert_eq!(prompt_argument("code", &facts).as_deref(), Some("code: 3"));
    assert_eq!(
        prompt_argument("dir", &facts).as_deref(),
        Some("dir: \"/srv\"")
    );
    assert_eq!(prompt_argument("jobs", &facts).as_deref(), Some("jobs: 2"));
    assert_eq!(prompt_argument("other", &facts), None);
}

/// Covers the case: fc designators are numbers offsets and prefixes.
#[test]
fn fc_designators_are_numbers_offsets_and_prefixes() {
    let entries: Vec<String> = ["list \"/a\"", "git.status", "remove \"/b\""]
        .iter()
        .map(|entry| (*entry).to_owned())
        .collect();
    assert_eq!(fc_designator(&entries, "2"), Ok(1));
    assert_eq!(fc_designator(&entries, "-1"), Ok(2));
    assert_eq!(fc_designator(&entries, "git"), Ok(1));
    assert!(fc_designator(&entries, "9").is_err());
    assert!(fc_designator(&entries, "zzz").is_err());
    let list = FcArgs {
        list: true,
        ..FcArgs::default()
    };
    assert_eq!(fc_range(&entries, &list), Ok((0, 2)));
    assert_eq!(fc_range(&entries, &FcArgs::default()), Ok((2, 2)));
    assert!(fc_range(&[], &list).is_err());
    let listing = fc_listing(&entries, 0, 1, &FcArgs::default());
    assert_eq!(listing, "    1\tlist \"/a\"\n    2\tgit.status");
}

/// Covers the case: a line is split at its first white space.
#[test]
fn a_line_is_split_at_its_first_white_space() {
    assert_eq!(split_word("find \"/srv\""), ("find", "\"/srv\""));
    assert_eq!(split_word("exit"), ("exit", ""));
    assert_eq!(split_word("fg   3 "), ("fg", "3"));
    assert_eq!(split_word("bg\tfind \"/srv\""), ("bg", "find \"/srv\""));
    assert_eq!(split_word("pom\u{f3}c  \u{15b}"), ("pom\u{f3}c", "\u{15b}"));
    assert_eq!(split_word(""), ("", ""));
}

/// Covers the case: plain lines keep blank lines and strip only line endings.
#[test]
fn plain_lines_keep_blank_lines_and_strip_only_line_endings() {
    let mut input: &[u8] = b"  a \r\n\n\xc5\x82\r";
    let mut lines = PlainLines::new(&mut input);
    assert_eq!(lines.read_line(), Input::Line("  a ".to_owned()));
    assert_eq!(lines.read_line(), Input::Line(String::new()));
    assert_eq!(lines.read_line(), Input::Line("\u{142}".to_owned()));
    assert_eq!(lines.read_line(), Input::End);
    assert_eq!(lines.failure(), None);
}

/// Covers the case: plain lines report input that cannot be read.
#[test]
fn plain_lines_report_input_that_cannot_be_read() {
    let mut input: &[u8] = b"ok\n\xff\xfe\n";
    let mut lines = PlainLines::new(&mut input);
    assert_eq!(lines.read_line(), Input::Line("ok".to_owned()));
    assert_eq!(lines.read_line(), Input::End);
    assert!(lines.failure().is_some());
    assert_eq!(lines.failure_label(), "the input cannot be read");
}

/// Covers the case: interrupt is not raised when created and cannot be taken twice.
#[test]
fn interrupt_is_not_raised_when_created_and_cannot_be_taken_twice() {
    let interrupt = Interrupt::default();
    assert!(!interrupt.is_raised());
    interrupt.raise();
    interrupt.raise();
    assert!(interrupt.take());
    assert!(!interrupt.take());
}

/// Covers the case: handler is installed once per process.
#[test]
fn handler_is_installed_once_per_process() {
    let interrupt = Interrupt::new();
    assert!(interrupt.install_handler().is_ok());
    assert!(interrupt.install_handler().is_err());
}

/// Covers the case: completer replaces the word before the cursor.
#[test]
fn completer_replaces_the_word_before_the_cursor() {
    let mut completer = Suggestions::new(vocabulary());
    let found = reedline::Completer::complete(&mut completer, "fi", 2);
    let values: Vec<String> = found
        .suggestions()
        .iter()
        .map(|s| s.value.clone())
        .collect();
    assert_eq!(values, vec!["find".to_owned()]);
}

/// Covers the case: highlighter styles every part of the line.
#[test]
fn highlighter_styles_every_part_of_the_line() {
    let highlighter = Coloured(vocabulary(), Theme::new(true));
    let styled = highlighter.highlight("find path: \"/srv\" | find", 0);
    assert_eq!(styled.raw_string(), "find path: \"/srv\" | find");
    assert!(styled.buffer.len() > 4);
}

/// Covers the case: editor is created with and without a history file.
#[test]
fn editor_is_created_with_and_without_a_history_file() {
    let temp = tempfile::tempdir().unwrap();
    assert!(EditorLines::new(&vocabulary(), temp.path().join(HISTORY_FILE)).is_ok());
    _ = EditorLines::without_history(&vocabulary());
    assert!(EditorLines::new(&vocabulary(), temp.path().to_path_buf()).is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
