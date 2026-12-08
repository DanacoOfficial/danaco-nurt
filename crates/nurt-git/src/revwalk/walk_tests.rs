// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/revwalk/walk_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (walk_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::revwalk::fixture::Fixture;
use crate::revwalk::spec;
use bstr::BString;

fn walk(fixture: &Fixture, revision: &str, options: WalkOptions) -> Vec<String> {
    let repo = fixture.open();
    let tips = spec::resolve(&repo, revision).unwrap();
    let ids: Vec<ObjectId> = Walk::new(&repo, &tips, options)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    ids.iter().map(|id| fixture.message_of(*id)).collect()
}

fn paths(list: &[&str]) -> WalkOptions {
    WalkOptions {
        simplify: Some(PathFilter::new(
            list.iter().map(|path| BString::from(*path)).collect(),
        )),
        ..WalkOptions::default()
    }
}

/// History in which `main other` and `topic f` both follow `base` and
/// `merge` joins them, taking `f` from `topic f`.
fn merged() -> Fixture {
    let mut fixture = Fixture::new();
    let base = fixture.commit("base", &[("f", Some("base\n")), ("other", Some("o\n"))]);
    let topic = fixture.commit_on(&[base], "topic f", &[("f", Some("base\nfoo\n"))]);
    fixture.branch("topic", topic);
    let main = fixture.commit_on(&[base], "main other", &[("other", Some("o\nm\n"))]);
    let merge = fixture.commit_on(&[main, topic], "merge", &[("f", Some("base\nfoo\n"))]);
    fixture.branch("main", merge);
    fixture
}

#[test]
fn lists_newest_first_with_ties_in_reach_order() {
    let fixture = merged();
    assert_eq!(
        walk(&fixture, "HEAD", WalkOptions::default()),
        ["merge", "main other", "topic f", "base"]
    );
    let mut same_time = Fixture::new();
    same_time.freeze_clock();
    let base = same_time.commit("base", &[("a", Some("a\n"))]);
    let left = same_time.commit_on(&[base], "left", &[("b", Some("b\n"))]);
    let right = same_time.commit_on(&[base], "right", &[("c", Some("c\n"))]);
    let merge = same_time.commit_on(&[left, right], "merge", &[]);
    same_time.branch("main", merge);
    assert_eq!(
        walk(&same_time, "HEAD", WalkOptions::default()),
        ["merge", "left", "right", "base"]
    );
}

#[test]
fn excluded_revisions_hide_their_ancestors() {
    let fixture = merged();
    assert!(walk(&fixture, "main..topic", WalkOptions::default()).is_empty());
    assert_eq!(
        walk(&fixture, "topic..main", WalkOptions::default()),
        ["merge", "main other"]
    );
    assert_eq!(
        walk(&fixture, "topic...main", WalkOptions::default()),
        ["merge", "main other"]
    );
    assert_eq!(walk(&fixture, "main^!", WalkOptions::default()), ["merge"]);
}

#[test]
fn paths_hide_commits_that_do_not_change_them() {
    let fixture = merged();
    assert_eq!(walk(&fixture, "HEAD", paths(&["f"])), ["topic f", "base"]);
    assert_eq!(
        walk(&fixture, "HEAD", paths(&["other"])),
        ["main other", "base"]
    );
    assert_eq!(
        walk(&fixture, "HEAD", paths(&["missing"])),
        Vec::<String>::new()
    );
    assert_eq!(
        walk(&fixture, "topic..main", paths(&["other"])),
        ["main other"]
    );
}

#[test]
fn merge_that_differs_from_every_parent_is_shown() {
    let mut fixture = merged();
    let head = fixture.head();
    let topic = fixture.resolve("topic");
    let main = fixture.resolve("HEAD~1");
    let evil = fixture.commit_on(&[main, topic], "evil merge", &[("f", Some("resolved\n"))]);
    fixture.branch("main", evil);
    assert_ne!(head, evil);
    assert_eq!(
        walk(&fixture, "HEAD", paths(&["f"])),
        ["evil merge", "topic f", "base"]
    );
}

#[test]
fn shallow_commits_end_the_history() {
    let mut fixture = Fixture::new();
    fixture.commit("first", &[("a", Some("a\n"))]);
    let second = fixture.commit("second", &[("a", Some("b\n"))]);
    fixture.commit("third", &[("a", Some("c\n"))]);
    fixture.write_file(".git/shallow", &format!("{second}\n"));
    assert_eq!(
        walk(&fixture, "HEAD", WalkOptions::default()),
        ["third", "second"]
    );
}

#[test]
fn since_stops_and_until_hides() {
    let fixture = merged();
    let topic = fixture.resolve("topic");
    let main_other = fixture.resolve("HEAD~1");
    let since = WalkOptions {
        since: Some(fixture.time_of(topic)),
        ..WalkOptions::default()
    };
    assert_eq!(
        walk(&fixture, "HEAD", since.clone()),
        ["merge", "main other", "topic f"]
    );
    assert_eq!(
        walk(&fixture, "topic..HEAD", since),
        ["merge", "main other"]
    );
    let until = WalkOptions {
        until: Some(fixture.time_of(main_other) - 1),
        ..WalkOptions::default()
    };
    assert_eq!(walk(&fixture, "HEAD", until.clone()), ["topic f", "base"]);
    assert_eq!(walk(&fixture, "HEAD ^topic", until), Vec::<String>::new());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
