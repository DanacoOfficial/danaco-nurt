// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::write::tests
// Responsibility:   Tests of write.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::path::Path;
use std::time::Duration;

use nurt_contracts::fs::{ContentHash, Fs};
use nurt_contracts::log::{LogStore, RollbackReason};
use nurt_contracts::keypath::KeyPath;
use nurt_contracts::record::{ChangeAction, LineEnding as RecordLineEnding};
use nurt_contracts::services::{
    ByteRange, DocFormatInfo, DocItem, DocService, IssueSeverity, Services, SyntaxIssue,
    TextPosition, TextSpan,
};
use nurt_contracts::stage::{Event, LogLevel, RecordStream};
use nurt_contracts::value::{Bytes, RecordKind};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::fixtures::begin_request;
use nurt_testkit::host::TestHost;
use nurt_testkit::log::LogCall;

use super::*;
use crate::commands::validate::VALIDATE;
use crate::common::etag::etag_text;

/// Windows-1250 text with Polish letters and CRLF line endings.
const CP1250_CRLF: &[u8] = b"Zielona \xb3\xb9ka i \xbf\xf3\xb3ty \x9cwierszcz\r\nkoniec\r\n";

/// Parses the absolute path for the tests.
fn abs(text: &str) -> AbsPath {
    nurt_testkit::vfs::test_path(text).unwrap()
}

/// Creates the context with a file for the tests.
fn with_file(path: &str, content: &[u8]) -> (TestContext, AbsPath) {
    let test = TestContext::new();
    let path = abs(path);
    test.fs().write_file(&path, content).unwrap();
    (test, path)
}

#[derive(Debug)]
struct Run {
    changes: Vec<Change>,
    planned: Vec<Change>,
    notable: Vec<Notable>,
    irreversible: Vec<Irreversible>,
    bulk: bool,
}

/// Creates a path value for the tests.
fn path_value(path: &str) -> Value {
    Value::Path(abs(path).to_language_string())
}

/// Sets the argument for the tests.
fn set(args: BoundArgs, name: &str, value: Value) -> BoundArgs {
    args.with(name, ArgValue::Value(value), false)
}

/// Builds the arguments of the write command for the tests.
fn args(path: &str, mode: &str) -> BoundArgs {
    let args = set(BoundArgs::new(COMMAND), PATH, path_value(path));
    set(args, MODE, Value::Enum(mode.to_owned()))
}

/// Builds the arguments that write the text for the tests.
fn with_text(path: &str, mode: &str, text: &str) -> BoundArgs {
    set(args(path, mode), TEXT, Value::Text(text.to_owned()))
}

/// Runs the write command for the tests.
fn run(test: &TestContext, args: &BoundArgs) -> Result<Run> {
    run_with(test, &test.ctx(), args, StageInput::none())
}

/// Plans and applies the command in the context `ctx` on `input` in a log transaction and returns the changes, the planned changes, the notable codes, the irreversible reasons and the bulk flag.
fn run_with(
    test: &TestContext,
    ctx: &ExecCtx,
    args: &BoundArgs,
    input: StageInput<'_>,
) -> Result<Run> {
    let plan = Write.plan(args, input, ctx)?;
    let planned = plan.changes.clone();
    let notable = plan.notable.iter().map(|entry| entry.code).collect();
    let irreversible = plan.irreversible.iter().map(|entry| entry.reason).collect();
    let bulk = plan.bulk;
    let mut tx = test.log().begin(begin_request(COMMAND));
    let changes = Write.apply(args, plan, tx.as_mut(), ctx)?.changes;
    tx.commit()?;
    Ok(Run {
        changes,
        planned,
        notable,
        irreversible,
        bulk,
    })
}

/// Reads the bytes of the file for the tests.
fn read(test: &TestContext, path: &str) -> Vec<u8> {
    test.fs().read_file(&abs(path)).unwrap()
}

/// Checks that the transaction declared at least one target and that every declared target was applied successfully.
fn assert_every_change_declared(test: &TestContext) {
    let calls = test.log().calls();
    let declared: usize = calls
        .iter()
        .map(|call| match call {
            LogCall::Preserve { targets, .. } => targets.len(),
            _ => 0,
        })
        .sum();
    let applied = calls
        .iter()
        .filter(|call| matches!(call, LogCall::Apply { ok: true, .. }))
        .count();
    assert!(declared > 0);
    assert_eq!(declared, applied);
}

/// Returns the names of the mutations that the transaction applied, in order.
fn mutations(test: &TestContext) -> Vec<&'static str> {
    test.log()
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            LogCall::Apply { mutation, .. } => Some(mutation),
            _ => None,
        })
        .collect()
}

/// Creates the records of the kind from the rows for the tests.
fn records(kind: RecordKind, rows: &[&[(&str, Value)]]) -> Vec<Record> {
    rows.iter()
        .map(|fields| {
            fields
                .iter()
                .fold(Record::new(kind), |record, (name, value)| {
                    record.with(name, value.clone())
                })
        })
        .collect()
}

/// Creates the line records of the texts for the tests.
fn text_records(lines: &[&str]) -> Vec<Record> {
    lines
        .iter()
        .map(|line| {
            Record::new(RecordKind::Line).with(TEXT_FIELD, Value::Text((*line).to_owned()))
        })
        .collect()
}

/// Creates the context with a data directory for the tests.
fn data_dir() -> TestContext {
    let test = TestContext::new();
    test.fs().create_dir_all(&abs("/data")).unwrap();
    test
}

/// Covers the case: create writes a new utf8 file with line feeds.
#[test]
fn create_writes_a_new_utf8_file_with_line_feeds() {
    let test = data_dir();
    let run = run(&test, &with_text("/data/new.txt", "create", "one\ntwo\n")).unwrap();
    assert_eq!(read(&test, "/data/new.txt"), b"one\ntwo\n");
    assert_eq!(run.changes.len(), 1);
    let change = &run.changes[0];
    assert_eq!(change.action, ChangeAction::Create);
    assert_eq!(change.size_after, Some(Size::from_bytes(8)));
    assert_eq!(change.encoding_after.as_deref(), Some("utf-8"));
    assert_eq!(change.bom_after, Some(false));
    assert_eq!(change.line_ending_after, Some(RecordLineEnding::Lf));
    assert!(!run.bulk);
    assert_every_change_declared(&test);
}

/// Checks that create fails on an existing file without changes.
#[test]
fn create_fails_on_an_existing_file_without_changes() {
    let (test, path) = with_file("/data/a.txt", b"old");
    let error = run(&test, &with_text("/data/a.txt", "create", "new")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"old");
    assert!(test.log().calls().is_empty());
}

/// Covers the case: missing mode creates a new file.
#[test]
fn missing_mode_creates_a_new_file() {
    let test = data_dir();
    let given = set(
        set(BoundArgs::new(COMMAND), PATH, path_value("/data/a.txt")),
        TEXT,
        Value::Text("x".to_owned()),
    );
    run(&test, &given).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"x");
}

/// Covers the case: missing mode replaces an existing file and notes the replaced size.
#[test]
fn missing_mode_replaces_an_existing_file_and_notes_the_replaced_size() {
    let (test, path) = with_file("/data/a.txt", b"old");
    let given = set(
        set(BoundArgs::new(COMMAND), PATH, path_value("/data/a.txt")),
        TEXT,
        Value::Text("new".to_owned()),
    );
    let plan = Write.plan(&given, StageInput::none(), &test.ctx()).unwrap();
    let entry = plan
        .notable
        .iter()
        .find(|entry| entry.code == Notable::OverwroteExisting)
        .unwrap();
    assert_eq!(entry.detail.as_deref(), Some("replaced 3 bytes"));
    let run = run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"new");
    assert!(run.notable.contains(&Notable::OverwroteExisting));
    assert_eq!(run.changes[0].action, ChangeAction::Modify);
    assert_every_change_declared(&test);
}

/// Covers the case: mode auto acts as the default and create still keeps an existing file.
#[test]
fn mode_auto_acts_as_the_default_and_create_still_keeps_an_existing_file() {
    let (test, path) = with_file("/data/a.txt", b"old");
    run(&test, &with_text("/data/a.txt", "auto", "new")).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"new");
    let error = run(&test, &with_text("/data/a.txt", "create", "again")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"new");
}

/// Covers the case: overwrite keeps crlf and the byte order mark.
#[test]
fn overwrite_keeps_crlf_and_the_byte_order_mark() {
    let (test, _) = with_file("/data/a.txt", b"\xef\xbb\xbfold\r\nlines\r\n");
    let run = run(&test, &with_text("/data/a.txt", "overwrite", "new\nfile\n")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"\xef\xbb\xbfnew\r\nfile\r\n");
    assert!(run.notable.contains(&Notable::OverwroteExisting));
    assert!(run.notable.contains(&Notable::LineEndingPreserved));
    let change = &run.changes[0];
    assert_eq!(change.action, ChangeAction::Modify);
    assert_eq!(change.bom_before, Some(true));
    assert_eq!(change.bom_after, Some(true));
    assert_eq!(change.line_ending_after, Some(RecordLineEnding::Crlf));
    assert_eq!(change.size_before, Some(Size::from_bytes(15)));
    assert_every_change_declared(&test);
}

/// Checks that overwrite rejects text the legacy encoding cannot represent.
#[test]
fn overwrite_rejects_text_the_legacy_encoding_cannot_represent() {
    let (test, _) = with_file("/data/legacy.txt", CP1250_CRLF);
    let error = run(
        &test,
        &with_text("/data/legacy.txt", "overwrite", "\u{4e2d}\n"),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Encoding);
    assert!(error.fix[0].starts_with("convert "));
    assert_eq!(read(&test, "/data/legacy.txt"), CP1250_CRLF);
    assert!(test.log().calls().is_empty());
}

/// Covers the case: overwrite keeps a legacy encoding.
#[test]
fn overwrite_keeps_a_legacy_encoding() {
    let (test, _) = with_file("/data/legacy.txt", CP1250_CRLF);
    let written = with_text("/data/legacy.txt", "overwrite", "\u{17c}\u{f3}\u{142}w\n");
    let run = run(&test, &written).unwrap();
    assert_eq!(read(&test, "/data/legacy.txt"), b"\xbf\xf3\xb3w\r\n");
    assert!(run.notable.contains(&Notable::EncodingPreserved));
    assert_eq!(
        run.changes[0].encoding_after.as_deref(),
        Some("windows-1250")
    );
}

/// Covers the case: overwrite reports shrunk and emptied files.
#[test]
fn overwrite_reports_shrunk_and_emptied_files() {
    let (test, _) = with_file("/data/big.txt", &[b'x'; 2048]);
    let shrunk = run(&test, &with_text("/data/big.txt", "overwrite", "short")).unwrap();
    assert!(shrunk.notable.contains(&Notable::SizeShrunk));
    assert!(!shrunk.notable.contains(&Notable::FileEmptied));
    let emptied = run(&test, &with_text("/data/big.txt", "overwrite", "")).unwrap();
    assert!(emptied.notable.contains(&Notable::FileEmptied));
    assert!(read(&test, "/data/big.txt").is_empty());
}

/// Covers the case: size shrunk follows the share by which the file shrinks.
#[test]
fn size_shrunk_follows_the_share_by_which_the_file_shrinks() {
    let (test, _) = with_file("/data/big.txt", &[b'x'; 2048]);
    let mut config = config::Config::default();
    config.report.notable.shrink_ratio = 0.8;
    let ctx = test.builder().config(Arc::new(config)).build();
    let half = "y".repeat(1024);
    let halved = run_with(
        &test,
        &ctx,
        &with_text("/data/big.txt", "overwrite", &half),
        StageInput::none(),
    )
    .unwrap();
    assert!(!halved.notable.contains(&Notable::SizeShrunk));
    let tenth = run_with(
        &test,
        &ctx,
        &with_text("/data/big.txt", "overwrite", &"z".repeat(100)),
        StageInput::none(),
    )
    .unwrap();
    assert!(tenth.notable.contains(&Notable::SizeShrunk));
}

/// Covers the case: growing a file is not reported as shrunk.
#[test]
fn growing_a_file_is_not_reported_as_shrunk() {
    let (test, _) = with_file("/data/big.txt", &[b'x'; 2048]);
    let grown = "y".repeat(4096);
    let run = run(&test, &with_text("/data/big.txt", "overwrite", &grown)).unwrap();
    assert!(!run.notable.contains(&Notable::SizeShrunk));
    assert!(!run.notable.contains(&Notable::FileEmptied));
}

/// Checks that identical content is unchanged and declares no target.
#[test]
fn identical_content_is_unchanged_and_declares_no_target() {
    let (test, _) = with_file("/data/a.txt", b"same\n");
    let run = run(&test, &with_text("/data/a.txt", "overwrite", "same\n")).unwrap();
    assert!(run.changes.is_empty());
    assert_eq!(run.notable, [Notable::Unchanged]);
    assert!(
        !test
            .log()
            .calls()
            .iter()
            .any(|call| matches!(call, LogCall::Preserve { .. }))
    );
}

/// Covers the case: append adds text in the form of the file.
#[test]
fn append_adds_text_in_the_form_of_the_file() {
    let (test, _) = with_file("/data/a.txt", b"\xef\xbb\xbfa\r\n");
    let run = run(&test, &with_text("/data/a.txt", "append", "b\n")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"\xef\xbb\xbfa\r\nb\r\n");
    assert_eq!(mutations(&test), ["append_bytes"]);
    let change = &run.changes[0];
    assert_eq!(change.size_before, Some(Size::from_bytes(6)));
    assert_eq!(change.size_after, Some(Size::from_bytes(9)));
    assert_eq!(change.bom_after, Some(true));
    assert_eq!(change.line_ending_after, Some(RecordLineEnding::Crlf));
    assert!(!run.notable.contains(&Notable::OverwroteExisting));
}

/// Covers the case: append to a last line without line ending reports that line as changed.
#[test]
fn append_to_a_last_line_without_line_ending_reports_that_line_as_changed() {
    let (test, _) = with_file("/data/a.txt", b"a\nb");
    let joined = run(&test, &with_text("/data/a.txt", "append", "c\n")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"a\nbc\n");
    let change = &joined.changes[0];
    assert_eq!(change.added, Some(1));
    assert_eq!(change.removed, Some(1));

    let (test, _) = with_file("/data/a.txt", b"a\nb\n");
    let appended = run(&test, &with_text("/data/a.txt", "append", "c\n")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"a\nb\nc\n");
    let change = &appended.changes[0];
    assert_eq!(change.added, Some(1));
    assert_eq!(change.removed, None);
}

/// Covers the case: append and prepend create missing files.
#[test]
fn append_and_prepend_create_missing_files() {
    let test = data_dir();
    run(&test, &with_text("/data/a.txt", "append", "a\n")).unwrap();
    run(&test, &with_text("/data/b.txt", "prepend", "b\n")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"a\n");
    assert_eq!(read(&test, "/data/b.txt"), b"b\n");
    assert_every_change_declared(&test);
}

/// Covers the case: prepend puts text before the content.
#[test]
fn prepend_puts_text_before_the_content() {
    let (test, _) = with_file("/data/a.txt", b"body\r\n");
    let run = run(&test, &with_text("/data/a.txt", "prepend", "head\n")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"head\r\nbody\r\n");
    assert!(!run.notable.contains(&Notable::OverwroteExisting));
    assert_eq!(mutations(&test), ["write_bytes"]);
}

/// Covers the case: missing parents are created before the file.
#[test]
fn missing_parents_are_created_before_the_file() {
    let test = TestContext::new();
    let run = run(&test, &with_text("/data/a/b/c.txt", "create", "x")).unwrap();
    let actions: Vec<ChangeAction> = run.changes.iter().map(|change| change.action).collect();
    assert_eq!(actions, [ChangeAction::Create; 4]);
    assert_eq!(
        run.changes[0].path.as_str(),
        abs("/data").to_language_string()
    );
    assert!(run.bulk);
    assert_eq!(read(&test, "/data/a/b/c.txt"), b"x");
    assert_every_change_declared(&test);

    let without = set(
        with_text("/other/d/e.txt", "create", "x"),
        PARENTS,
        Value::Bool(false),
    );
    let error = super::tests::run(&test, &without).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
    assert!(!test.fs().exists(&abs("/other")));
}

/// Covers the case: directories are not written.
#[test]
fn directories_are_not_written() {
    let test = data_dir();
    let error = run(&test, &with_text("/data", "overwrite", "x")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

/// Covers the case: links are followed to the file they name.
#[test]
fn links_are_followed_to_the_file_they_name() {
    let (test, real) = with_file("/data/real.txt", b"old\n");
    test.fs().create_dir_all(&abs("/other")).unwrap();
    let link = abs("/other/link.txt");
    test.fs()
        .symlink(real.as_path().to_path_buf(), &link)
        .unwrap();
    let run = run(&test, &with_text("/other/link.txt", "overwrite", "new\n")).unwrap();
    assert_eq!(test.fs().read_file(&real).unwrap(), b"new\n");
    let kind = test.fs().metadata(&link, Follow::NoFollow).unwrap().kind;
    assert_eq!(kind, FileKind::Symlink);
    assert!(run.notable.contains(&Notable::SymlinkFollowed));
    assert_eq!(run.changes[0].path.as_str(), real.to_language_string());
}

/// Covers the case: explicit encoding and byte order mark are applied.
#[test]
fn explicit_encoding_and_byte_order_mark_are_applied() {
    let test = data_dir();
    let legacy = set(
        with_text("/data/legacy.txt", "create", "\u{142}\n"),
        "encoding",
        Value::Text("windows-1250".to_owned()),
    );
    run(&test, &legacy).unwrap();
    assert_eq!(read(&test, "/data/legacy.txt"), b"\xb3\n");

    let marked = set(
        with_text("/data/bom.txt", "create", "a\n"),
        BOM,
        Value::Bool(true),
    );
    run(&test, &marked).unwrap();
    assert_eq!(read(&test, "/data/bom.txt"), b"\xef\xbb\xbfa\n");

    test.fs()
        .write_file(&abs("/data/utf8.txt"), b"x\n")
        .unwrap();
    let converted = set(
        with_text("/data/utf8.txt", "overwrite", "\u{142}\n"),
        "encoding",
        Value::Text("cp1250".to_owned()),
    );
    let run = run(&test, &converted).unwrap();
    assert_eq!(read(&test, "/data/utf8.txt"), b"\xb3\n");
    assert!(run.notable.contains(&Notable::EncodingChanged));
}

/// Covers the case: explicit line endings convert the text.
#[test]
fn explicit_line_endings_convert_the_text() {
    let test = data_dir();
    let crlf = set(
        with_text("/data/new.txt", "create", "a\nb"),
        "line_ending",
        Value::Enum("crlf".to_owned()),
    );
    run(&test, &crlf).unwrap();
    assert_eq!(read(&test, "/data/new.txt"), b"a\r\nb");

    test.fs()
        .write_file(&abs("/data/lf.txt"), b"x\ny\n")
        .unwrap();
    let converted = set(
        with_text("/data/lf.txt", "overwrite", "x\nz\n"),
        "line_ending",
        Value::Enum("crlf".to_owned()),
    );
    let run = run(&test, &converted).unwrap();
    assert_eq!(read(&test, "/data/lf.txt"), b"x\r\nz\r\n");
    assert!(run.notable.contains(&Notable::LineEndingChanged));
}

/// Covers the case: carriage returns in the text are written exactly as given.
#[test]
fn carriage_returns_in_the_text_are_written_exactly_as_given() {
    let test = data_dir();
    let run_crlf = run(&test, &with_text("/data/crlf.txt", "create", "a\r\nb\r\n")).unwrap();
    assert_eq!(read(&test, "/data/crlf.txt"), b"a\r\nb\r\n");
    let change = &run_crlf.changes[0];
    assert_eq!(change.size_after, Some(Size::from_bytes(6)));
    assert_eq!(change.line_ending_after, Some(RecordLineEnding::Crlf));

    run(&test, &with_text("/data/cr.txt", "create", "a\rb\r")).unwrap();
    assert_eq!(read(&test, "/data/cr.txt"), b"a\rb\r");

    run(
        &test,
        &with_text("/data/mixed.txt", "create", "a\r\nb\nc\r"),
    )
    .unwrap();
    assert_eq!(read(&test, "/data/mixed.txt"), b"a\r\nb\nc\r");

    test.fs()
        .write_file(&abs("/data/lf.txt"), b"x\ny\n")
        .unwrap();
    run(&test, &with_text("/data/lf.txt", "overwrite", "p\r\nq\r\n")).unwrap();
    assert_eq!(read(&test, "/data/lf.txt"), b"p\r\nq\r\n");

    run(&test, &with_text("/data/lf.txt", "append", "r\r\n")).unwrap();
    assert_eq!(read(&test, "/data/lf.txt"), b"p\r\nq\r\nr\r\n");

    run(&test, &with_text("/data/lf.txt", "prepend", "o\r\n")).unwrap();
    assert_eq!(read(&test, "/data/lf.txt"), b"o\r\np\r\nq\r\nr\r\n");
}

/// Covers the case: a system directory is never overwritten as a file.
#[test]
fn a_system_directory_is_never_overwritten_as_a_file() {
    let test = data_dir();
    test.fs().create_dir_all(&abs("/etc")).unwrap();
    let ctx = test.ctx();
    for path in ["/", "/etc"] {
        let given = with_text(path, "overwrite", "x\n");
        let error = Write.plan(&given, StageInput::none(), &ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{path}");
    }
    let hosts = with_text("/etc/hosts", "create", "h\n");
    Write.plan(&hosts, StageInput::none(), &ctx).unwrap();
}

/// Checks that a plan for a directory that cannot be written fails with permission.
#[test]
fn a_plan_for_a_directory_that_cannot_be_written_fails_with_permission() {
    let test = data_dir();
    test.fs().create_dir_all(&abs("/locked")).unwrap();
    test.fs().set_mode(&abs("/locked"), 0o555).unwrap();
    let ctx = test.ctx();
    let given = with_text("/locked/a.txt", "create", "x\n");
    let error = Write.plan(&given, StageInput::none(), &ctx).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Permission);
    assert_eq!(error.problem.as_deref(), Some("parent_not_writable"));
    assert!(test.log().calls().is_empty());

    let open = with_text("/data/a.txt", "create", "x\n");
    Write.plan(&open, StageInput::none(), &ctx).unwrap();
}

/// Covers the case: text without carriage returns still takes the line endings of the file.
#[test]
fn text_without_carriage_returns_still_takes_the_line_endings_of_the_file() {
    let (test, _) = with_file("/data/a.txt", b"old\r\nlines\r\n");
    run(&test, &with_text("/data/a.txt", "prepend", "first\n")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"first\r\nold\r\nlines\r\n");
}

/// Covers the case: explicit line ending overrides carriage returns in the text.
#[test]
fn explicit_line_ending_overrides_carriage_returns_in_the_text() {
    let test = data_dir();
    let lf = set(
        with_text("/data/new.txt", "create", "a\r\nb\r\n"),
        "line_ending",
        Value::Enum("lf".to_owned()),
    );
    run(&test, &lf).unwrap();
    assert_eq!(read(&test, "/data/new.txt"), b"a\nb\n");
}

/// Covers the case: ensure newline ends the file with its line ending.
#[test]
fn ensure_newline_ends_the_file_with_its_line_ending() {
    let (test, _) = with_file("/data/a.txt", b"x\r\n");
    let crlf = set(
        with_text("/data/a.txt", "overwrite", "a\r\nb"),
        ENSURE_NEWLINE,
        Value::Bool(true),
    );
    run(&test, &crlf).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"a\r\nb\r\n");

    let new = set(
        with_text("/data/b.txt", "create", "a"),
        ENSURE_NEWLINE,
        Value::Bool(true),
    );
    run(&test, &new).unwrap();
    assert_eq!(read(&test, "/data/b.txt"), b"a\n");

    let empty = set(
        with_text("/data/c.txt", "create", ""),
        ENSURE_NEWLINE,
        Value::Bool(true),
    );
    run(&test, &empty).unwrap();
    assert!(read(&test, "/data/c.txt").is_empty());
}

/// Covers the case: file mode sets the permissions of a new file.
#[test]
fn file_mode_sets_the_permissions_of_a_new_file() {
    let test = data_dir();
    let given = set(
        with_text("/data/secret.txt", "create", "s"),
        FILE_MODE,
        Value::Text("0640".to_owned()),
    );
    run(&test, &given).unwrap();
    let meta = test
        .fs()
        .metadata(&abs("/data/secret.txt"), Follow::NoFollow)
        .unwrap();
    assert_eq!(meta.mode & PERMISSION_BITS, 0o640);
    assert_eq!(read(&test, "/data/secret.txt"), b"s");
    assert_eq!(mutations(&test), ["commit_staged"]);
    assert_every_change_declared(&test);

    for invalid in ["0999", "77777", "rw-r--r--", ""] {
        let given = set(
            with_text("/data/x.txt", "create", "s"),
            FILE_MODE,
            Value::Text(invalid.to_owned()),
        );
        assert_eq!(
            run(&test, &given).unwrap_err().code(),
            ErrorCode::InvalidValue,
            "{invalid}"
        );
    }
}

/// Covers the case: overwrite keeps the permissions of the file.
#[test]
fn overwrite_keeps_the_permissions_of_the_file() {
    let (test, path) = with_file("/data/run.sh", b"echo old\n");
    test.fs().set_mode(&path, 0o755).unwrap();
    run(&test, &with_text("/data/run.sh", "overwrite", "echo new\n")).unwrap();
    let meta = test.fs().metadata(&path, Follow::NoFollow).unwrap();
    assert_eq!(meta.mode & PERMISSION_BITS, 0o755);
}

/// Covers the case: size truncates extends and creates files.
#[test]
fn size_truncates_extends_and_creates_files() {
    let (test, _) = with_file("/data/a.bin", b"0123456789");
    let size = |path: &str, bytes: u64, mode: &str| {
        set(args(path, mode), SIZE, Value::Size(Size::from_bytes(bytes)))
    };
    let shrunk = run(&test, &size("/data/a.bin", 4, "overwrite")).unwrap();
    assert_eq!(read(&test, "/data/a.bin"), b"0123");
    assert_eq!(shrunk.changes[0].action, ChangeAction::Truncate);
    run(&test, &size("/data/a.bin", 6, "overwrite")).unwrap();
    assert_eq!(read(&test, "/data/a.bin"), b"0123\0\0");
    let same = run(&test, &size("/data/a.bin", 6, "overwrite")).unwrap();
    assert_eq!(same.notable, [Notable::Unchanged]);
    run(&test, &size("/data/new.bin", 3, "create")).unwrap();
    assert_eq!(read(&test, "/data/new.bin"), [0; 3]);
    let emptied = run(&test, &size("/data/a.bin", 0, "overwrite")).unwrap();
    assert!(emptied.notable.contains(&Notable::FileEmptied));
    let error = run(&test, &size("/data/a.bin", 1, "append")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ParamConflict);
    assert_every_change_declared(&test);
}

/// Covers the case: data is written in place at an offset.
#[test]
fn data_is_written_in_place_at_an_offset() {
    let (test, _) = with_file("/data/a.bin", b"abcdef");
    let at = |path: &str, mode: &str, offset: Option<i64>| {
        let given = set(
            args(path, mode),
            DATA,
            Value::Bytes(Bytes::new(b"XY".to_vec())),
        );
        match offset {
            Some(offset) => set(given, OFFSET, Value::Int(offset)),
            None => given,
        }
    };
    let run = run(&test, &at("/data/a.bin", "overwrite", Some(2))).unwrap();
    assert_eq!(read(&test, "/data/a.bin"), b"abXYef");
    assert_eq!(run.changes[0].size_after, Some(Size::from_bytes(6)));
    assert_eq!(mutations(&test), ["write_at"]);

    super::tests::run(&test, &at("/data/b.bin", "create", Some(2))).unwrap();
    assert_eq!(read(&test, "/data/b.bin"), b"\0\0XY");
    super::tests::run(&test, &at("/data/c.bin", "create", None)).unwrap();
    assert_eq!(read(&test, "/data/c.bin"), b"XY");

    let append = super::tests::run(&test, &at("/data/a.bin", "append", Some(1))).unwrap_err();
    assert_eq!(append.code(), ErrorCode::ParamConflict);
    let negative =
        super::tests::run(&test, &at("/data/a.bin", "overwrite", Some(-1))).unwrap_err();
    assert_eq!(negative.code(), ErrorCode::InvalidValue);
    let alone = set(args("/data/a.bin", "overwrite"), OFFSET, Value::Int(1));
    assert_eq!(
        super::tests::run(&test, &alone).unwrap_err().code(),
        ErrorCode::ParamConflict
    );
    assert_every_change_declared(&test);
}

/// Covers the case: input records are written in the format of the extension.
#[test]
fn input_records_are_written_in_the_format_of_the_extension() {
    let test = data_dir();
    let rows = records(
        RecordKind::Row,
        &[
            &[
                ("name", Value::Text("alpha".to_owned())),
                ("size", Value::Int(1)),
            ],
            &[
                ("name", Value::Text("b,c".to_owned())),
                ("size", Value::Int(2)),
            ],
        ],
    );
    let write = |path: &str| {
        let input = StageInput::records(RecordStream::from_records(rows.clone()));
        run_with(&test, &test.ctx(), &args(path, "create"), input).unwrap();
        read(&test, path)
    };
    let json: Json = serde_json::from_slice(&write("/data/rows.json")).unwrap();
    assert_eq!(
        json,
        serde_json::json!([{"name": "alpha", "size": 1}, {"name": "b,c", "size": 2}])
    );
    assert_eq!(write("/data/rows.csv"), b"name,size\nalpha,1\n\"b,c\",2\n");
    assert_eq!(write("/data/rows.tsv"), b"name\tsize\nalpha\t1\nb,c\t2\n");

    let input = StageInput::records(RecordStream::from_records(text_records(&["b", "a"])));
    run_with(
        &test,
        &test.ctx(),
        &args("/data/lines.txt", "create"),
        input,
    )
    .unwrap();
    assert_eq!(read(&test, "/data/lines.txt"), b"b\na\n");
}

/// Covers the case: records and text together are rejected.
#[test]
fn records_and_text_together_are_rejected() {
    let test = data_dir();
    let input = StageInput::records(RecordStream::from_records(text_records(&["a"])));
    let error = run_with(
        &test,
        &test.ctx(),
        &with_text("/data/a.txt", "create", "x"),
        input,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ParamConflict);
}

/// Covers the case: yaml needs the documents group.
#[test]
fn yaml_needs_the_documents_group() {
    let test = data_dir();
    let input = StageInput::records(RecordStream::from_records(text_records(&["a"])));
    let error =
        run_with(&test, &test.ctx(), &args("/data/a.yaml", "create"), input).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Unsupported);
    assert!(!test.fs().exists(&abs("/data/a.yaml")));
}

/// Covers the case: from writes a file or a named result.
#[test]
fn from_writes_a_file_or_a_named_result() {
    let (test, _) = with_file("/data/source.txt", b"copied\r\n");
    let from_path = set(
        args("/data/copy.txt", "create"),
        FROM,
        path_value("/data/source.txt"),
    );
    run(&test, &from_path).unwrap();
    assert_eq!(read(&test, "/data/copy.txt"), b"copied\r\n");

    let named = Value::List(
        text_records(&["x", "y"])
            .into_iter()
            .map(Value::Record)
            .collect(),
    );
    let from_value = set(args("/data/named.txt", "create"), FROM, named);
    run(&test, &from_value).unwrap();
    assert_eq!(read(&test, "/data/named.txt"), b"x\ny\n");

    let both = set(from_value, TEXT, Value::Text("z".to_owned()));
    assert_eq!(
        run(&test, &both).unwrap_err().code(),
        ErrorCode::ParamConflict
    );
}

/// Creates a batch entry for the tests.
fn batch_entry(path: &str, text: &str, mode: Option<&str>) -> Value {
    let mut fields = Fields::new();
    fields.insert(PATH.to_owned(), path_value(path));
    fields.insert(TEXT.to_owned(), Value::Text(text.to_owned()));
    if let Some(mode) = mode {
        fields.insert(MODE.to_owned(), Value::Enum(mode.to_owned()));
    }
    Value::Map(fields)
}

/// Builds the arguments of a batch write for the tests.
fn batch_args(entries: Vec<Value>, mode: &str) -> BoundArgs {
    set(
        set(BoundArgs::new(COMMAND), FILES, Value::List(entries)),
        MODE,
        Value::Enum(mode.to_owned()),
    )
}

/// Checks that a batch is written in one transaction.
#[test]
fn a_batch_is_written_in_one_transaction() {
    let (test, _) = with_file("/data/log.txt", b"one\n");
    let given = batch_args(
        vec![
            batch_entry("/data/a.txt", "a\n", None),
            batch_entry("/data/log.txt", "two\n", Some("append")),
        ],
        "create",
    );
    let run = run(&test, &given).unwrap();
    assert!(run.bulk);
    assert_eq!(run.changes.len(), 2);
    assert_eq!(read(&test, "/data/a.txt"), b"a\n");
    assert_eq!(read(&test, "/data/log.txt"), b"one\ntwo\n");
    let preserve_calls = test
        .log()
        .calls()
        .iter()
        .filter(|call| matches!(call, LogCall::Preserve { .. }))
        .count();
    assert_eq!(preserve_calls, 1);
    assert_every_change_declared(&test);
}

/// Checks that a failing batch item changes nothing.
#[test]
fn a_failing_batch_item_changes_nothing() {
    let (test, _) = with_file("/data/exists.txt", b"keep");
    let given = batch_args(
        vec![
            batch_entry("/data/first.txt", "1", None),
            batch_entry("/data/exists.txt", "2", None),
            batch_entry("/data/third.txt", "3", None),
        ],
        "create",
    );
    let error = run(&test, &given).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Exists);
    assert!(!test.fs().exists(&abs("/data/first.txt")));
    assert_eq!(read(&test, "/data/exists.txt"), b"keep");
    assert!(test.log().calls().is_empty());
}

/// Checks that batch items are checked.
#[test]
fn batch_items_are_checked() {
    let test = data_dir();
    let twice = batch_args(
        vec![
            batch_entry("/data/a.txt", "1", None),
            batch_entry("/data/a.txt", "2", None),
        ],
        "create",
    );
    assert_eq!(
        run(&test, &twice).unwrap_err().code(),
        ErrorCode::ParamConflict
    );

    let mut fields = Fields::new();
    fields.insert(PATH.to_owned(), path_value("/data/b.txt"));
    fields.insert("encoding".to_owned(), Value::Text("utf-8".to_owned()));
    let unknown = batch_args(vec![Value::Map(fields)], "create");
    assert_eq!(
        run(&test, &unknown).unwrap_err().code(),
        ErrorCode::UnknownField
    );

    let with_path = set(
        batch_args(vec![batch_entry("/data/c.txt", "1", None)], "create"),
        PATH,
        path_value("/data/d.txt"),
    );
    assert_eq!(
        run(&test, &with_path).unwrap_err().code(),
        ErrorCode::ParamConflict
    );

    let not_map = batch_args(vec![Value::Int(1)], "create");
    assert_eq!(run(&test, &not_map).unwrap_err().code(), ErrorCode::Type);
    assert!(test.log().calls().is_empty());
}

/// Checks that if match with an old etag fails with stale without changes.
#[test]
fn if_match_with_an_old_etag_fails_with_stale_without_changes() {
    let (test, path) = with_file("/data/a.txt", b"first\n");
    let old = observe(test.fs().as_ref(), &path).unwrap().etag().unwrap();
    test.fs().write_file(&path, b"second\n").unwrap();
    let stale = set(
        with_text("/data/a.txt", "overwrite", "third\n"),
        "if_match",
        Value::Text(etag_text(&old)),
    );
    let error = run(&test, &stale).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"second\n");
    assert!(test.log().calls().is_empty());

    let current = observe(test.fs().as_ref(), &path).unwrap().etag().unwrap();
    let fresh = set(
        with_text("/data/a.txt", "overwrite", "third\n"),
        "if_match",
        Value::Text(etag_text(&current)),
    );
    run(&test, &fresh).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"third\n");
}

/// Checks that if match with another content hash and the same stat fails with stale.
#[test]
fn if_match_with_another_content_hash_and_the_same_stat_fails_with_stale() {
    let (test, path) = with_file("/data/a.txt", b"first\n");
    let stat = observe(test.fs().as_ref(), &path).unwrap().etag().unwrap();
    let forged = Etag {
        hash: Some(nurt_contracts::fs::ContentHash([0xab; 32])),
        ..stat.clone()
    };
    let stale = set(
        with_text("/data/a.txt", "overwrite", "third\n"),
        "if_match",
        Value::Text(etag_text(&forged)),
    );
    let error = run(&test, &stale).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"first\n");
    assert!(test.log().calls().is_empty());

    let genuine = Etag {
        hash: Some(test.fs().content_hash(&path).unwrap()),
        ..stat
    };
    let fresh = set(
        with_text("/data/a.txt", "overwrite", "third\n"),
        "if_match",
        Value::Text(etag_text(&genuine)),
    );
    run(&test, &fresh).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"third\n");
}

/// Checks that a file changed after the plan is not written.
#[test]
fn a_file_changed_after_the_plan_is_not_written() {
    let (test, path) = with_file("/data/a.txt", b"planned\n");
    let ctx = test.ctx();
    let given = with_text("/data/a.txt", "overwrite", "mine\n");
    let plan = Write.plan(&given, StageInput::none(), &ctx).unwrap();
    test.clock().advance(Duration::from_secs(1));
    test.fs().write_file(&path, b"theirs\n").unwrap();
    let mut tx = test.log().begin(begin_request(COMMAND));
    let error = Write.apply(&given, plan, tx.as_mut(), &ctx).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"theirs\n");
}

/// Checks that preview plans changes without writing.
#[test]
fn preview_plans_changes_without_writing() {
    let (test, path) = with_file("/data/a.txt", b"old\n");
    let ctx = test.ctx();
    let given = with_text("/data/a.txt", "overwrite", "new text\n");
    let plan = Write.plan(&given, StageInput::none(), &ctx).unwrap();
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, ChangeAction::Modify);
    assert_eq!(plan.changes[0].size_before, Some(Size::from_bytes(4)));
    assert_eq!(plan.changes[0].size_after, Some(Size::from_bytes(9)));
    assert_eq!(test.fs().read_file(&path).unwrap(), b"old\n");
    assert!(test.log().calls().is_empty());
}

/// Document service that knows `.json` files and reports one syntax
/// error when the braces are unbalanced.
struct BraceChecker;

impl DocService for BraceChecker {
    /// Returns no formats.
    fn formats(&self) -> Vec<DocFormatInfo> {
        Vec::new()
    }

    /// Detects the format of the path for the tests.
    fn detect_format(&self, path: Option<&Path>, _bytes: &[u8]) -> Option<DocFormatId> {
        path.filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .map(|_| DocFormatId::JSON)
    }

    /// Returns no keys for the tests.
    fn read_keys(
        &self,
        _bytes: &[u8],
        _format: &DocFormatId,
        _key: &KeyPath,
        _depth: Option<u32>,
    ) -> Result<Vec<DocItem>> {
        Ok(Vec::new())
    }

    /// Checks the syntax of the bytes for the tests.
    fn check_syntax(&self, bytes: &[u8], _format: &DocFormatId) -> Result<Vec<SyntaxIssue>> {
        let open = bytes.iter().filter(|byte| **byte == b'{').count();
        let close = bytes.iter().filter(|byte| **byte == b'}').count();
        if open == close {
            return Ok(Vec::new());
        }
        let position = TextPosition { line: 1, column: 1 };
        Ok(vec![SyntaxIssue {
            severity: IssueSeverity::Error,
            message: "unbalanced braces".to_owned(),
            span: TextSpan {
                bytes: ByteRange::new(0, 0),
                start: position,
                end: position,
            },
            kind: Some("unbalanced".to_owned()),
        }])
    }

    /// Serializes the records for the tests.
    fn serialize_records(
        &self,
        _records: &[Record],
        _format: &DocFormatId,
        _options: &SerializeOptions,
    ) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }
}

/// Creates the context with the validating services for the tests.
fn checked() -> TestContext {
    let test =
        TestContext::new().with_services(Services::new().with_doc(Arc::new(BraceChecker)));
    test.fs().create_dir_all(&abs("/data")).unwrap();
    test
}

/// Builds the arguments of a write with validation for the tests.
fn validated(path: &str, mode: &str, text: &str, validate: &str) -> BoundArgs {
    set(
        with_text(path, mode, text),
        VALIDATE,
        Value::Enum(validate.to_owned()),
    )
}

/// Checks that validate takes off warn and reject.
#[test]
fn validate_takes_off_warn_and_reject() {
    let test = checked();
    let unknown = validated("/data/a.json", "create", "{}", "strict");
    assert_eq!(
        run(&test, &unknown).unwrap_err().code(),
        ErrorCode::UnknownValue
    );
    assert!(test.log().calls().is_empty());
    run(&test, &validated("/data/a.json", "create", "{", "off")).unwrap();
    assert_eq!(read(&test, "/data/a.json"), b"{");
    run(&test, &validated("/data/b.json", "create", "{}", "reject")).unwrap();
    assert_eq!(read(&test, "/data/b.json"), b"{}");
}

/// Checks that a new file with a syntax error is rolled back.
#[test]
fn a_new_file_with_a_syntax_error_is_rolled_back() {
    let test = checked();
    let ctx = test.ctx();
    let given = with_text("/data/new.json", "create", "{\"a\": 1\n");
    let plan = Write.plan(&given, StageInput::none(), &ctx).unwrap();
    let mut tx = test.log().begin(begin_request(COMMAND));
    let error = Write.apply(&given, plan, tx.as_mut(), &ctx).unwrap_err();
    tx.rollback(RollbackReason::ValidateFailed).unwrap();
    assert_eq!(error.code(), ErrorCode::RolledBack);
    assert_eq!(error.problem.as_deref(), Some("validate_failed"));
    // The text is checked before it is written: no file is created.
    assert!(!test.fs().exists(&abs("/data/new.json")));
    assert!(test.log().calls().iter().any(|call| matches!(
        call,
        LogCall::Rollback {
            reason: Some(RollbackReason::ValidateFailed),
            ..
        }
    )));
}

/// A rejected change is refused before the first byte is written, so the
/// previous content survives even when the volume has no log to restore it.
#[test]
fn a_rejected_overwrite_leaves_the_previous_content_untouched() {
    let test = checked();
    test.fs().write_file(&abs("/data/a.json"), b"{}\n").unwrap();
    let error = run(
        &test,
        &validated("/data/a.json", "overwrite", "{\n", "reject"),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::RolledBack);
    assert_eq!(read(&test, "/data/a.json"), b"{}\n");
}

/// Covers the case: warn keeps the write and reports the new error.
#[test]
fn warn_keeps_the_write_and_reports_the_new_error() {
    let test = checked();
    test.fs().write_file(&abs("/data/a.json"), b"{}\n").unwrap();
    run(&test, &validated("/data/a.json", "append", "{\n", "warn")).unwrap();
    assert_eq!(read(&test, "/data/a.json"), b"{}\n{\n");
    let events = test.events().take();
    let warning = events
        .iter()
        .find_map(|event| match event {
            Event::Log(log) => Some(log),
            _ => None,
        })
        .unwrap();
    assert_eq!(warning.level, LogLevel::Warn);
    assert_eq!(warning.source.as_deref(), Some(COMMAND));
    assert!(warning.message.contains("1 syntax error"));
}

/// Covers the case: bytes and unknown formats are not validated.
#[test]
fn bytes_and_unknown_formats_are_not_validated() {
    let test = checked();
    let bytes = set(
        args("/data/a.json", "create"),
        DATA,
        Value::Bytes(Bytes::new(b"{".to_vec())),
    );
    run(&test, &bytes).unwrap();
    assert_eq!(read(&test, "/data/a.json"), b"{");
    run(&test, &with_text("/data/a.txt", "create", "{")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"{");
}

/// Builds the arguments of a registry write for the tests.
fn registry_args(value_type: &str, text: &str) -> BoundArgs {
    let given = set(
        BoundArgs::new(COMMAND),
        PATH,
        Value::Text("registry:/HKCU/Software/App/Interval".to_owned()),
    );
    let given = set(given, MODE, Value::Enum("overwrite".to_owned()));
    let given = set(given, VALUE_TYPE, Value::Enum(value_type.to_owned()));
    set(given, TEXT, Value::Text(text.to_owned()))
}

/// Covers the case: registry paths exist only on windows.
#[test]
fn registry_paths_exist_only_on_windows() {
    let linux = TestContext::with_host(TestHost::linux());
    let error = Write
        .plan(
            &registry_args("dword", "16"),
            StageInput::none(),
            &linux.ctx(),
        )
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::OsOnly);

    let windows = TestContext::with_host(TestHost::windows());
    let ctx = windows
        .builder()
        .extensions(crate::registry::testing::MemRegistry::new(&[], &[]).extensions())
        .build();
    let mut plan = Write
        .plan(&registry_args("dword", "0x10"), StageInput::none(), &ctx)
        .unwrap();
    assert_eq!(
        plan.changes[0].path.as_str(),
        "registry:/HKCU/Software/App/Interval"
    );
    let planned = plan.take_state::<Planned>().unwrap();
    assert!(planned.checks.is_empty());
    assert!(matches!(
        &planned.ops[0].work,
        Work::Apply(Mutation::ProviderSet(ProviderValue::U32(16)))
    ));
    let lines = Write
        .plan(
            &registry_args("multi_string", "a\nb"),
            StageInput::none(),
            &ctx,
        )
        .unwrap();
    assert_eq!(lines.changes.len(), 1);
    let too_large = Write
        .plan(
            &registry_args("dword", "4294967296"),
            StageInput::none(),
            &ctx,
        )
        .unwrap_err();
    assert_eq!(too_large.code(), ErrorCode::InvalidValue);
}

/// Covers the case: value type applies only to registry paths.
#[test]
fn value_type_applies_only_to_registry_paths() {
    let test = data_dir();
    let given = set(
        with_text("/data/a.txt", "create", "x"),
        VALUE_TYPE,
        Value::Enum("dword".to_owned()),
    );
    assert_eq!(
        run(&test, &given).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
}

/// Covers the case: special files are appended and marked irreversible.
#[test]
fn special_files_are_appended_and_marked_irreversible() {
    let test = TestContext::new();
    let ctx = test.ctx();
    let settings = Settings::read(&BoundArgs::new(COMMAND), &ctx).unwrap();
    let mut planner = Planner::new(&ctx, settings);
    let device = abs("/dev/sink");
    planner
        .special(&device, Mode::Overwrite, b"x".to_vec())
        .unwrap();
    let error = planner
        .special(&device, Mode::Prepend, b"x".to_vec())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    let plan = planner.finish();
    assert_eq!(plan.notable[0].code, Notable::SpecialFile);
    assert_eq!(plan.irreversible[0].reason, Irreversible::SpecialFile);
    assert_eq!(
        plan.changes[0].irreversible,
        Some(Irreversible::SpecialFile)
    );
}

/// Covers the case: applied changes keep planned text fields.
#[test]
fn applied_changes_keep_planned_text_fields() {
    let (test, _) = with_file("/data/a.txt", b"a\r\n");
    let run = run(&test, &with_text("/data/a.txt", "overwrite", "b\n")).unwrap();
    assert_eq!(
        run.planned[0].line_ending_after,
        run.changes[0].line_ending_after
    );
    assert_eq!(run.changes[0].encoding_before.as_deref(), Some("utf-8"));
    let hash = test.fs().content_hash(&abs("/data/a.txt")).unwrap();
    assert_eq!(
        run.changes[0].hash_after,
        Some(ContentHash::to_string(&hash))
    );
    assert!(run.irreversible.is_empty());
}

/// Covers the case: tables quote and escape cells.
#[test]
fn tables_quote_and_escape_cells() {
    assert_eq!(cell_text("a\"b", CSV_DELIMITER), "\"a\"\"b\"");
    assert_eq!(cell_text("line\nbreak", CSV_DELIMITER), "\"line\nbreak\"");
    assert_eq!(cell_text("plain", CSV_DELIMITER), "plain");
    assert_eq!(cell_text("a\tb\\c\n", TSV_DELIMITER), "a\\tb\\\\c\\n");
    let scalars = table(&[Value::Int(1), Value::Text("x".to_owned())], CSV_DELIMITER);
    assert_eq!(scalars, "value\n1\nx\n");
}

/// Covers the case: lines use the text field or compact json.
#[test]
fn lines_use_the_text_field_or_compact_json() {
    let record = Record::new(RecordKind::Row).with("n", Value::Int(1));
    assert_eq!(line_of(&Value::Record(record)), "{\"n\":1}");
    assert_eq!(line_of(&Value::Bool(true)), "true");
    assert_eq!(line_of(&Value::Null), "");
}

/// Covers the case: auto format follows the extension.
#[test]
fn auto_format_follows_the_extension() {
    let cases = [
        ("/data/a.JSON", Format::Json),
        ("/data/a.yml", Format::Yaml),
        ("/data/a.toml", Format::Toml),
        ("/data/a.csv", Format::Csv),
        ("/data/a.tsv", Format::Tsv),
        ("/data/a.md", Format::Text),
        ("/data/Makefile", Format::Text),
    ];
    for (path, format) in cases {
        assert_eq!(Format::Auto.for_path(&abs(path)), format, "{path}");
    }
    assert_eq!(Format::Csv.for_path(&abs("/data/a.json")), Format::Csv);
}

/// Covers the case: stage is registered as an effect.
#[test]
fn stage_is_registered_as_an_effect() {
    let stages = stages();
    assert_eq!(stages.len(), 1);
    let descriptor = stages[0].descriptor();
    assert_eq!(descriptor.command, COMMAND);
    assert!(descriptor.source);
    assert_eq!(descriptor.input, InputKinds::Any);
    assert!(stages[0].as_effect().is_some());
    assert!(stages[0].as_read().is_none());
}

/// Covers the case: append keeps the legacy encoding and line endings of the file.
#[test]
fn append_keeps_the_legacy_encoding_and_line_endings_of_the_file() {
    let (test, _) = with_file("/data/legacy.txt", CP1250_CRLF);
    let given = with_text("/data/legacy.txt", "append", "\u{17c}\u{f3}\u{142}w\n");
    run(&test, &given).unwrap();
    let mut expected = CP1250_CRLF.to_vec();
    expected.extend_from_slice(b"\xbf\xf3\xb3w\r\n");
    assert_eq!(read(&test, "/data/legacy.txt"), expected);
}

/// Covers the case: prepend keeps the byte order mark in front.
#[test]
fn prepend_keeps_the_byte_order_mark_in_front() {
    let (test, _) = with_file("/data/a.txt", b"\xef\xbb\xbfbody\n");
    run(&test, &with_text("/data/a.txt", "prepend", "head\n")).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"\xef\xbb\xbfhead\nbody\n");
}

/// Covers the case: append with ensure newline ends the added text with the line ending.
#[test]
fn append_with_ensure_newline_ends_the_added_text_with_the_line_ending() {
    let (test, _) = with_file("/data/a.txt", b"a\r\n");
    let given = set(
        with_text("/data/a.txt", "append", "b"),
        ENSURE_NEWLINE,
        Value::Bool(true),
    );
    run(&test, &given).unwrap();
    assert_eq!(read(&test, "/data/a.txt"), b"a\r\nb\r\n");
}

/// Checks that unknown modes and negative sizes are rejected before any change.
#[test]
fn unknown_modes_and_negative_sizes_are_rejected_before_any_change() {
    let (test, _) = with_file("/data/a.bin", b"abc");
    let unknown = with_text("/data/a.bin", "upsert", "x");
    assert_eq!(
        run(&test, &unknown).unwrap_err().code(),
        ErrorCode::UnknownValue
    );
    let negative = set(args("/data/a.bin", "overwrite"), SIZE, Value::Int(-1));
    assert_eq!(
        run(&test, &negative).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    assert_eq!(read(&test, "/data/a.bin"), b"abc");
    assert!(test.log().calls().is_empty());
}

/// Covers the case: file mode accepts only octal digits.
#[test]
fn file_mode_accepts_only_octal_digits() {
    assert_eq!(parse_file_mode("0644").unwrap(), 0o644);
    assert_eq!(parse_file_mode("0o755").unwrap(), 0o755);
    for text in ["+644", "-644", "", "0o", "888", "10000"] {
        assert_eq!(
            parse_file_mode(text).unwrap_err().code(),
            ErrorCode::InvalidValue,
            "{text}"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
