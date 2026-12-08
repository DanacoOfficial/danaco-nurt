// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/send_pack/file_plan_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (file_plan_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::send_pack::testing::RecordingTx;

#[test]
fn replaces_a_file_in_one_target_and_undoes_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    let file = root.join("refs").join("heads").join("main");
    let mut plan = FilePlan::new();
    plan.replace_locked(&root, &file, b"new\n".to_vec())
        .unwrap();
    plan.append(&root, &root.join("logs").join("x"), b"line\n".to_vec())
        .unwrap();
    assert_eq!(
        plan.changed_files(),
        vec![file.clone(), root.join("logs").join("x")]
    );
    let mut tx = RecordingTx::new();
    preserve_and_apply(&mut tx, &[&plan]).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"new\n");
    assert!(!lock_path(&file).exists());
    assert!(tx.targets().iter().all(|target| {
            !matches!(target.action, TargetAction::Rename { .. })
                && !matches!(&target.path, TargetPath::Fs(path) if path.as_path().ends_with("main.lock"))
        }));
    tx.undo();
    assert!(!root.join("refs").exists());
    assert!(!root.join("logs").exists());
}

#[test]
fn rejects_existing_locks_and_name_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let file = root.join("main");
    std::fs::write(lock_path(&file), b"").unwrap();
    let mut plan = FilePlan::new();
    let error = plan.replace_locked(&root, &file, Vec::new()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitLocked);
    assert_eq!(
        plan.delete(&file, Expect::Unchecked).unwrap_err().code(),
        ErrorCode::GitLocked
    );
    std::fs::write(root.join("a"), b"x").unwrap();
    let error = plan
        .replace_locked(&root, &root.join("a").join("b"), Vec::new())
        .unwrap_err();
    assert_eq!(error.problem.as_deref(), Some("name_conflict"));
    let error = plan
        .replace_locked(&root, Path::new("relative"), Vec::new())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Io);
    assert!(plan.is_empty());
    let mut tx = RecordingTx::new();
    preserve_and_apply(&mut tx, &[&plan]).unwrap();
}

#[test]
fn runs_checks_before_replacing_and_detects_lock_races() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let file = root.join("main");
    std::fs::write(&file, b"old\n").unwrap();
    let mut plan = FilePlan::new();
    plan.replace_locked(&root, &file, b"new\n".to_vec())
        .unwrap();
    let watched = file.clone();
    plan.check_when_locked(Box::new(move || {
        if std::fs::read(&watched).is_ok_and(|bytes| bytes == b"old\n") {
            Err(Error::new(ErrorCode::Stale, "changed"))
        } else {
            Ok(())
        }
    }));
    let mut tx = RecordingTx::new();
    let error = preserve_and_apply(&mut tx, &[&plan]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(std::fs::read(&file).unwrap(), b"old\n");

    let mut plan = FilePlan::new();
    plan.replace_locked(&root, &file, b"new\n".to_vec())
        .unwrap();
    std::fs::write(lock_path(&file), b"").unwrap();
    let mut tx = RecordingTx::new();
    let error = preserve_and_apply(&mut tx, &[&plan]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitLocked);
    assert_eq!(std::fs::read(&file).unwrap(), b"old\n");
}

#[test]
fn deletes_and_appends_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let file = root.join("ref");
    let log = root.join("log");
    std::fs::write(&file, b"x\n").unwrap();
    std::fs::write(&log, b"a\n").unwrap();
    let mut plan = FilePlan::new();
    plan.delete(&file, Expect::Unchecked).unwrap();
    plan.append(&root, &log, b"b\n".to_vec()).unwrap();
    let mut tx = RecordingTx::new();
    preserve_and_apply(&mut tx, &[&plan, &FilePlan::new()]).unwrap();
    assert!(!file.exists());
    assert_eq!(std::fs::read(&log).unwrap(), b"a\nb\n");
    tx.undo();
    assert_eq!(std::fs::read(&file).unwrap(), b"x\n");
    assert_eq!(std::fs::read(&log).unwrap(), b"a\n");
    assert!(format!("{plan:?}").contains("FilePlan"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
