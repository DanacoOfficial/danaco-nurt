// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-docgen/src/consistency_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (consistency_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::catalog::fixtures::catalog;
use crate::check::CatalogChecker;

fn facts() -> Facts {
    Facts::from_catalog(&catalog(), Some(2230), Some(4900))
}

#[cfg(unix)]
#[test]
fn the_walk_over_markdown_files_ignores_symbolic_links() {
    let dir = tempfile::tempdir().expect("directory");
    let docs = dir.path().join("docs");
    std::fs::create_dir(&docs).expect("docs");
    std::fs::write(docs.join("a.md"), "a").expect("file");
    std::os::unix::fs::symlink(dir.path(), docs.join("loop")).expect("link");
    std::os::unix::fs::symlink(docs.join("a.md"), docs.join("b.md")).expect("link");
    let found = markdown_files(dir.path()).expect("walk");
    assert_eq!(found, [docs.join("a.md")]);
}

#[test]
fn accepts_counts_that_match_the_catalog() {
    let facts = facts();
    assert!(
        check_text(
            "a.md",
            "The 4 core commands and 5 commands in total.",
            &facts
        )
        .is_empty()
    );
    assert!(check_text("a.md", "There is 1 optional groups entry.", &facts).is_empty());
}

#[test]
fn reports_wrong_core_and_total_counts() {
    let facts = facts();
    let problems = check_text("a.md", "The 33 core commands.\nAll 148 commands.", &facts);
    assert_eq!(problems.len(), 2);
    assert!(problems[0].starts_with("a.md:1:"));
    assert!(problems[1].contains("148 commands"));
}

#[test]
fn reports_wrong_group_count() {
    assert_eq!(check_text("a.md", "14 optional groups", &facts()).len(), 1);
}

#[test]
fn checks_token_counts_against_measurement() {
    let facts = facts();
    assert!(check_text("a.md", "About 2,230 tokens.", &facts).is_empty());
    assert_eq!(check_text("a.md", "About 2,000 tokens.", &facts).len(), 1);
    let unmeasured = Facts {
        core_tokens: None,
        total_tokens: None,
        ..facts
    };
    assert_eq!(
        check_text("a.md", "About 2,230 tokens.", &unmeasured).len(),
        1
    );
}

#[test]
fn ignores_code_blocks_and_code_spans() {
    let text = "```text\n999 commands\n```\nUse `148 commands` here.\n";
    assert!(check_text("a.md", text, &facts()).is_empty());
}

#[test]
fn reports_narrowing_phrases() {
    let problems = check_text(
        "a.md",
        "The scope depends on the maturity of the parts.",
        &facts(),
    );
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("narrows the scope"));
}

#[test]
fn checks_examples_of_a_tree() {
    let dir = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        dir.path().join("a.md"),
        "```nurt example\nfnid \"/a\"\n```\n",
    )
    .expect("write");
    std::fs::write(
        dir.path().join("_t.md"),
        "```nurt example\n<program>\n```\n",
    )
    .expect("write");
    let catalog = catalog();
    let problems =
        check_examples_in_tree(dir.path(), &CatalogChecker::new(&catalog)).expect("tree readable");
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("a.md: example 1: E_UNKNOWN_COMMAND"));
}

#[test]
fn numbers_with_separators_and_punctuation_are_parsed() {
    assert_eq!(parse_number("2,230"), Some(2230));
    assert_eq!(parse_number("(148)"), Some(148));
    assert_eq!(parse_number("1.0"), None);
    assert_eq!(parse_number("word"), None);
    assert_eq!(parse_number(""), None);
}

#[test]
fn prose_lines_skip_fenced_blocks_and_code_spans_and_keep_line_numbers() {
    let lines = prose_lines("a `x` b\n```\nhidden\n```\nlast\n");
    assert_eq!(lines, vec![(1, "a   b".to_owned()), (5, "last".to_owned())]);
}

#[test]
fn group_counts_are_checked_in_both_phrasings() {
    let facts = facts();
    assert!(check_text("a.md", "There are 1 optional groups.", &facts).is_empty());
    assert_eq!(
        check_text("a.md", "There are 3 command groups.", &facts).len(),
        1
    );
}

#[test]
fn markdown_files_are_listed_in_sorted_order() {
    let dir = tempfile::tempdir().expect("temporary directory");
    std::fs::create_dir(dir.path().join("sub")).expect("create");
    for name in ["b.md", "a.md", "sub/c.md"] {
        std::fs::write(dir.path().join(name), "x").expect("write");
    }
    let files = markdown_files(dir.path()).expect("tree readable");
    let names: Vec<String> = files
        .iter()
        .map(|path| {
            path.strip_prefix(dir.path())
                .expect("below the root")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    assert_eq!(names, ["a.md", "b.md", "sub/c.md"]);
}

#[test]
fn a_missing_directory_is_an_error() {
    let dir = tempfile::tempdir().expect("temporary directory");
    assert!(markdown_files(&dir.path().join("absent")).is_err());
}

#[test]
fn lists_markdown_files_recursively() {
    let dir = tempfile::tempdir().expect("temporary directory");
    std::fs::create_dir(dir.path().join("sub")).expect("create");
    std::fs::write(dir.path().join("sub").join("b.md"), "x").expect("write");
    std::fs::write(dir.path().join("c.txt"), "x").expect("write");
    let files = markdown_files(dir.path()).expect("tree readable");
    assert_eq!(files.len(), 1);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
