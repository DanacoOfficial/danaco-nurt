// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::read::since_last
// Responsibility:   Tests of `read since: last`, the version of a file that the session was given last.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `read since: last`, the version of a file that the session was
//! given last.

use std::sync::Arc;

use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::fs::AbsPath;
use nurt_contracts::record::Content;
use nurt_contracts::stage::{ArgValue, BoundArgs, ExecCtx, ReadStage, StageData, StageInput};
use nurt_contracts::value::{Record, Value};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::vfs::test_path;

use super::{COMMAND, PATH, Read, SINCE};

/// Context of a call made in the given session; `None` is a call without one.
fn call_in(test: &TestContext, session: Option<&str>) -> ExecCtx {
    let options = RequestOptions {
        session: session.map(str::to_owned),
        ..RequestOptions::default()
    };
    test.builder().options(Arc::new(options)).build()
}

/// Arguments that read `path`, with `since` when it is given.
fn args(path: &AbsPath, since: Option<&str>) -> BoundArgs {
    let mut args = BoundArgs::new(COMMAND).with(
        PATH,
        ArgValue::Value(Value::Path(path.to_language_string())),
        false,
    );
    if let Some(since) = since {
        args = args.with(SINCE, ArgValue::Value(Value::Text(since.to_owned())), false);
    }
    args
}

/// Content record read by the stage in the context.
fn read(stage: &Read, ctx: &ExecCtx, args: &BoundArgs) -> nurt_contracts::error::Result<Content> {
    let output = stage.execute(args, StageInput::none(), ctx)?;
    let StageData::Records(stream) = output.data else {
        panic!("records expected");
    };
    let records: Vec<Record> = stream.collect::<nurt_contracts::error::Result<_>>()?;
    Ok(Content::try_from(records.into_iter().next().unwrap()).unwrap())
}

/// File `/p/a.txt` with the given text.
fn file_with(text: &str) -> (TestContext, AbsPath) {
    let test = TestContext::new();
    let path = test_path("/p/a.txt").unwrap();
    test.fs().write_file(&path, text.as_bytes()).unwrap();
    (test, path)
}

/// The second read of an unchanged file says so, and a changed file gives the
/// hunks against the version the session was given.
#[test]
fn the_session_gets_the_difference_against_its_last_version() {
    let (test, path) = file_with("one\ntwo\n");
    let stage = Read::default();
    let ctx = call_in(&test, Some("s1"));
    let first = read(&stage, &ctx, &args(&path, Some("last"))).unwrap();
    assert_eq!(first.since_missing, Some(true));
    assert_eq!(first.text, "one\ntwo\n");
    let again = read(&stage, &ctx, &args(&path, Some("last"))).unwrap();
    assert_eq!(again.unchanged, Some(true));
    assert!(again.text.is_empty());
    test.fs().write_file(&path, b"one\nTWO\n").unwrap();
    let changed = read(&stage, &ctx, &args(&path, Some("last"))).unwrap();
    assert_eq!(changed.diff.as_ref().map(Vec::len), Some(1));
    assert!(changed.since_missing.is_none());
    let next = read(&stage, &ctx, &args(&path, Some("last"))).unwrap();
    assert_eq!(next.unchanged, Some(true));
}

/// Another session, and a call without a session, are given the text.
#[test]
fn another_session_and_a_call_without_a_session_get_the_text() {
    let (test, path) = file_with("one\n");
    let stage = Read::default();
    let owner = call_in(&test, Some("s1"));
    read(&stage, &owner, &args(&path, None)).unwrap();
    for session in [Some("s2"), None] {
        let other = call_in(&test, session);
        let content = read(&stage, &other, &args(&path, Some("last"))).unwrap();
        assert_eq!(content.since_missing, Some(true), "{session:?}");
        assert_eq!(content.text, "one\n");
    }
    let again = read(&stage, &owner, &args(&path, Some("last"))).unwrap();
    assert_eq!(again.unchanged, Some(true));
}

/// A file that was never read by the session has no last version.
#[test]
fn a_file_the_session_never_read_gives_its_text() {
    let (test, path) = file_with("one\n");
    let other = test_path("/p/b.txt").unwrap();
    test.fs().write_file(&other, b"two\n").unwrap();
    let stage = Read::default();
    let ctx = call_in(&test, Some("s1"));
    read(&stage, &ctx, &args(&path, None)).unwrap();
    let content = read(&stage, &ctx, &args(&other, Some("last"))).unwrap();
    assert_eq!(content.since_missing, Some(true));
}

/// Only `last` is accepted besides an etag or a hash.
#[test]
fn an_unknown_word_for_since_is_refused() {
    let (test, path) = file_with("one\n");
    let ctx = call_in(&test, Some("s1"));
    let error = read(&Read::default(), &ctx, &args(&path, Some("lastly"))).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
