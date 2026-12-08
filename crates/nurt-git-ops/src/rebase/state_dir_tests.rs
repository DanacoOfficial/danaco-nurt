// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-ops/src/rebase/state_dir_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (state_dir_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn author_script_quotes_like_git() {
    let author = AuthorScript {
        name: "O'Brien!".into(),
        email: "o@e".into(),
        date: "@1700000000 +0100".into(),
    };
    let text = author.render();
    assert_eq!(
            text,
            b"GIT_AUTHOR_NAME='O'\\''Brien'\\!''\nGIT_AUTHOR_EMAIL='o@e'\nGIT_AUTHOR_DATE='@1700000000 +0100'\n".to_vec()
        );
    assert_eq!(AuthorScript::parse(&text).ok(), Some(author));
}

#[test]
fn author_script_keeps_multi_byte_names_and_rejects_malformed_text() {
    let author = AuthorScript {
        name: "Zażółć Gęślą".into(),
        email: "z@example.com".into(),
        date: "@1700000000 +0100".into(),
    };
    assert_eq!(AuthorScript::parse(&author.render()).ok(), Some(author));
    assert!(AuthorScript::parse(b"GIT_AUTHOR_NAME=abc\n").is_err());
    assert!(AuthorScript::parse(b"GIT_AUTHOR_NAME='a'\n").is_err());
}

#[test]
fn author_header_round_trips() {
    let author = AuthorScript::from_header(BStr::new("A U <a@e> 1700000000 +0100")).ok();
    assert_eq!(
        author.as_ref().map(|author| author.header()),
        Some(BString::from("A U <a@e> 1700000000 +0100"))
    );
    assert_eq!(
        author.map(|author| author.date),
        Some(BString::from("@1700000000 +0100"))
    );
}

#[test]
fn backup_has_summary_and_help() {
    let item = TodoItem {
        id: ObjectId::from_bytes_or_panic(&[1; 20]),
        subject: "t1".into(),
    };
    let text =
        String::from_utf8(todo_backup(&[item], "aaaaaaa..bbbbbbb", "aaaaaaa")).unwrap_or_default();
    assert!(text.starts_with("pick 0101010101010101010101010101010101010101 # t1\n\n# Rebase aaaaaaa..bbbbbbb onto aaaaaaa (1 command)\n#\n# Commands:\n"));
    assert!(
        text.ends_with("# However, if you remove everything, the rebase will be aborted.\n#\n")
    );
}

#[test]
fn todo_parser_rejects_interactive_commands() {
    let resolve = |_: &str| -> Result<(ObjectId, String)> {
        Ok((ObjectId::null(gix_hash::Kind::Sha1), String::new()))
    };
    assert!(
        parse_todo(b"pick 0101 # a\n# note\n\ndrop 0202 # b\n", &resolve)
            .is_ok_and(|items| items.len() == 1)
    );
    assert!(parse_todo(b"edit 0101 # a\n", &resolve).is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
