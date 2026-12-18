// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::executor::construct::tests
// Responsibility:   Tests of construct.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::{overlapping, trace_text, without_unchanged_of_changed};
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::value::Value;

/// Covers the case: the note unchanged of a path that the construct changed is left out.
#[test]
fn the_note_unchanged_of_a_changed_path_is_left_out() {
    let changes = crate::effect::change_facts(
        vec![Change::new(
            nurt_testkit::paths::abs("/srv/f.txt"),
            ChangeAction::Create,
        )],
        None,
    );
    let file = nurt_testkit::paths::abs("/srv/f.txt");
    let other = nurt_testkit::paths::abs("/srv/other.txt");
    let at = |code: Notable, path: &str| NotableEntry {
        path: Some(path.to_owned()),
        ..NotableEntry::new(code)
    };
    let kept = without_unchanged_of_changed(
        vec![
            at(Notable::Unchanged, &file),
            at(Notable::Unchanged, &other),
            at(Notable::NothingMatched, &file),
            NotableEntry::new(Notable::Unchanged),
        ],
        &changes,
    );
    let shown: Vec<(&str, Option<&str>)> = kept
        .iter()
        .map(|entry| (entry.code.as_str(), entry.path.as_deref()))
        .collect();
    assert_eq!(
        shown,
        [
            ("unchanged", Some(other.as_str())),
            ("nothing_matched", Some(file.as_str())),
            ("unchanged", None),
        ]
    );
}

/// Covers the case: trace text shows scalars lists and types.
#[test]
fn trace_text_shows_scalars_lists_and_types() {
    assert_eq!(trace_text(&Value::Int(7)), "7");
    assert_eq!(trace_text(&Value::Bool(true)), "true");
    assert_eq!(trace_text(&Value::Text("a".to_owned())), "a");
    assert_eq!(
        trace_text(&Value::List(vec![Value::Int(1), Value::Int(2)])),
        "list of 2"
    );
    let long = trace_text(&Value::Text("x".repeat(200)));
    assert_eq!(long.chars().count(), 81);
    assert!(long.ends_with('\u{2026}'));
}

/// Converts the items into the list of claims for the tests.
fn claims(items: &[(&str, usize)]) -> Vec<(String, usize)> {
    items
        .iter()
        .map(|(path, n)| ((*path).to_owned(), *n))
        .collect()
}

/// Covers the case: a path and a descendant overlap even when other names sort between.
#[test]
fn a_path_and_a_descendant_overlap_even_when_other_names_sort_between() {
    assert!(overlapping(&claims(&[
        ("/srv/a", 1),
        ("/srv/a.log", 2),
        ("/srv/a/x", 3),
    ])));
}

/// Covers the case: disjoint paths and the same iteration do not overlap.
#[test]
fn disjoint_paths_and_the_same_iteration_do_not_overlap() {
    assert!(!overlapping(&claims(&[
        ("/srv/a", 1),
        ("/srv/a.log", 2),
        ("/srv/ab/x", 3),
    ])));
    assert!(!overlapping(&claims(&[("/srv/a", 1), ("/srv/a/x", 1)])));
}

/// Covers the case: the same target overlaps.
#[test]
fn the_same_target_overlaps() {
    assert!(overlapping(&claims(&[("/srv/a", 1), ("/srv/a", 2)])));
}

/// Covers the case: windows separators and case are compared cautiously.
#[test]
fn windows_separators_and_case_are_compared_cautiously() {
    assert!(overlapping(&claims(&[
        ("C:\\Srv\\A", 1),
        ("c:/srv/a/x", 2)
    ])));
    assert!(overlapping(&claims(&[("/Srv/A", 1), ("/srv/a", 2)])));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
