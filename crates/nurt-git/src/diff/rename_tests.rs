// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/diff/rename_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (rename_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::diff::source::{MODE_FILE, MODE_LINK};

fn side() -> Option<Entry> {
    Some(Entry {
        mode: MODE_FILE,
        id: None,
    })
}

fn pair(path: &str, old: bool, new: bool) -> FilePair {
    FilePair {
        path: path.into(),
        old_path: None,
        old: if old { side() } else { None },
        new: if new { side() } else { None },
        similarity: None,
        copied: false,
    }
}

fn run(pairs: Vec<FilePair>, contents: &[(&str, &str)], options: &RenameOptions) -> Vec<FilePair> {
    let mut load = |path: &BStr, _entry: &Entry| -> Result<Vec<u8>, Error> {
        Ok(contents
            .iter()
            .find(|(name, _)| path == name.as_bytes())
            .map(|(_, content)| content.as_bytes().to_vec())
            .unwrap_or_default())
    };
    detect_renames(pairs, options, &mut load).unwrap()
}

#[test]
fn pairs_identical_content_as_full_rename() {
    let pairs = vec![pair("old.txt", true, false), pair("new.txt", false, true)];
    let found = run(
        pairs,
        &[("old.txt", "same\n"), ("new.txt", "same\n")],
        &RenameOptions::default(),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, "new.txt");
    assert_eq!(found[0].old_path, Some("old.txt".into()));
    assert_eq!(found[0].similarity, Some(100));
    assert!(!found[0].copied);
}

#[test]
fn pairs_similar_content_above_threshold() {
    let old = "line one\nline two\nline three\nline four\n";
    let new = "line one\nline two\nline three\nline 4\n";
    let pairs = vec![pair("a.txt", true, false), pair("b.txt", false, true)];
    let found = run(
        pairs,
        &[("a.txt", old), ("b.txt", new)],
        &RenameOptions::default(),
    );
    assert_eq!(found.len(), 1);
    let score = found[0].similarity.unwrap();
    assert!((50..100).contains(&score), "{score}");
}

#[test]
fn treats_crlf_and_lf_text_as_similar() {
    let lf = "line one\nline two\nline three\nline four\n";
    let crlf = "line one\r\nline two\r\nline three\r\nline four\r\n";
    let pairs = vec![pair("a.txt", true, false), pair("b.txt", false, true)];
    let found = run(
        pairs,
        &[("a.txt", lf), ("b.txt", crlf)],
        &RenameOptions::default(),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].old_path, Some("a.txt".into()));
    let score = found[0].similarity.unwrap();
    assert!((50..100).contains(&score), "{score}");
}

#[test]
fn keeps_dissimilar_files_apart() {
    let pairs = vec![pair("a.txt", true, false), pair("b.txt", false, true)];
    let found = run(
        pairs,
        &[("a.txt", "alpha\nbeta\n"), ("b.txt", "gamma\ndelta\n")],
        &RenameOptions::default(),
    );
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|pair| pair.old_path.is_none()));
}

#[test]
fn prefers_same_file_name_for_identical_content() {
    let pairs = vec![
        pair("x/a.txt", true, false),
        pair("x/b.txt", true, false),
        pair("y/b.txt", false, true),
    ];
    let found = run(
        pairs,
        &[
            ("x/a.txt", "same\n"),
            ("x/b.txt", "same\n"),
            ("y/b.txt", "same\n"),
        ],
        &RenameOptions::default(),
    );
    let renamed = found.iter().find(|pair| pair.path == "y/b.txt").unwrap();
    assert_eq!(renamed.old_path, Some("x/b.txt".into()));
}

#[test]
fn detects_copies_of_modified_files() {
    let options = RenameOptions::from_config(Some("copies")).unwrap();
    let pairs = vec![pair("a.txt", true, true), pair("c.txt", false, true)];
    let found = run(
        pairs,
        &[
            ("a.txt", "shared text\nmore\n"),
            ("c.txt", "shared text\nmore\n"),
        ],
        &options,
    );
    let copy = found.iter().find(|pair| pair.path == "c.txt").unwrap();
    assert!(copy.copied);
    assert_eq!(copy.old_path, Some("a.txt".into()));
    assert!(
        found
            .iter()
            .any(|pair| pair.path == "a.txt" && pair.old_path.is_none())
    );
}

#[test]
fn ignores_empty_files_and_mismatched_types() {
    let pairs = vec![pair("a", true, false), pair("b", false, true)];
    assert_eq!(run(pairs, &[], &RenameOptions::default()).len(), 2);
    let mut link = pair("l", false, true);
    link.new = Some(Entry {
        mode: MODE_LINK,
        id: None,
    });
    let pairs = vec![pair("f", true, false), link];
    let found = run(
        pairs,
        &[("f", "target text\n"), ("l", "target text\n")],
        &RenameOptions::default(),
    );
    assert_eq!(found.len(), 1);
}

#[test]
fn reads_configuration_values() {
    assert!(RenameOptions::from_config(None).is_some());
    assert!(RenameOptions::from_config(Some("false")).is_none());
    assert!(RenameOptions::from_config(Some("true")).is_some_and(|options| !options.copies));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
