// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/refusal_fixes.rs
// Responsibility:   Refusals of the engine that carry a program to send again.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Refusals of the engine that carry a program to send again: `E_EXISTS` and
//! `E_NOT_FOUND` with the same program and the parameter or the path that
//! resolves them, with the language front end and the file system of the host
//! in a temporary directory.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::Request;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::{Report, ReportStatus};
use nurt_core::config::{ConfigSources, toml_table};
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// The engine over `dir`, which is declared as the project, with a reserve of
/// 1 MiB, so that a write there is neither a write in the home directory
/// outside the project nor left without a log, wherever the temporary
/// directory of the host is and whatever the free space of its volume.
fn engine(dir: &Path, overrides: &str) -> Engine {
    let root = real(dir);
    let overrides = format!(
        "{overrides}\n[scope]\nproject_roots = [{:?}]\n[space]\nreserve = \"1mib\"\n",
        language_form(&root)
    );
    let overrides = overrides.as_str();
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(
            ConfigSources::isolated().with_overrides(toml_table(overrides, "test").unwrap()),
        )
        .with_state_dir(dir.join("state"))
        .with_system_log()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

fn run(engine: &Engine, program: &str) -> Report {
    engine.run(&Request::program(program)).report
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", language_form(path))
}

/// `path` as a program writes it: with `/` separators, so that a Windows path
/// in quotes holds no escape.
fn language_form(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The real path of `dir` on Unix, where the temporary directory may lie
/// behind a link (`/var` on macOS). On Windows `canonicalize` gives the
/// long-path form `\\?\C:\...`, which an absolute path of the product does
/// not take, and the long names of the 8.3 names of the temporary directory,
/// which the paths of the programs do not use; the path stays as it is.
fn real(dir: &Path) -> std::path::PathBuf {
    if cfg!(windows) {
        return dir.to_path_buf();
    }
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}

/// A removal whose previous content exceeds `nurt-trash.max_op_size` stops
/// before it changes anything with `E_APPROVAL_REQUIRED` that names the limit;
/// the same program with the approval removes the file.
#[test]
fn a_change_that_the_trash_cannot_keep_needs_an_approval() {
    let temp = tempfile::tempdir().unwrap();
    let file = real(temp.path()).join("large.bin");
    std::fs::write(&file, vec![7_u8; 10 * 1024]).unwrap();
    let engine = engine(temp.path(), "[nurt-trash]\nmax_op_size = \"1kib\"");
    let program = format!("remove {}", quoted(&file));
    let report = run(&engine, &program);
    assert_eq!(report.status, ReportStatus::Planned, "{report:?}");
    let error = report.error.unwrap();
    assert_eq!(error.code, ErrorCode::ApprovalRequired, "{error:?}");
    assert!(
        error.message.contains("too_large_for_trash"),
        "{}",
        error.message
    );
    assert!(file.exists(), "the file was removed without the approval");
    let approved = engine
        .run(
            &Request::program(program).with_options(nurt_contracts::envelope::RequestOptions {
                approve: Some(true),
                ..Default::default()
            }),
        )
        .report;
    assert_eq!(approved.status, ReportStatus::Ok, "{approved:?}");
    assert!(!file.exists());
}

/// A removal that the trash keeps needs no approval.
#[test]
fn a_change_that_the_trash_keeps_needs_no_approval() {
    let temp = tempfile::tempdir().unwrap();
    let file = real(temp.path()).join("small.bin");
    std::fs::write(&file, b"small").unwrap();
    let engine = engine(temp.path(), "[nurt-trash]\nmax_op_size = \"1kib\"");
    let report = run(&engine, &format!("remove {}", quoted(&file)));
    assert_eq!(report.status, ReportStatus::Ok, "{report:?}");
    assert!(!file.exists());
}

#[test]
fn an_existing_target_offers_overwrite_and_append() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a.txt");
    std::fs::write(&file, "old").unwrap();
    let engine = engine(temp.path(), "");
    let report = run(
        &engine,
        &format!("write {} \"new\" mode: create", quoted(&file)),
    );
    assert_eq!(report.status, ReportStatus::Failed, "{report:?}");
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(error.fix.len(), 1, "one program, not two that disagree");
    assert!(
        error.fix[0].ends_with("mode: overwrite"),
        "{}",
        error.fix[0]
    );
    assert_eq!(
        error.expected,
        Some(serde_json::json!(["overwrite", "append"])),
        "the other accepted value is listed, not offered as a program"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");

    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
}

#[test]
fn a_missing_parent_directory_offers_parents() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("sub").join("b.txt");
    let engine = engine(temp.path(), "");
    let report = run(
        &engine,
        &format!("write {} \"x\" parents: false", quoted(&file)),
    );
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::NotFound);
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].ends_with("parents: true"), "{}", error.fix[0]);
    assert!(!file.exists());

    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
    assert!(file.exists());
}

#[test]
fn a_missing_name_offers_the_nearest_entry_of_the_directory() {
    let temp = tempfile::tempdir().unwrap();
    for name in ["config.toml", "configs.toml", "notes.txt"] {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    let engine = engine(temp.path(), "");
    // The name differs in case and in one letter, so that it is missing also
    // on a file system that ignores case, as on macOS.
    let missing = temp.path().join("CONFG.toml");
    let target = temp.path().join("out.toml");
    let report = run(
        &engine,
        &format!("copy {} to: {}", quoted(&missing), quoted(&target)),
    );
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(
        error.fix[0].contains(&format!("{}/config.toml", language_form(temp.path()))),
        "{}",
        error.fix[0]
    );
}

#[test]
fn a_missing_name_without_a_similar_entry_has_no_fix() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("notes.txt"), "x").unwrap();
    let engine = engine(temp.path(), "");
    let missing = temp.path().join("zzzzzz.toml");
    let target = temp.path().join("out.toml");
    let report = run(
        &engine,
        &format!("copy {} to: {}", quoted(&missing), quoted(&target)),
    );
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert!(error.fix.is_empty(), "{error:?}");
}

#[test]
fn a_script_that_stops_names_the_statements_it_skipped() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let missing = temp.path().join("zzzzzz.toml");
    let program = format!(
        "read {}\nlist {}\nlist {}\nlist {}",
        quoted(&missing),
        quoted(temp.path()),
        quoted(temp.path()),
        quoted(temp.path())
    );
    let error = refusal(&engine, &program);
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert_eq!(error.details["skipped_statements"], 3, "{error:?}");
    assert_eq!(
        error.details["skipped_lines"],
        serde_json::json!([2, 3, 4]),
        "{error:?}"
    );
}

/// The refusal of a program, with the engine over `dir`.
fn refusal(engine: &Engine, program: &str) -> nurt_contracts::error::Error {
    let report = run(engine, program);
    assert_eq!(report.status, ReportStatus::Failed, "{program}: {report:?}");
    report.error.expect("a refusal")
}

#[test]
fn a_missing_entry_lists_only_similar_names_of_its_directory() {
    let temp = tempfile::tempdir().unwrap();
    for name in ["notes.txt", "todo.md", "note.txt", "evil.tar", "db.sqlite"] {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    let engine = engine(temp.path(), "");
    let unrelated = temp.path().join("zzzzzz.toml");
    let error = refusal(&engine, &format!("read {}", quoted(&unrelated)));
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert!(error.fix.is_empty(), "{error:?}");
    assert!(error.expected.is_none(), "no unrelated name: {error:?}");
    let close = temp.path().join("nots.md");
    let error = refusal(&engine, &format!("read {}", quoted(&close)));
    if let Some(listed) = error.expected.clone() {
        let listed: Vec<&str> = listed
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap())
            .collect();
        assert!(listed.len() <= 3, "{listed:?}");
        assert!(!listed.iter().any(|name| name.contains('/')), "{listed:?}");
        assert!(!listed.contains(&"evil.tar"), "{listed:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_to_a_missing_target_says_where_it_leads() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("notes.txt"), "x").unwrap();
    let link = temp.path().join("link.txt");
    let target = temp.path().join("gone.txt");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(&engine, &format!("read {}", quoted(&link)));
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert!(
        error.message.contains("is a symbolic link to")
            && error.message.contains(&target.display().to_string())
            && error.message.contains("which does not exist"),
        "{}",
        error.message
    );
    assert!(error.fix.is_empty(), "{error:?}");
    assert!(error.expected.is_none(), "{error:?}");
}

#[cfg(unix)]
#[test]
fn replace_and_edit_through_a_symbolic_link_change_the_file_it_names() {
    let temp = tempfile::tempdir().unwrap();
    let real = temp.path().join("real.txt");
    std::fs::write(&real, "alpha\nbeta\n").unwrap();
    let link = temp.path().join("link.txt");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let engine = engine(temp.path(), "");
    let replaced = run(
        &engine,
        &format!("replace \"beta\" \"BETA\" in: {}", quoted(&link)),
    );
    assert_eq!(replaced.status, ReportStatus::Ok, "{replaced:?}");
    let edited = run(
        &engine,
        &format!(
            "edit {} changes: [{{replace: \"alpha\", with: \"ALPHA\"}}]",
            quoted(&link)
        ),
    );
    assert_eq!(edited.status, ReportStatus::Ok, "{edited:?}");
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "ALPHA\nBETA\n");
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn remove_of_a_missing_path_offers_on_missing_skip() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let missing = temp.path().join("nope.txt");
    let error = refusal(
        &engine,
        &format!("remove {} on_missing: error", quoted(&missing)),
    );
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(
        error.fix[0].ends_with("on_missing: skip"),
        "{}",
        error.fix[0]
    );
    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
}

#[test]
fn replace_with_the_wrong_expect_offers_no_fix_that_raises_it() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a.txt");
    std::fs::write(&file, "alpha 1\nbeta\n").unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(
        &engine,
        &format!("replace /alpha/ \"A\" in: [{}] expect: 2", quoted(&file)),
    );
    assert_eq!(error.code(), ErrorCode::Assert, "{error:?}");
    assert!(error.fix.is_empty(), "{error:?}");
    assert_eq!(error.actual, Some(serde_json::Value::from(1)), "{error:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "alpha 1\nbeta\n");
}

#[test]
fn a_range_in_the_wrong_order_is_offered_in_the_right_one() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a.txt");
    std::fs::write(&file, "1\n2\n3\n4\n5\n6\n").unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(&engine, &format!("read {} lines: 5..2", quoted(&file)));
    assert_eq!(error.code(), ErrorCode::InvalidValue, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].contains("2..5"), "{}", error.fix[0]);
    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
}

#[test]
fn edit_with_old_and_new_offers_a_program_with_replace_and_with() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a.txt");
    std::fs::write(&file, "alpha\nbeta\n").unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(
        &engine,
        &format!(
            "edit {} changes: [{{old: \"alpha\", new: \"gamma\"}}]",
            quoted(&file)
        ),
    );
    assert_eq!(error.code(), ErrorCode::InvalidValue, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(
        error.fix[0].contains("{replace: \"alpha\", with: \"gamma\"}"),
        "{}",
        error.fix[0]
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "alpha\nbeta\n");
    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "gamma\nbeta\n");
}

#[test]
fn the_offered_program_quotes_a_text_with_a_line_break_and_a_quote_on_one_line() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a.rs");
    std::fs::write(&file, "f(\"1\");\nf(\"2\");\n").unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(
        &engine,
        &format!(
            r#"edit {} changes: [{{old: "f(\"1\");\nf(\"2\");", new: "g(\"1\");\ng(\"2\");"}}]"#,
            quoted(&file)
        ),
    );
    assert_eq!(error.code(), ErrorCode::InvalidValue, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    let fix = &error.fix[0];
    assert!(!fix.contains('\n') && !fix.contains("r#"), "{fix}");
    let fixed = run(&engine, fix);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "g(\"1\");\ng(\"2\");\n"
    );
}

#[test]
fn a_directory_given_for_a_file_offers_its_listing() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(&engine, &format!("write {} \"x\"", quoted(temp.path())));
    assert_eq!(error.code(), ErrorCode::InvalidValue, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].starts_with("list \""), "{}", error.fix[0]);
    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
}

#[test]
fn several_changes_in_one_program_offer_one_steps_block() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let a = temp.path().join("a.txt");
    let b = temp.path().join("b.txt");
    let error = refusal(
        &engine,
        &format!(
            "write {} \"1\" mode: create\nwrite {} \"2\" mode: create",
            quoted(&a),
            quoted(&b)
        ),
    );
    assert_eq!(error.code(), ErrorCode::OneEffect, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].starts_with("steps {"), "{}", error.fix[0]);
    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(
        fixed.status,
        ReportStatus::Ok,
        "{}: {fixed:?}",
        error.fix[0]
    );
    assert!(a.exists() && b.exists());
}

#[test]
fn a_pipeline_with_two_effects_offers_its_first_call() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(
        &engine,
        &format!(
            "find {} glob: \"*.tmp\" type: file |> remove |> copy to: {}",
            quoted(temp.path()),
            quoted(&temp.path().join("out"))
        ),
    );
    assert_eq!(error.code(), ErrorCode::OneEffect, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].ends_with("|> remove"), "{}", error.fix[0]);
    assert!(!error.fix[0].contains('\n'), "a fix is one line");
    assert_eq!(error.next_steps.len(), 1, "{error:?}");
    assert!(error.next_steps[0].contains("|> copy"), "{error:?}");
}

#[cfg(unix)]
#[test]
fn a_directory_without_the_right_to_write_offers_elevation() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let locked = temp.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    // The superuser may write to a directory without the right, so there is
    // no refusal to read then.
    if std::fs::write(locked.join("probe"), "x").is_ok() {
        return;
    }
    let engine = engine(temp.path(), "");
    let file = locked.join("a.txt");
    let error = refusal(
        &engine,
        &format!("write {} \"x\" mode: create", quoted(&file)),
    );
    assert_eq!(error.code(), ErrorCode::Permission, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(
        error.fix[0].contains("privilege: elevated"),
        "{}",
        error.fix[0]
    );
}

#[test]
fn an_unknown_job_offers_the_list_of_jobs() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(&engine, "jobs \"j999\"");
    assert_eq!(error.code(), ErrorCode::UnknownJob, "{error:?}");
    assert_eq!(error.fix, ["jobs"], "{error:?}");
}

#[test]
fn an_operation_that_is_not_in_the_log_offers_history() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(&engine, "undo 999999999");
    assert_eq!(error.code(), ErrorCode::LogNoop, "{error:?}");
    assert_eq!(error.fix, ["history"], "{error:?}");
}

#[test]
fn a_directory_that_is_not_a_repository_offers_to_create_one() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(&engine, &format!("git.status {}", quoted(temp.path())));
    assert_eq!(error.code(), ErrorCode::GitNotRepository, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(
        error.fix[0].starts_with("git.init "),
        "the fix is the own command of the product: {}",
        error.fix[0]
    );
    assert!(
        !error.fix[0].contains("run ["),
        "no program of the shell: {}",
        error.fix[0]
    );
}

#[test]
fn a_program_that_is_not_in_the_path_offers_the_nearest_one() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(
        &engine,
        &format!("run [\"sleeep\", \"0\"] cwd: {}", quoted(temp.path())),
    );
    assert_eq!(error.code(), ErrorCode::ProgramNotFound, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].contains("\"sleep\""), "{}", error.fix[0]);
}

/// A short name of a program is answered with a program of the path only at an
/// edit distance of 1: `nurx` is not `chrt`, which is 2 edits away from `nurt`
/// and exists on many hosts.
#[test]
fn a_short_program_name_is_not_answered_with_a_program_two_edits_away() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(
        &engine,
        &format!("run [\"nurx\", \"--version\"] cwd: {}", quoted(temp.path())),
    );
    assert_eq!(error.code(), ErrorCode::ProgramNotFound, "{error:?}");
    assert!(
        error.fix.iter().all(|fix| !fix.contains("chrt")),
        "{error:?}"
    );
}

#[test]
fn the_path_of_a_program_with_a_space_is_not_split_into_words() {
    let temp = tempfile::tempdir().unwrap();
    let root = real(temp.path());
    std::fs::create_dir(root.join("My App")).unwrap();
    let program = root.join("My App").join("app");
    std::fs::write(&program, "").unwrap();
    let engine = engine(temp.path(), "");
    let error = refusal(
        &engine,
        &format!("run {} cwd: {}", quoted(&program), quoted(temp.path())),
    );
    assert!(
        error.fix.iter().all(|fix| !fix.contains("My\", \"App")),
        "{error:?}"
    );
}

#[test]
fn a_fix_stays_on_one_line_relative_to_the_base_and_names_the_replaced_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = real(temp.path());
    for name in ["a.txt", "b.txt"] {
        std::fs::write(root.join(name), "x\n").unwrap();
    }
    let engine = engine(temp.path(), "");
    let options = nurt_contracts::envelope::RequestOptions {
        base: Some(language_form(&root)),
        ..Default::default()
    };
    // The name differs in case and in one letter, so that it is missing also
    // on a file system that ignores case, as on macOS.
    let program = "insert \"// head\" in: [\"a.txt\", \"BB.txt\"] line: 1";
    let report = engine
        .run(&Request::program(program).with_options(options))
        .report;
    let error = report.error.expect("a refusal");
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    let fix = &error.fix[0];
    assert!(!fix.contains('\n'), "{fix}");
    assert!(!fix.contains(&language_form(&root)), "{fix}");
    assert!(fix.contains("\"b.txt\""), "{fix}");
    assert_eq!(
        error.found.as_deref(),
        Some("BB.txt, nearest b.txt"),
        "{error:?}"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
