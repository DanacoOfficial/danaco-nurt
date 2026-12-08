// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/complete_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (complete_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;

fn vocabulary() -> Vocabulary {
    Vocabulary::from_documents(&[json!({
        "format": "nurt-catalog-result/1",
        "commands": [
            {"name": "find", "summary": "list", "forms": [{"params": [{"name": "path"}, {"name": "name"}]}]},
            {"name": "remove", "params": [{"name": "path"}, {"name": "recursive"}]}
        ]
    })])
}

#[test]
fn commands_and_parameters_are_read_from_documents() {
    let vocabulary = vocabulary();
    assert!(vocabulary.knows("find"));
    assert_eq!(
        vocabulary.command("find").map(|c| c.params.clone()),
        Some(vec!["path".to_owned(), "name".to_owned()])
    );
    assert!(!vocabulary.knows("copy"));
    assert_eq!(
        Vocabulary::from_documents(&[Json::Null]),
        Vocabulary::default()
    );
}

#[test]
fn first_word_completes_to_commands_and_session_words() {
    let (start, found) = vocabulary().complete("re", 2);
    assert_eq!(start, 0);
    assert_eq!(found, vec!["remove".to_owned()]);
    let (_, all) = vocabulary().complete("", 0);
    assert!(all.contains(&"find".to_owned()) && all.contains(&"exit".to_owned()));
}

#[test]
fn later_words_complete_to_parameters() {
    let (start, found) = vocabulary().complete("remove pa", 9);
    assert_eq!(start, 7);
    assert_eq!(found, vec!["path:".to_owned()]);
    assert!(vocabulary().complete("unknown pa", 10).1.is_empty());
}

#[test]
fn a_stage_after_a_pipe_completes_to_commands_only() {
    let line = "find \"/srv\" |> re";
    let (start, found) = vocabulary().complete(line, line.len());
    assert_eq!(&line[start..], "re");
    assert_eq!(found, vec!["remove".to_owned()]);
    let (_, none) = vocabulary().complete("find |> ex", 10);
    assert!(none.is_empty());
}

#[test]
fn completion_position_inside_a_character_is_rounded_down() {
    let (start, _) = vocabulary().complete("\u{142}a", 1);
    assert_eq!(start, 0);
}

#[test]
fn tokens_cover_the_whole_line() {
    let line = "find \"/srv/a b\" |> remove path: \"x\\\"y\"  ";
    let tokens = vocabulary().tokens(line);
    let joined: String = tokens.iter().map(|(_, part)| part.as_str()).collect();
    assert_eq!(joined, line);
    let kinds: Vec<TokenKind> = tokens.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds[0], TokenKind::Command);
    assert!(kinds.contains(&TokenKind::Pipe));
    assert_eq!(
        tokens
            .iter()
            .filter(|(kind, _)| *kind == TokenKind::Text)
            .count(),
        2
    );
}

#[test]
fn unterminated_text_runs_to_the_end() {
    let tokens = vocabulary().tokens("find \"/srv");
    assert_eq!(tokens.last().map(|(kind, _)| *kind), Some(TokenKind::Text));
}

#[test]
fn position_beyond_the_line_is_the_end_of_the_line() {
    let (start, found) = vocabulary().complete("fi", 99);
    assert_eq!((start, found), (0, vec!["find".to_owned()]));
    let (start, found) = vocabulary().complete("", 5);
    assert_eq!(start, 0);
    assert!(found.contains(&"remove".to_owned()));
}

#[test]
fn multi_byte_words_are_completed_at_byte_offsets() {
    let line = "\u{142}\u{f3}d\u{17a} |> re";
    let (start, found) = vocabulary().complete(line, line.len());
    assert_eq!(&line[start..], "re");
    assert_eq!(found, vec!["remove".to_owned()]);
    let (start, found) = vocabulary().complete("remove \u{142}a", "remove \u{142}a".len());
    assert_eq!(start, 7);
    assert!(found.is_empty());
}

#[test]
fn parameters_are_listed_once_and_sorted() {
    let documents = [json!({"commands": [
        {"name": "sort", "params": [{"name": "order"}, {"name": "by"}, {"name": "by"}]}
    ]})];
    let vocabulary = Vocabulary::from_documents(&documents);
    let (_, found) = vocabulary.complete("sort ", 5);
    assert_eq!(found, vec!["by:".to_owned(), "order:".to_owned()]);
}

#[test]
fn commands_found_twice_in_the_documents_are_kept_once() {
    let command = json!({"name": "find", "summary": "list", "params": [{"name": "path"}]});
    let vocabulary = Vocabulary::from_documents(&[command.clone(), command]);
    let (_, found) = vocabulary.complete("fi", 2);
    assert_eq!(found, vec!["find".to_owned()]);
}

#[test]
fn commands_are_found_in_nested_documents_and_session_words_only_at_the_start() {
    let documents = [json!({"group": {"items": [{"name": "git.status", "forms": []}]}})];
    let vocabulary = Vocabulary::from_documents(&documents);
    assert!(vocabulary.knows("git.status"));
    let (_, at_start) = vocabulary.complete("ex", 2);
    assert_eq!(at_start, vec!["exit".to_owned()]);
    let (_, after_pipe) = vocabulary.complete("git.status |> ex", 16);
    assert!(after_pipe.is_empty());
}

#[test]
fn the_stage_after_a_pipe_looks_up_its_own_command() {
    let line = "find \"/srv\" |> remove pa";
    let (start, found) = vocabulary().complete(line, line.len());
    assert_eq!(&line[start..], "pa");
    assert_eq!(found, vec!["path:".to_owned()]);
}

#[test]
fn tokens_cover_multi_byte_text_and_crlf() {
    let line = "find \"\u{1f600}\" |>\r\n  remove";
    let tokens = vocabulary().tokens(line);
    let joined: String = tokens.iter().map(|(_, part)| part.as_str()).collect();
    assert_eq!(joined, line);
    assert!(tokens.contains(&(TokenKind::Text, "\"\u{1f600}\"".to_owned())));
    assert!(tokens.contains(&(TokenKind::Space, "\r\n  ".to_owned())));
}

#[test]
fn a_name_that_is_not_a_command_is_a_word() {
    let tokens = vocabulary().tokens("frobnicate find");
    let kinds: Vec<TokenKind> = tokens.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        vec![TokenKind::Word, TokenKind::Space, TokenKind::Word]
    );
    assert!(vocabulary().tokens("").is_empty());
}

#[test]
fn a_text_with_an_escaped_quote_is_one_token() {
    let tokens = vocabulary().tokens("\"a\\\"b\" c");
    assert_eq!(tokens[0], (TokenKind::Text, "\"a\\\"b\"".to_owned()));
    assert_eq!(string_length("\"a\\\\\" x"), 5);
}

#[test]
fn words_that_touch_a_pipe_are_split() {
    let tokens = vocabulary().tokens("find|>remove");
    let kinds: Vec<TokenKind> = tokens.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        vec![TokenKind::Command, TokenKind::Pipe, TokenKind::Command]
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
