// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-trash/src/commands/tests/changes.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (changes).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::error::ErrorCode;
use nurt_contracts::record::Change;
use nurt_contracts::value::Value;

use super::super::testing::{Env, call, read};
use super::*;

fn changes_of(records: &[Record]) -> Vec<Change> {
    records
        .iter()
        .map(|record| Change::try_from(record.clone()).unwrap())
        .collect()
}

fn by_path<'a>(changes: &'a [Change], env_path: &str) -> &'a Change {
    changes
        .iter()
        .find(|change| change.path.as_str().ends_with(env_path))
        .unwrap_or_else(|| panic!("no change of {env_path}: {changes:?}"))
}

#[test]
fn lists_the_net_change_of_every_file_once_ordered_by_path() {
    let env = Env::new();
    let b = env.seed("b.txt", b"one\ntwo\n");
    let a = env.seed("a.txt", b"x\n");
    env.write(&b, b"one\nTWO\nthree\n");
    env.write(&b, b"one\n2\nthree\n");
    env.write(&a, b"y\n");
    let ctx = env.ctx(NAME);
    let listed = read(&Changes, &call(NAME, &[]), &ctx).unwrap();
    let changes = changes_of(&listed);
    let paths: Vec<&str> = changes.iter().map(|change| change.path.as_str()).collect();
    let expected = ["/home/user/docs/a.txt", "/home/user/docs/b.txt"].map(nurt_testkit::paths::abs);
    assert_eq!(paths, expected, "{changes:?}");
    let b_change = by_path(&changes, "b.txt");
    assert_eq!(b_change.action, ChangeAction::Modify);
    assert_eq!(b_change.operations, Some(2));
    assert_eq!((b_change.added, b_change.removed), (Some(2), Some(1)));
    assert_eq!(b_change.size_before, Some(Size::from_bytes(8)));
    assert!(b_change.diff.is_none());
    assert!(b_change.flags.is_none());
}

#[test]
fn the_stream_starts_with_the_counters_of_the_result() {
    let env = Env::new();
    let a = env.seed("a.txt", b"x\n");
    env.write(&a, b"y\n");
    let ctx = env.ctx(NAME);
    let args = call(NAME, &[]);
    let output = ReadStage::execute(
        &Changes,
        &args,
        nurt_contracts::stage::StageInput::none(),
        &ctx,
    )
    .unwrap();
    let header = Effect::try_from(output.header.unwrap()).unwrap();
    let summary = header.summary.unwrap();
    assert_eq!(summary.get("operations"), Some(&1));
    assert_eq!(summary.get("files"), Some(&1));
    assert_eq!(summary.get("modified"), Some(&1));
    assert_eq!(summary.get("expired_operations"), Some(&0));
}

#[test]
fn diff_gives_one_difference_per_file_from_the_first_content() {
    let env = Env::new();
    let a = env.seed("a.txt", b"one\ntwo\nthree\n");
    env.write(&a, b"one\nTWO\nthree\n");
    env.write(&a, b"one\n2\nthree\n");
    let ctx = env.ctx(NAME);
    let args = call(NAME, &[("diff", Value::Bool(true))]);
    let changes = changes_of(&read(&Changes, &args, &ctx).unwrap());
    let hunks = changes[0].diff.as_ref().unwrap();
    assert_eq!(hunks.len(), 1);
    assert_eq!(hunks[0].lines, [" one", "-two", "+2", " three"]);
}

#[test]
fn a_file_changed_and_changed_back_is_not_listed() {
    let env = Env::new();
    let a = env.seed("a.txt", b"x\n");
    env.write(&a, b"y\n");
    env.write(&a, b"x\n");
    let ctx = env.ctx(NAME);
    let listed = read(&Changes, &call(NAME, &[]), &ctx).unwrap();
    assert!(listed.is_empty(), "{listed:?}");
}

#[test]
fn a_change_after_the_last_operation_is_marked_as_outside() {
    let env = Env::new();
    let a = env.seed("a.txt", b"x\n");
    env.write(&a, b"y\n");
    env.change_outside(&a, b"z\n");
    let ctx = env.ctx(NAME);
    let changes = changes_of(&read(&Changes, &call(NAME, &[]), &ctx).unwrap());
    assert_eq!(
        changes[0].flags.as_deref(),
        Some([FLAG_EXTERNAL.to_owned()].as_slice())
    );
    assert_eq!(changes[0].added, Some(1));
}

#[test]
fn other_sessions_and_earlier_operations_are_left_out() {
    let env = Env::new();
    let a = env.seed("a.txt", b"x\n");
    let b = env.seed("b.txt", b"x\n");
    env.write(&a, b"y\n");
    env.write_in(Some("s2"), &b, b"y\n");
    let c = env.seed("c.txt", b"x\n");
    env.write(&c, b"y\n");
    let ctx = env.ctx(NAME);
    let all = changes_of(&read(&Changes, &call(NAME, &[]), &ctx).unwrap());
    assert_eq!(all.len(), 2);
    let since = call(NAME, &[("since", Value::Int(2))]);
    let later = changes_of(&read(&Changes, &since, &ctx).unwrap());
    assert_eq!(later.len(), 1);
    assert!(later[0].path.as_str().ends_with("c.txt"));
    let other = call(NAME, &[("agent", Value::Text("s2".to_owned()))]);
    let theirs = changes_of(&read(&Changes, &other, &ctx).unwrap());
    assert_eq!(theirs.len(), 1);
    assert!(theirs[0].path.as_str().ends_with("b.txt"));
}

#[test]
fn path_and_glob_narrow_the_files_and_a_mark_names_the_start() {
    let env = Env::new();
    let a = env.seed("a.txt", b"x\n");
    let b = env.seed("b.md", b"x\n");
    env.write(&a, b"y\n");
    let ctx = env.ctx(NAME);
    env.mark("s1", "task");
    env.write(&b, b"y\n");
    let glob = call(NAME, &[("glob", Value::Text("*.md".to_owned()))]);
    let found = changes_of(&read(&Changes, &glob, &ctx).unwrap());
    assert_eq!(found.len(), 1);
    let since = call(NAME, &[("since", Value::Text("task".to_owned()))]);
    let found = changes_of(&read(&Changes, &since, &ctx).unwrap());
    assert_eq!(found.len(), 1);
    assert!(found[0].path.as_str().ends_with("b.md"));
    let path = call(NAME, &[("path", Value::Path(a.to_language_string()))]);
    let found = changes_of(&read(&Changes, &path, &ctx).unwrap());
    assert_eq!(found.len(), 1);
    let unknown = call(NAME, &[("since", Value::Text("missing".to_owned()))]);
    assert_eq!(
        read(&Changes, &unknown, &ctx).unwrap_err().code,
        ErrorCode::NotFound
    );
}

/// `since` takes a time as well: the operations committed after it.
#[test]
fn a_time_names_the_start_as_well() {
    let env = Env::new();
    let a = env.seed("a.txt", b"x\n");
    env.write(&a, b"y\n");
    let ctx = env.ctx(NAME);
    let at = |nanos: i64| {
        call(
            NAME,
            &[(
                "since",
                Value::Instant(nurt_contracts::value::Instant::from_unix_nanos(nanos)),
            )],
        )
    };
    // A time before every operation keeps all of them, a time after every
    // operation keeps none.
    let early = changes_of(&read(&Changes, &at(0), &ctx).unwrap());
    assert_eq!(early.len(), 1);
    let late = read(&Changes, &at(i64::MAX), &ctx).unwrap();
    assert!(late.is_empty(), "{late:?}");
}

#[test]
fn created_deleted_and_moved_files_are_listed_with_their_counts() {
    let env = Env::new();
    let gone = env.seed("gone.txt", b"1\n2\n");
    let moved = env.seed("moved.txt", b"m\n");
    let created = env.path_of("new.txt");
    env.create(&created, b"a\nb\nc\n");
    env.remove(&gone);
    let target = env.path_of("renamed.txt");
    env.rename(&moved, &target);
    let ctx = env.ctx(NAME);
    let changes = changes_of(&read(&Changes, &call(NAME, &[]), &ctx).unwrap());
    let new = by_path(&changes, "new.txt");
    assert_eq!(new.action, ChangeAction::Create);
    assert_eq!((new.added, new.removed), (Some(3), Some(0)));
    let old = by_path(&changes, "gone.txt");
    assert_eq!(old.action, ChangeAction::Delete);
    assert_eq!((old.added, old.removed), (Some(0), Some(2)));
    let renamed = by_path(&changes, "renamed.txt");
    assert_eq!(renamed.action, ChangeAction::Rename);
    assert!(
        renamed
            .from
            .as_ref()
            .unwrap()
            .as_str()
            .ends_with("moved.txt")
    );
    assert_eq!((renamed.added, renamed.removed), (Some(0), Some(0)));
    assert_eq!(changes.len(), 3, "{changes:?}");
}

#[test]
fn binary_content_has_no_line_counts() {
    let env = Env::new();
    let a = env.seed("a.bin", &[0, 1, 2]);
    env.write(&a, &[0, 1, 3]);
    let ctx = env.ctx(NAME);
    let changes = changes_of(&read(&Changes, &call(NAME, &[]), &ctx).unwrap());
    assert_eq!(changes[0].added, None);
    assert_eq!(
        changes[0].flags.as_deref(),
        Some([FLAG_BINARY.to_owned()].as_slice())
    );
}

#[test]
fn a_call_without_a_session_needs_agent() {
    let env = Env::new();
    let ctx = env.ctx_with(NAME, |options| options.session = None);
    let error = read(&Changes, &call(NAME, &[]), &ctx).unwrap_err();
    assert_eq!(error.code, ErrorCode::MissingParam);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
