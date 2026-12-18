// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::resolve::tests
// Responsibility:   Tests of `git.resolve` on repositories in temporary directories, with a recording log that can undo each resolution.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `git.resolve` on repositories in temporary directories, with a
//! recording log that can undo each resolution.

use std::collections::BTreeMap;
use std::path::Path;

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::record::{GitConflictKind, GitEffect, GitInProgress};
use nurt_contracts::stage::{
    ArgValue, BoundArgs, EffectStage, ReadStage, StageData, StageInput, StageOutput,
};
use nurt_contracts::value::{Fields, Record, Value};

use super::markers::{self, Choice, MarkerError, Side};
use super::*;
use crate::diff::fixture::Fixture;
use crate::testutil::{RecordingLog, test_ctx};

const BASE: &str = "top\nbase one\nmiddle\nbase two\nbottom\n";

const TWO_HUNKS: &str = "top\n<<<<<<< HEAD\nours one\n=======\ntheirs one\n>>>>>>> topic\nmiddle\n<<<<<<< HEAD\nours two\n=======\ntheirs two\n>>>>>>> topic\nbottom\n";

const DIFF3: &str = "top\n<<<<<<< HEAD\nours one\n||||||| base\nbase one\n=======\ntheirs one\n>>>>>>> topic\nbottom\n";

fn conflict(fixture: &Fixture, path: &str, stages: [Option<&[u8]>; 3]) {
    let repo = fixture.repo();
    let mut index = repo.open_index().unwrap();
    index.remove_entries(|_, entry_path, _| entry_path == path);
    for (number, content) in [1u32, 2, 3].into_iter().zip(stages) {
        if let Some(content) = content {
            let blob = repo.write_blob(content).unwrap().detach();
            index.dangerously_push_entry(
                gix::index::entry::Stat::default(),
                blob,
                gix::index::entry::Flags::from_bits_retain(number << 12),
                gix::index::entry::Mode::FILE,
                path.into(),
            );
        }
    }
    index.sort_entries();
    fixture.save_index(&mut index);
}

/// A repository with `f.txt` in conflict: stages hold the sides, the
/// working tree file holds `worktree`.
fn conflicted(worktree: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.commit(&[("f.txt", BASE), ("other.txt", "other\n")]);
    conflict(
        &fixture,
        "f.txt",
        [
            Some(BASE.as_bytes()),
            Some(b"top\nours one\nmiddle\nours two\nbottom\n"),
            Some(b"top\ntheirs one\nmiddle\ntheirs two\nbottom\n"),
        ],
    );
    fixture.write("f.txt", worktree);
    fixture
}

fn args(root: &Path, pairs: &[(&str, Value)]) -> BoundArgs {
    let mut args = BoundArgs::new(COMMAND).with(
        "repo",
        ArgValue::Value(Value::Path(root.to_string_lossy().into_owned())),
        false,
    );
    for (name, value) in pairs {
        args.insert(*name, ArgValue::Value(value.clone()), false);
    }
    args
}

fn action(name: &str) -> (&'static str, Value) {
    ("action", Value::Enum(name.to_owned()))
}

fn text(name: &'static str, value: &str) -> (&'static str, Value) {
    (name, Value::Text(value.to_owned()))
}

fn take(side: &str) -> (&'static str, Value) {
    ("take", Value::Enum(side.to_owned()))
}

fn hunks(choices: &[(&str, &str)]) -> (&'static str, Value) {
    let mut fields = Fields::default();
    for (number, side) in choices {
        fields.insert((*number).to_owned(), Value::Enum((*side).to_owned()));
    }
    ("hunks", Value::Map(fields))
}

fn records(output: StageOutput<'_>) -> Vec<Record> {
    match output.data {
        StageData::Records(stream) => stream.map(|record| record.unwrap()).collect(),
        other => panic!("expected records, got {other:?}"),
    }
}

fn resolve(
    fixture: &Fixture,
    log: &RecordingLog,
    pairs: &[(&str, Value)],
) -> Result<GitEffect, Error> {
    let ctx = test_ctx();
    let mut all = vec![action("resolve")];
    all.extend(pairs.iter().cloned());
    let bound = args(fixture.root(), &all);
    let effect = GitResolveCommand.plan(&bound, StageInput::none(), &ctx)?;
    let mut tx = log.begin();
    let outcome = GitResolveCommand.apply(&bound, effect, tx.as_mut(), &ctx)?;
    tx.commit()?;
    Ok(GitEffect::try_from(records(outcome.output).remove(0)).unwrap())
}

fn listed(fixture: &Fixture, pairs: &[(&str, Value)]) -> Vec<GitConflict> {
    let ctx = test_ctx();
    let mut all = vec![action("list")];
    all.extend(pairs.iter().cloned());
    let bound = args(fixture.root(), &all);
    let output = GitResolveCommand
        .execute(&bound, StageInput::none(), &ctx)
        .unwrap();
    records(output)
        .into_iter()
        .map(|record| GitConflict::try_from(record).unwrap())
        .collect()
}

fn repo(fixture: &Fixture) -> GitRepo {
    GitRepo::open(fixture.root(), &test_ctx()).unwrap()
}

fn stage_count(fixture: &Fixture) -> usize {
    let index = repo(fixture).read_index().unwrap();
    unmerged(&index.state).len()
}

fn read(fixture: &Fixture, path: &str) -> String {
    std::fs::read_to_string(fixture.root().join(path)).unwrap()
}

fn error_problem(error: &Error) -> Option<&str> {
    error.problem.as_deref()
}

#[test]
fn list_gives_each_hunk_with_its_lines_and_sides() {
    let fixture = conflicted(TWO_HUNKS);
    let found = listed(&fixture, &[]);
    assert_eq!(found.len(), 1);
    let file = &found[0];
    assert_eq!(file.path, "f.txt");
    assert_eq!(file.kind, GitConflictKind::BothModified);
    assert!(file.markers);
    let hunks = file.hunks.clone().unwrap();
    assert_eq!(hunks.len(), 2);
    assert_eq!((hunks[0].number, hunks[0].start, hunks[0].end), (1, 2, 6));
    assert_eq!(hunks[0].ours, "ours one\n");
    assert_eq!(hunks[0].theirs, "theirs one\n");
    assert_eq!(hunks[0].base, None);
    assert_eq!((hunks[1].number, hunks[1].start, hunks[1].end), (2, 8, 12));
    assert_eq!(hunks[1].theirs, "theirs two\n");
}

#[test]
fn list_gives_the_base_of_a_diff3_hunk_and_can_name_one_path() {
    let fixture = conflicted(DIFF3);
    let found = listed(&fixture, &[text("path", "f.txt")]);
    let hunks = found[0].hunks.clone().unwrap();
    assert_eq!(hunks[0].base.as_deref(), Some("base one\n"));
    let missing = listed(&fixture, &[text("path", "other.txt")]);
    assert!(missing.is_empty());
}

#[test]
fn list_marks_binary_content_and_deleted_sides() {
    let fixture = Fixture::new();
    fixture.commit(&[("a.bin", "x"), ("gone.txt", "g\n")]);
    conflict(&fixture, "a.bin", [Some(b"x"), Some(b"\0o"), Some(b"\0t")]);
    conflict(
        &fixture,
        "gone.txt",
        [Some(b"g\n"), Some(b"g ours\n"), None],
    );
    fixture.write_bytes("a.bin", b"\0o");
    let found = listed(&fixture, &[]);
    let kinds: Vec<(String, GitConflictKind, bool)> = found
        .iter()
        .map(|file| (file.path.clone(), file.kind, file.hunks.is_some()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("a.bin".to_owned(), GitConflictKind::Binary, false),
            ("gone.txt".to_owned(), GitConflictKind::DeletedByThem, false),
        ]
    );
}

#[test]
fn hunks_chosen_by_side_resolve_the_file_and_stage_it() {
    let fixture = conflicted(TWO_HUNKS);
    let log = RecordingLog::new();
    let effect = resolve(
        &fixture,
        &log,
        &[
            text("path", "f.txt"),
            hunks(&[("1", "ours"), ("2", "theirs")]),
        ],
    )
    .unwrap();
    assert_eq!(
        read(&fixture, "f.txt"),
        "top\nours one\nmiddle\ntheirs two\nbottom\n"
    );
    assert_eq!(stage_count(&fixture), 0);
    assert_eq!(effect.conflicts_left, Some(0));
    assert_eq!(effect.conflicts.as_deref().map(<[_]>::len), Some(0));
    let index = repo(&fixture).read_index().unwrap();
    let staged = index
        .state
        .entry_by_path_and_stage(
            bstr::BStr::new("f.txt"),
            gix::index::entry::Stage::Unconflicted,
        )
        .unwrap();
    let opened = repo(&fixture);
    let blob = opened.gix().find_object(staged.id).unwrap();
    assert_eq!(
        blob.data.as_slice(),
        b"top\nours one\nmiddle\ntheirs two\nbottom\n"
    );
}

/// Covers the case: the change of a resolved file counts the hunks replaced
/// as replacements and gives no counts of lines.
#[test]
fn the_change_of_a_resolved_file_counts_its_hunks_as_replacements() {
    let fixture = conflicted(TWO_HUNKS);
    let ctx = test_ctx();
    let bound = args(
        fixture.root(),
        &[
            action("resolve"),
            text("path", "f.txt"),
            hunks(&[("1", "ours"), ("2", "theirs")]),
        ],
    );
    let effect = GitResolveCommand
        .plan(&bound, StageInput::none(), &ctx)
        .unwrap();
    let file = &effect.changes[0];
    assert_eq!(file.replacements, Some(2));
    assert_eq!((file.added, file.removed), (None, None));
}

#[test]
fn the_report_gives_the_next_step_of_the_operation_in_progress() {
    let fixture = conflicted(TWO_HUNKS);
    let head = repo(&fixture).head_id().unwrap().unwrap();
    std::fs::write(
        fixture.root().join(".git").join("MERGE_HEAD"),
        format!("{head}\n"),
    )
    .unwrap();
    let log = RecordingLog::new();
    let effect = resolve(&fixture, &log, &[text("path", "f.txt"), take("theirs")]).unwrap();
    assert_eq!(effect.in_progress, Some(GitInProgress::Merge));
    let next = effect.next_step.unwrap();
    assert!(next.starts_with("git.merge "), "{next}");
    assert!(next.ends_with("action: continue"), "{next}");
    std::fs::remove_file(fixture.root().join(".git").join("MERGE_HEAD")).unwrap();
    std::fs::create_dir(fixture.root().join(".git").join("rebase-merge")).unwrap();
    assert!(next_step(&repo(&fixture), 0).starts_with("git.rebase "));
    assert!(next_step(&repo(&fixture), 2).ends_with("action: list"));
}

#[test]
fn one_hunk_leaves_the_other_marked_and_the_file_unmerged() {
    let fixture = conflicted(TWO_HUNKS);
    let log = RecordingLog::new();
    let effect = resolve(
        &fixture,
        &log,
        &[text("path", "f.txt"), hunks(&[("1", "ours")])],
    )
    .unwrap();
    assert_eq!(
        read(&fixture, "f.txt"),
        "top\nours one\nmiddle\n<<<<<<< HEAD\nours two\n=======\ntheirs two\n>>>>>>> topic\nbottom\n"
    );
    assert_eq!(stage_count(&fixture), 1);
    assert_eq!(effect.conflicts_left, Some(1));
    assert!(effect.next_step.unwrap().ends_with("action: list"));
    let again = listed(&fixture, &[]);
    assert_eq!(again[0].hunks.clone().unwrap()[0].number, 1);
    assert_eq!(again[0].hunks.clone().unwrap()[0].start, 4);
}

#[test]
fn take_applies_a_side_to_every_hunk_and_hunks_override_it() {
    let fixture = conflicted(TWO_HUNKS);
    let log = RecordingLog::new();
    resolve(
        &fixture,
        &log,
        &[
            text("path", "f.txt"),
            take("theirs"),
            hunks(&[("2", "both")]),
        ],
    )
    .unwrap();
    assert_eq!(
        read(&fixture, "f.txt"),
        "top\ntheirs one\nmiddle\nours two\ntheirs two\nbottom\n"
    );
    assert_eq!(stage_count(&fixture), 0);
}

#[test]
fn content_replaces_one_hunk() {
    let fixture = conflicted(TWO_HUNKS);
    let log = RecordingLog::new();
    resolve(
        &fixture,
        &log,
        &[
            text("path", "f.txt"),
            hunks(&[("2", "ours")]),
            ("hunk", Value::Int(1)),
            text("content", "merged one"),
        ],
    )
    .unwrap();
    assert_eq!(
        read(&fixture, "f.txt"),
        "top\nmerged one\nmiddle\nours two\nbottom\n"
    );
    assert_eq!(stage_count(&fixture), 0);
}

#[test]
fn base_is_chosen_where_the_markers_carry_it() {
    let fixture = conflicted(DIFF3);
    let log = RecordingLog::new();
    resolve(&fixture, &log, &[text("path", "f.txt"), take("base")]).unwrap();
    assert_eq!(read(&fixture, "f.txt"), "top\nbase one\nbottom\n");
    let plain = conflicted(TWO_HUNKS);
    let error = resolve(&plain, &log, &[text("path", "f.txt"), take("base")]).unwrap_err();
    assert_eq!(error_problem(&error), Some("base_unavailable"));
    assert_eq!(read(&plain, "f.txt"), TWO_HUNKS);
}

#[test]
fn undo_restores_the_markers_and_the_conflict_stages() {
    let fixture = conflicted(TWO_HUNKS);
    let log = RecordingLog::new();
    resolve(
        &fixture,
        &log,
        &[
            text("path", "f.txt"),
            hunks(&[("1", "ours"), ("2", "theirs")]),
        ],
    )
    .unwrap();
    assert_eq!(stage_count(&fixture), 0);
    log.undo_last();
    assert_eq!(read(&fixture, "f.txt"), TWO_HUNKS);
    assert_eq!(stage_count(&fixture), 1);
    let stages: Vec<_> = repo(&fixture)
        .read_index()
        .unwrap()
        .state
        .entries()
        .iter()
        .filter(|entry| entry.stage() != gix::index::entry::Stage::Unconflicted)
        .map(|entry| entry.stage())
        .collect();
    assert_eq!(stages.len(), 3);
}

#[test]
fn a_binary_file_takes_the_blob_of_a_side() {
    let fixture = Fixture::new();
    fixture.commit(&[("a.bin", "x")]);
    conflict(
        &fixture,
        "a.bin",
        [Some(b"x"), Some(b"\0ours"), Some(b"\0theirs")],
    );
    fixture.write_bytes("a.bin", b"\0ours");
    let log = RecordingLog::new();
    resolve(&fixture, &log, &[text("path", "a.bin"), take("theirs")]).unwrap();
    assert_eq!(
        std::fs::read(fixture.root().join("a.bin")).unwrap(),
        b"\0theirs"
    );
    assert_eq!(stage_count(&fixture), 0);
    log.undo_last();
    assert_eq!(
        std::fs::read(fixture.root().join("a.bin")).unwrap(),
        b"\0ours"
    );
    assert_eq!(stage_count(&fixture), 1);
}

#[test]
fn a_deletion_on_the_chosen_side_removes_the_file() {
    let fixture = Fixture::new();
    fixture.commit(&[("gone.txt", "g\n")]);
    conflict(
        &fixture,
        "gone.txt",
        [Some(b"g\n"), Some(b"g ours\n"), None],
    );
    fixture.write("gone.txt", "g ours\n");
    let log = RecordingLog::new();
    let effect = resolve(&fixture, &log, &[text("path", "gone.txt"), take("theirs")]).unwrap();
    assert!(!fixture.root().join("gone.txt").exists());
    assert_eq!(effect.conflicts_left, Some(0));
    log.undo_last();
    assert_eq!(read(&fixture, "gone.txt"), "g ours\n");
    assert_eq!(stage_count(&fixture), 1);
    resolve(&fixture, &log, &[text("path", "gone.txt"), take("ours")]).unwrap();
    assert_eq!(read(&fixture, "gone.txt"), "g ours\n");
    assert_eq!(stage_count(&fixture), 0);
}

#[test]
fn unsupported_and_invalid_requests_fail_with_a_next_step() {
    let fixture = conflicted(TWO_HUNKS);
    let log = RecordingLog::new();
    let cases: [(&[(&str, Value)], &str); 5] = [
        (&[], "missing"),
        (&[text("path", "other.txt"), take("ours")], "not_conflicted"),
        (&[text("path", "f.txt")], "nothing_selected"),
        (
            &[text("path", "f.txt"), hunks(&[("3", "ours")])],
            "unknown_hunk",
        ),
        (&[text("path", "../f.txt"), take("ours")], "invalid_path"),
    ];
    for (pairs, problem) in cases {
        let error = resolve(&fixture, &log, pairs).unwrap_err();
        if problem == "missing" {
            assert_eq!(error.code, ErrorCode::MissingParam);
            continue;
        }
        assert_eq!(error_problem(&error), Some(problem), "{error:?}");
        if problem != "invalid_path" {
            assert!(!error.next_steps.is_empty(), "{problem}");
        }
    }
    assert_eq!(read(&fixture, "f.txt"), TWO_HUNKS);
    let binary = Fixture::new();
    binary.commit(&[("a.bin", "x")]);
    conflict(&binary, "a.bin", [Some(b"x"), Some(b"\0o"), Some(b"\0t")]);
    binary.write_bytes("a.bin", b"\0o");
    let error = resolve(&binary, &log, &[text("path", "a.bin"), take("both")]).unwrap_err();
    assert_eq!(error_problem(&error), Some("both_unsupported"));
    let error = resolve(
        &binary,
        &log,
        &[text("path", "a.bin"), hunks(&[("1", "ours")])],
    )
    .unwrap_err();
    assert_eq!(error_problem(&error), Some("no_hunks"));
}

#[test]
fn several_paths_are_resolved_in_one_operation_with_take() {
    let fixture = conflicted(TWO_HUNKS);
    conflict(
        &fixture,
        "other.txt",
        [Some(b"other\n"), Some(b"o ours\n"), Some(b"o theirs\n")],
    );
    fixture.write(
        "other.txt",
        "<<<<<<< HEAD\no ours\n=======\no theirs\n>>>>>>> topic\n",
    );
    let log = RecordingLog::new();
    let paths = || {
        (
            "path",
            Value::List(vec![
                Value::Text("f.txt".to_owned()),
                Value::Text("other.txt".to_owned()),
            ]),
        )
    };
    let error = resolve(&fixture, &log, &[paths(), hunks(&[("1", "ours")])]).unwrap_err();
    assert_eq!(error_problem(&error), Some("one_path_only"), "{error:?}");
    assert_eq!(read(&fixture, "f.txt"), TWO_HUNKS);

    let effect = resolve(&fixture, &log, &[paths(), take("ours")]).unwrap();
    assert_eq!(
        read(&fixture, "f.txt"),
        "top\nours one\nmiddle\nours two\nbottom\n"
    );
    assert_eq!(read(&fixture, "other.txt"), "o ours\n");
    assert_eq!(stage_count(&fixture), 0);
    assert_eq!(effect.conflicts_left, Some(0));
}

#[test]
fn the_hints_name_the_files_by_absolute_paths() {
    let binary = Fixture::new();
    binary.commit(&[("a.bin", "x")]);
    conflict(&binary, "a.bin", [Some(b"x"), Some(b"\0o"), Some(b"\0t")]);
    binary.write_bytes("a.bin", b"\0o");
    let log = RecordingLog::new();
    let error = resolve(&binary, &log, &[text("path", "a.bin")]).unwrap_err();
    let absolute = format!(
        "\"{}/a.bin\"",
        binary.root().to_string_lossy().replace('\\', "/")
    );
    assert!(
        error
            .next_steps
            .iter()
            .any(|step| step.contains(&format!("action: add paths: [{absolute}]"))),
        "{:?}",
        error.next_steps
    );
    assert!(
        error
            .next_steps
            .iter()
            .any(|step| step.contains(&format!("action: resolve path: {absolute}"))),
        "{:?}",
        error.next_steps
    );
}

#[test]
fn malformed_markers_are_reported_with_the_line() {
    let fixture = conflicted("top\n<<<<<<< HEAD\nours\n=======\ntheirs\n");
    let log = RecordingLog::new();
    let error = resolve(&fixture, &log, &[text("path", "f.txt"), take("ours")]).unwrap_err();
    assert_eq!(error_problem(&error), Some("malformed_markers"));
    assert!(error.message.contains("line 2"), "{}", error.message);
}

#[test]
fn markers_parse_hunks_with_crlf_lines_and_longer_markers() {
    let data = b"a\r\n<<<<<<<< ours\r\nx\r\n========\r\ny\r\n>>>>>>>> theirs\r\nz\r\n";
    let conflicts = markers::parse(data).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].ours, b"x\r\n");
    assert_eq!(conflicts[0].theirs, b"y\r\n");
    let mut choices = BTreeMap::new();
    choices.insert(1, Choice::Content(b"w".to_vec()));
    let merged = markers::apply(data, &conflicts, &choices).unwrap();
    assert_eq!(merged, b"a\r\nw\r\nz\r\n");
}

#[test]
fn marker_lines_of_another_length_and_plain_rules_are_content() {
    let data =
        b"title\n=======\n<<<<<<< HEAD\na\n<<<<<<<<<< not a marker\n=======\nb\n>>>>>>> topic\n";
    let conflicts = markers::parse(data).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].ours, b"a\n<<<<<<<<<< not a marker\n");
    assert_eq!(markers::parse(b"plain\n").unwrap(), []);
}

#[test]
fn markers_report_nested_and_open_hunks_and_unknown_choices() {
    let nested = b"<<<<<<< a\n<<<<<<< b\n=======\n>>>>>>> c\n";
    assert_eq!(markers::parse(nested), Err(MarkerError::Nested(2)));
    assert_eq!(
        markers::parse(b"x\n<<<<<<< a\ny\n"),
        Err(MarkerError::Unterminated(2))
    );
    let data = b"<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n";
    let conflicts = markers::parse(data).unwrap();
    let mut choices = BTreeMap::new();
    choices.insert(2, Choice::Side(Side::Ours));
    assert_eq!(
        markers::apply(data, &conflicts, &choices),
        Err(MarkerError::UnknownHunk(2))
    );
    assert_eq!(Side::named("both"), Some(Side::Both));
    assert_eq!(Side::named("mine"), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
