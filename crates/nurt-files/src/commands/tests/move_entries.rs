// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/commands/tests/move_entries.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (move_entries).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::fs::{Follow, FsWrite, ScopePurpose, TxScope};
use nurt_contracts::log::OpId;
use nurt_contracts::record::ChangeAction;
use nurt_contracts::value::Value;
use nurt_testkit::ctx::TestContext;
use nurt_testkit::vfs::VolumeConfig;

use super::super::conflict::testing::{
    abs, assert_logged, assert_untouched, choice_arg, dir, entry, file, path_arg, paths_arg, run,
};
use super::super::conflict::{INTO, ON_CONFLICT};
use super::*;

fn args(from: &[&AbsPath]) -> BoundArgs {
    BoundArgs::new(COMMAND).with(FROM, paths_arg(from), false)
}

fn to(args: BoundArgs, path: &AbsPath) -> BoundArgs {
    args.with(TO, path_arg(path), false)
}

/// Adds `on_conflict: overwrite`, which a test needs to replace an existing target.
fn overwriting(args: BoundArgs) -> BoundArgs {
    args.with(ON_CONFLICT, choice_arg("overwrite"), false)
}

#[test]
fn a_plan_that_changes_a_directory_that_cannot_be_written_fails_with_permission() {
    let test = TestContext::new();
    let locked = file(&test, "/locked/a.txt", b"abc");
    let open = file(&test, "/open/b.txt", b"abc");
    test.fs().set_mode(&abs("/locked"), 0o555).unwrap();
    let ctx = test.ctx();
    let from_locked = to(args(&[&locked]), &abs("/open/c.txt"));
    let error = Move
        .plan(&from_locked, StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Permission);
    assert_eq!(error.problem.as_deref(), Some("parent_not_writable"));
    let into_locked = to(args(&[&open]), &abs("/locked/c.txt"));
    let error = Move
        .plan(&into_locked, StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(error.problem.as_deref(), Some("parent_not_writable"));
    assert!(test.fs().exists(&locked));
    let free = to(args(&[&open]), &abs("/open/d.txt"));
    Move.plan(&free, StageInput::none(), &ctx).unwrap();
}

#[test]
fn moves_a_file_through_one_rename() {
    let test = TestContext::new();
    let source = file(&test, "/data/a.txt", b"alpha");
    let target = abs("/data/b.txt");
    let run = run(&Move, &test, &to(args(&[&source]), &target), None).unwrap();
    assert!(!test.fs().exists(&source));
    assert_eq!(test.fs().read_file(&target).unwrap(), b"alpha");
    assert_eq!(run.changes[0].action, ChangeAction::Rename);
    assert_eq!(run.changes[0].path.as_str(), target.to_language_string());
    assert_eq!(
        run.changes[0]
            .from
            .as_ref()
            .map(|from| from.as_str().to_owned()),
        Some(source.to_language_string())
    );
    assert_eq!(
        run.changes[0]
            .to
            .as_ref()
            .map(|path| path.as_str().to_owned()),
        Some(target.to_language_string())
    );
    assert!(run.codes().is_empty());
    assert_logged(&test);
}

#[test]
fn every_rename_change_gives_the_previous_path() {
    let test = TestContext::new();
    let first = file(&test, "/data/a.txt", b"a");
    let second = dir(&test, "/data/sub");
    file(&test, "/data/sub/inner.txt", b"i");
    let call = args(&[&first, &second]).with(INTO, path_arg(&abs("/out")), false);
    let run = run(&Move, &test, &call, None).unwrap();
    let renames: Vec<_> = run
        .changes
        .iter()
        .filter(|change| change.action == ChangeAction::Rename)
        .collect();
    assert_eq!(renames.len(), 2);
    for change in renames {
        let from = change
            .from
            .as_ref()
            .expect("a rename names the previous path");
        assert_ne!(from.as_str(), change.path.as_str());
        assert!(
            change
                .path
                .as_str()
                .starts_with(&nurt_testkit::paths::abs("/out"))
        );
    }
}

/// A system directory of the host of the tests.
const SYSTEM_DIR: &str = if cfg!(windows) { "/Windows" } else { "/etc" };

#[test]
fn a_link_to_a_protected_directory_is_not_moved() {
    let test = TestContext::new();
    dir(&test, SYSTEM_DIR);
    dir(&test, "/data/out");
    test.fs()
        .symlink(abs(SYSTEM_DIR).as_path(), &abs("/data/to-etc"))
        .unwrap();
    let moved = to(args(&[&abs("/data/to-etc")]), &abs("/data/out/moved"));
    let error = run(&Move, &test, &moved, None).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("system_path"));
    assert!(test.fs().exists(&abs(SYSTEM_DIR)));
}

#[test]
fn a_protected_directory_is_not_moved() {
    let test = TestContext::new();
    dir(&test, SYSTEM_DIR);
    dir(&test, "/data/out");
    let moved = to(args(&[&abs(SYSTEM_DIR)]), &abs("/data/out/etc"));
    let error = run(&Move, &test, &moved, None).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("system_path"));
    assert!(error.fix.is_empty());
    assert!(test.fs().exists(&abs(SYSTEM_DIR)));
    assert_untouched(&test);
}

#[test]
fn a_directory_tree_is_moved_as_one_rename() {
    let test = TestContext::new();
    let tree = dir(&test, "/data/tree");
    file(&test, "/data/tree/sub/a.txt", b"a");
    let target = abs("/data/moved");
    let run = run(&Move, &test, &to(args(&[&tree]), &target), None).unwrap();
    assert_eq!(run.changes.len(), 1);
    assert_eq!(
        test.fs().read_file(&abs("/data/moved/sub/a.txt")).unwrap(),
        b"a"
    );
    assert!(!test.fs().exists(&tree));
    assert_eq!(run.summary("moved"), Some(1));
    assert_logged(&test);
}

#[test]
fn to_an_existing_directory_moves_inside_it_and_is_notable() {
    let test = TestContext::new();
    let source = file(&test, "/data/a.txt", b"a");
    let target = dir(&test, "/out");
    let run = run(&Move, &test, &to(args(&[&source]), &target), None).unwrap();
    assert!(test.fs().exists(&abs("/out/a.txt")));
    assert_eq!(run.codes(), [Notable::ToIsDir]);
}

#[test]
fn empty_input_moves_nothing() {
    let test = TestContext::new();
    let call = to(BoundArgs::new(COMMAND), &abs("/data/b"));
    let run = run(&Move, &test, &call, Some(Vec::new())).unwrap();
    assert_eq!(run.codes(), [Notable::NothingMatched]);
    assert!(run.changes.is_empty());
}

#[test]
fn sources_with_the_same_name_cannot_share_a_destination() {
    let test = TestContext::new();
    let first = file(&test, "/a/x.txt", b"1");
    let second = file(&test, "/b/x.txt", b"2");
    let call = args(&[&first, &second]).with(INTO, path_arg(&abs("/out")), false);
    let error = run(&Move, &test, &call, None).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(error.problem.as_deref(), Some("duplicate_destination"));
    assert!(test.fs().exists(&first));
    assert_untouched(&test);
}

// The virtual file system needs a transaction scope to create a hard
// link; no log takes part in this test.
#[allow(clippy::disallowed_methods)]
#[test]
fn another_hard_link_of_the_source_is_not_a_destination() {
    let test = TestContext::new();
    let source = file(&test, "/data/a.txt", b"a");
    let link = abs("/data/b.txt");
    let scope = TxScope::new_for_log(OpId(1), ScopePurpose::Operation);
    test.fs().hard_link(&scope, &source, &link).unwrap();
    let error = run(&Move, &test, &to(args(&[&source]), &link), None).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert!(test.fs().exists(&source));
    assert_untouched(&test);
    let skipping = to(args(&[&source]), &link).with(ON_CONFLICT, choice_arg("skip"), false);
    let skipped = run(&Move, &test, &skipping, None).unwrap();
    assert_eq!(skipped.summary("skipped"), Some(1));
    assert_eq!(skipped.summary("moved"), Some(0));
    assert!(skipped.changes.is_empty());
    assert!(test.fs().exists(&source));
}

#[test]
fn a_source_named_twice_is_moved_once() {
    let test = TestContext::new();
    let source = file(&test, "/data/a.txt", b"a");
    let call = args(&[&source, &source]).with(INTO, path_arg(&abs("/out")), false);
    let moved = run(&Move, &test, &call, None).unwrap();
    let renames = moved
        .changes
        .iter()
        .filter(|change| change.action == ChangeAction::Rename)
        .count();
    assert_eq!(renames, 1);
    assert_eq!(moved.summary("moved"), Some(1));
    assert!(test.fs().exists(&abs("/out/a.txt")));
    assert_logged(&test);
}

#[test]
fn overwriting_an_existing_file_is_noted_with_the_replaced_size() {
    let test = TestContext::new();
    let source = file(&test, "/data/a.txt", b"new");
    let target = file(&test, "/data/b.txt", b"older");
    let call = overwriting(to(args(&[&source]), &target));
    let run = run(&Move, &test, &call, None).unwrap();
    assert_eq!(run.codes(), [Notable::OverwroteExisting]);
    let noted = run
        .notable
        .iter()
        .find(|entry| entry.code == Notable::OverwroteExisting)
        .unwrap();
    assert_eq!(noted.detail.as_deref(), Some("replaced 5 bytes"));
}

#[test]
fn conflict_matrix_for_files_directories_and_free_destinations() {
    let cases = [
        ("overwrite", "file", Ok(b"new".as_slice())),
        ("skip", "file", Ok(b"old".as_slice())),
        ("error", "file", Err(ErrorCode::Exists)),
        ("overwrite", "directory", Err(ErrorCode::Exists)),
        ("error", "none", Ok(b"new".as_slice())),
    ];
    for (value, occupant, expected) in cases {
        let test = TestContext::new();
        let source = file(&test, "/data/a.txt", b"new");
        let target = abs("/data/b.txt");
        match occupant {
            "file" => {
                test.fs().write_file(&target, b"old").unwrap();
            }
            "directory" => {
                test.fs()
                    .create_dir_all(&abs("/data/b.txt/a.txt/x"))
                    .unwrap();
            }
            _ => {}
        }
        let call = to(args(&[&source]), &target).with(ON_CONFLICT, choice_arg(value), false);
        match (run(&Move, &test, &call, None), expected) {
            (Ok(_), Ok(content)) => {
                assert_eq!(
                    test.fs().read_file(&target).unwrap(),
                    content,
                    "{value} {occupant}"
                );
                assert_eq!(test.fs().exists(&source), value == "skip");
            }
            (Err(error), Err(code)) => {
                assert_eq!(error.code(), code, "{value} {occupant}");
                assert!(test.fs().exists(&source));
                assert_untouched(&test);
            }
            (result, expected) => panic!("{value} {occupant}: {result:?} {expected:?}"),
        }
    }
}

#[test]
fn several_sources_go_into_a_created_directory() {
    let test = TestContext::new();
    let first = file(&test, "/data/a.txt", b"a");
    let second = dir(&test, "/data/sub");
    file(&test, "/data/sub/inner.txt", b"i");
    let call = args(&[&first, &second]).with(INTO, path_arg(&abs("/out/new")), false);
    let moved = run(&Move, &test, &call, None).unwrap();
    assert!(test.fs().exists(&abs("/out/new/a.txt")));
    assert!(test.fs().exists(&abs("/out/new/sub/inner.txt")));
    assert!(!test.fs().exists(&second));
    assert_eq!(moved.summary("moved"), Some(2));
    assert_logged(&test);
    let test = TestContext::new();
    let first = file(&test, "/data/a.txt", b"a");
    let second = file(&test, "/data/b.txt", b"b");
    let error = run(
        &Move,
        &test,
        &to(args(&[&first, &second]), &abs("/data/c")),
        None,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ParamConflict);
}

#[test]
fn moving_between_volumes_is_reported_as_cross_device() {
    let test = TestContext::new();
    test.fs()
        .add_volume(&abs("/mnt"), VolumeConfig::default())
        .unwrap();
    let source = file(&test, "/data/a.txt", b"alpha");
    let target = abs("/mnt/a.txt");
    let run = run(&Move, &test, &to(args(&[&source]), &target), None).unwrap();
    assert_eq!(test.fs().read_file(&target).unwrap(), b"alpha");
    assert!(!test.fs().exists(&source));
    assert_eq!(run.codes(), [Notable::CrossDevice]);
    assert_eq!(run.summary("cross_device"), Some(1));
    assert_logged(&test);
}

#[test]
fn a_move_between_volumes_declares_the_size_for_the_space_check() {
    let test = TestContext::new();
    test.fs()
        .add_volume(&abs("/mnt"), VolumeConfig::default())
        .unwrap();
    let source = file(&test, "/data/a.txt", b"alpha");
    let run = run(
        &Move,
        &test,
        &to(args(&[&source]), &abs("/mnt/a.txt")),
        None,
    )
    .unwrap();
    assert_eq!(run.planned.len(), 1);
    assert_eq!(run.planned[0].action, ChangeAction::Rename);
    assert_eq!(run.planned[0].size_after, Some(Size::from_bytes(5)));
}

#[test]
fn a_tree_moved_between_volumes_declares_the_size_of_its_files() {
    let test = TestContext::new();
    test.fs()
        .add_volume(&abs("/mnt"), VolumeConfig::default())
        .unwrap();
    file(&test, "/data/tree/a.txt", b"aaa");
    file(&test, "/data/tree/sub/b.txt", b"bbbbbb");
    // Only the plan is looked at: the test file system cannot rename a
    // directory between volumes.
    let call = to(args(&[&abs("/data/tree")]), &abs("/mnt/tree"));
    let plan = Move.plan(&call, StageInput::none(), &test.ctx()).unwrap();
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].size_after, Some(Size::from_bytes(9)));
}

#[test]
fn a_move_inside_a_volume_or_over_an_entry_declares_no_size() {
    let test = TestContext::new();
    test.fs()
        .add_volume(&abs("/mnt"), VolumeConfig::default())
        .unwrap();
    let source = file(&test, "/data/a.txt", b"alpha");
    let inside = run(
        &Move,
        &test,
        &to(args(&[&source]), &abs("/data/b.txt")),
        None,
    )
    .unwrap();
    assert_eq!(inside.planned[0].size_after, None);

    let source = file(&test, "/data/c.txt", b"gamma");
    let existing = file(&test, "/mnt/c.txt", b"old");
    let call = overwriting(to(args(&[&source]), &existing));
    let over = run(&Move, &test, &call, None).unwrap();
    assert_eq!(over.planned[0].size_after, None);
}

#[test]
fn a_case_only_move_renames_the_entry_itself() {
    let test = TestContext::new();
    let mut config = VolumeConfig::default();
    config.features.case_sensitive = false;
    test.fs().add_volume(&abs("/ci"), config).unwrap();
    let source = file(&test, "/ci/readme.md", b"r");
    let target = abs("/ci/README.md");
    run(&Move, &test, &to(args(&[&source]), &target), None).unwrap();
    let names: Vec<String> = test
        .fs()
        .read_dir(&abs("/ci"))
        .unwrap()
        .map(|item| item.unwrap().name.to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["README.md"]);
    assert_logged(&test);
}

#[test]
fn directories_cannot_move_into_themselves_or_with_their_content() {
    let test = TestContext::new();
    let tree = dir(&test, "/data/tree");
    let inner = file(&test, "/data/tree/a.txt", b"a");
    let into_self = to(args(&[&tree]), &abs("/data/tree/sub"));
    assert_eq!(
        run(&Move, &test, &into_self, None).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let into_existing = to(args(&[&tree]), &tree);
    assert_eq!(
        run(&Move, &test, &into_existing, None).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let nested = args(&[&tree, &inner]).with(INTO, path_arg(&abs("/out")), false);
    assert_eq!(
        run(&Move, &test, &nested, None).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    assert_untouched(&test);
}

#[test]
fn a_directory_cannot_be_moved_into_itself_through_a_link() {
    let test = TestContext::new();
    file(&test, "/data/tree/a.txt", b"a");
    test.fs().symlink("tree", &abs("/data/alias")).unwrap();
    let error = run(
        &Move,
        &test,
        &to(args(&[&abs("/data/tree")]), &abs("/data/alias/moved")),
        None,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert!(error.message.contains("lies inside"));
    assert_untouched(&test);
}

#[test]
fn a_link_is_moved_as_a_link() {
    let test = TestContext::new();
    file(&test, "/data/target.txt", b"t");
    test.fs().symlink("target.txt", &abs("/data/link")).unwrap();
    run(
        &Move,
        &test,
        &to(args(&[&abs("/data/link")]), &abs("/data/moved")),
        None,
    )
    .unwrap();
    let meta = test
        .fs()
        .metadata(&abs("/data/moved"), Follow::NoFollow)
        .unwrap();
    assert_eq!(meta.kind, FileKind::Symlink);
    assert!(test.fs().exists(&abs("/data/target.txt")));
}

#[test]
fn entries_with_an_old_etag_are_stale_and_nothing_moves() {
    let test = TestContext::new();
    let source = file(&test, "/data/a.txt", b"a");
    let tag = test
        .fs()
        .metadata(&source, Follow::NoFollow)
        .unwrap()
        .etag();
    test.fs().write_file(&source, b"changed").unwrap();
    let record = entry(&source).with("etag", Value::Text(crate::common::etag::etag_text(&tag)));
    let call = to(BoundArgs::new(COMMAND), &abs("/data/b.txt"));
    let error = run(&Move, &test, &call, Some(vec![record])).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert!(test.fs().exists(&source));
    assert_untouched(&test);
}

#[test]
fn a_file_held_open_fails_with_the_holders() {
    use nurt_contracts::fs::Holder;
    use nurt_testkit::vfs::Fault;

    let test = TestContext::new();
    let source = file(&test, "/data/a.txt", b"a");
    let holders = vec![Holder {
        pid: 7,
        name: "viewer".to_owned(),
    }];
    test.fs().set_holders(&source, holders.clone());
    test.fs().inject(Fault::in_use(&source, "rename", holders));
    let error = run(
        &Move,
        &test,
        &to(args(&[&source]), &abs("/data/b.txt")),
        None,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InUse);
    assert!(error.message.contains("viewer (7)"), "{}", error.message);
    assert!(test.fs().exists(&source));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
