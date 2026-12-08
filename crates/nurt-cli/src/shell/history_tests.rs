// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/shell/history_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (history_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn history() -> History {
    let mut history = History::new();
    history.push("list \"/srv\" glob: \"*.log\"");
    history.push("git.status");
    history.push("remove \"/tmp/a b\"");
    history
}

fn expanded(history: &History, line: &str) -> String {
    history.expand(line).unwrap().unwrap()
}

#[test]
fn bang_bang_repeats_the_last_line() {
    assert_eq!(expanded(&history(), "!!"), "remove \"/tmp/a b\"");
    assert_eq!(
        expanded(&history(), "preview !!"),
        "preview remove \"/tmp/a b\""
    );
}

#[test]
fn word_designators_select_words_of_the_event() {
    let history = history();
    assert_eq!(expanded(&history, "read !$"), "read \"/tmp/a b\"");
    assert_eq!(expanded(&history, "read !^"), "read \"/tmp/a b\"");
    assert_eq!(expanded(&history, "x !-3:*"), "x \"/srv\" glob: \"*.log\"");
    assert_eq!(expanded(&history, "x !!:0"), "x remove");
    assert_eq!(expanded(&history, "x !-3:1-2"), "x \"/srv\" glob:");
    assert_eq!(expanded(&history, "x !-3:2-"), "x glob: \"*.log\"");
}

#[test]
fn events_are_found_by_number_offset_prefix_and_text() {
    let history = history();
    assert_eq!(expanded(&history, "!2"), "git.status");
    assert_eq!(expanded(&history, "!-3"), "list \"/srv\" glob: \"*.log\"");
    assert_eq!(expanded(&history, "!git"), "git.status");
    assert_eq!(
        expanded(&history, "!?glob?"),
        "list \"/srv\" glob: \"*.log\""
    );
}

#[test]
fn missing_events_and_words_are_errors() {
    let history = history();
    assert!(
        history
            .expand("!9")
            .unwrap_err()
            .contains("event not found")
    );
    assert!(history.expand("!zzz").is_err());
    assert!(history.expand("!!:9").unwrap_err().contains("no such word"));
    assert!(History::new().expand("!!").is_err());
}

#[test]
fn quick_substitution_replaces_the_first_match() {
    let history = history();
    assert_eq!(expanded(&history, "^a b^c d^"), "remove \"/tmp/c d\"");
    assert_eq!(expanded(&history, "^tmp^var"), "remove \"/var/a b\"");
    assert!(history.expand("^zzz^y").unwrap_err().contains("failed"));
    assert!(history.expand("^zzz").is_err());
}

#[test]
fn text_comments_operators_and_escapes_are_left_alone() {
    let history = history();
    assert_eq!(history.expand("write \"/a\" text: \"hi!\"").unwrap(), None);
    assert_eq!(history.expand("filter x != 1").unwrap(), None);
    assert_eq!(history.expand("filter x !~ \"a\"").unwrap(), None);
    assert_eq!(history.expand("a # !!").unwrap(), None);
    assert_eq!(history.expand("a \\!!").unwrap(), None);
    assert_eq!(history.expand("a ! b").unwrap(), None);
    assert_eq!(history.expand("a !").unwrap(), None);
}

#[test]
fn push_skips_empty_lines_and_repetitions() {
    let mut history = History::new();
    history.push("  ");
    history.push("a");
    history.push("a");
    history.push("b");
    assert_eq!(history.len(), 2);
    assert_eq!(history.listing(Some(1)), "    2  b");
    assert_eq!(history.get(1), Some("a"));
    assert_eq!(history.get(0), None);
}

#[test]
fn file_text_is_read_without_self_references() {
    let history = History::from_file_text("a\n!!\n\n^x^y\nb<\\n>c\n");
    assert_eq!(history.entries(), ["a", "b\nc"]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
