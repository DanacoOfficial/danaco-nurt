// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/common/params_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (params_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;

use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::fs::FileId;
use nurt_contracts::stage::ArgValue;
use nurt_contracts::value::Fields;
use nurt_testkit::ctx::TestContext;

use nurt_contracts::fs::Etag;

use super::*;
use crate::common::etag::etag_text;
use crate::common::fixture::abs;

fn args(name: &str, value: Value) -> BoundArgs {
    BoundArgs::new("write").with(name, ArgValue::Value(value), false)
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn choice_value(value: &str) -> Value {
    Value::Enum(value.to_owned())
}

fn tag(size: u64) -> Etag {
    Etag {
        size,
        modified_ns: 1,
        file_id: FileId {
            volume: 1,
            low: 2,
            high: 0,
        },
        hash: None,
    }
}

fn ctx_with_base() -> ExecCtx {
    let options = RequestOptions {
        base: Some(abs("/base").to_language_string()),
        ..RequestOptions::default()
    };
    TestContext::new()
        .builder()
        .options(Arc::new(options))
        .build()
}

#[test]
fn encoding_accepts_auto_and_labels() {
    assert_eq!(
        encoding_param(&args(ENCODING, text("auto"))).unwrap(),
        Some(EncodingParam::Auto)
    );
    assert_eq!(
        encoding_param(&args(ENCODING, text(" AUTO "))).unwrap(),
        Some(EncodingParam::Auto)
    );
    assert_eq!(
        encoding_param(&args(ENCODING, text("cp1250"))).unwrap(),
        Some(EncodingParam::Codec(Codec::Windows1250))
    );
    assert_eq!(encoding_param(&BoundArgs::new("convert")).unwrap(), None);
}

#[test]
fn encoding_rejects_unknown_labels_and_other_types() {
    let unknown = encoding_param(&args(ENCODING, text("koi8-r"))).unwrap_err();
    assert_eq!(unknown.code(), ErrorCode::UnknownValue);
    let wrong = encoding_param(&args(ENCODING, Value::Int(8))).unwrap_err();
    assert_eq!(wrong.code(), ErrorCode::Type);
}

#[test]
fn line_ending_reads_every_value() {
    let read = |value: &str| line_ending_param(&args(LINE_ENDING, choice_value(value)));
    assert_eq!(read("keep").unwrap(), LineEndingParam::Keep);
    assert_eq!(
        read("lf").unwrap(),
        LineEndingParam::Convert(Terminator::Lf)
    );
    assert_eq!(
        read("crlf").unwrap(),
        LineEndingParam::Convert(Terminator::CrLf)
    );
    assert_eq!(
        read("cr").unwrap(),
        LineEndingParam::Convert(Terminator::Cr)
    );
    assert_eq!(
        line_ending_param(&BoundArgs::new("write")).unwrap(),
        LineEndingParam::Keep
    );
    let error = read("dos").unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownValue);
    assert_eq!(error.found.as_deref(), Some("dos"));
    assert_eq!(
        line_ending_param(&args(LINE_ENDING, Value::Bool(true)))
            .unwrap_err()
            .code(),
        ErrorCode::Type
    );
}

#[test]
fn line_ending_setting_converts_text() {
    assert_eq!(
        LineEndingParam::Convert(Terminator::Lf).apply("a\r\nb\r"),
        "a\nb\n"
    );
    assert!(matches!(
        LineEndingParam::Keep.apply("a\r\n"),
        Cow::Borrowed("a\r\n")
    ));
}

#[test]
fn on_missing_defaults_to_skip() {
    assert_eq!(
        on_missing_param(&BoundArgs::new("remove")).unwrap(),
        OnMissing::Skip
    );
    assert_eq!(
        on_missing_param(&args(ON_MISSING, choice_value("skip"))).unwrap(),
        OnMissing::Skip
    );
    assert_eq!(
        on_missing_param(&args(ON_MISSING, text("error"))).unwrap(),
        OnMissing::Error
    );
    assert_eq!(
        on_missing_param(&args(ON_MISSING, choice_value("ignore")))
            .unwrap_err()
            .code(),
        ErrorCode::UnknownValue
    );
}

#[test]
fn if_match_reads_one_tag() {
    let ctx = ctx_with_base();
    let given = args(IF_MATCH, Value::Text(etag_text(&tag(4))));
    let parsed = if_match_param(&given, &ctx).unwrap().unwrap();
    let wanted = EtagExpectation::Tag(tag(4));
    assert_eq!(parsed, IfMatch::One(wanted.clone()));
    assert_eq!(parsed.expected(&abs("/any")), Some(&wanted));
    assert_eq!(if_match_param(&BoundArgs::new("edit"), &ctx).unwrap(), None);
}

#[test]
fn if_match_reads_tags_per_path() {
    let ctx = ctx_with_base();
    let mut entries = Fields::new();
    entries.insert("a.txt".to_owned(), Value::Text(etag_text(&tag(1))));
    entries.insert(
        abs("/data/b.txt").to_language_string(),
        Value::Text(etag_text(&tag(2))),
    );
    let parsed = if_match_param(&args(IF_MATCH, Value::Map(entries)), &ctx)
        .unwrap()
        .unwrap();
    assert_eq!(
        parsed.expected(&abs("/base/a.txt")),
        Some(&EtagExpectation::Tag(tag(1)))
    );
    assert_eq!(
        parsed.expected(&abs("/data/b.txt")),
        Some(&EtagExpectation::Tag(tag(2)))
    );
    assert_eq!(parsed.expected(&abs("/data/c.txt")), None);
}

#[test]
fn if_match_reads_a_content_hash_alone() {
    let ctx = ctx_with_base();
    let hash = nurt_contracts::fs::ContentHash([7; 32]);
    let given = args(IF_MATCH, Value::Text(hash.to_string()));
    let parsed = if_match_param(&given, &ctx).unwrap().unwrap();
    assert_eq!(parsed, IfMatch::One(EtagExpectation::Hash(hash)));
}

#[test]
fn if_match_rejects_malformed_values() {
    let ctx = ctx_with_base();
    let malformed = if_match_param(&args(IF_MATCH, text("not-an-etag")), &ctx).unwrap_err();
    assert_eq!(malformed.code(), ErrorCode::InvalidValue);
    let mut entries = Fields::new();
    entries.insert("a.txt".to_owned(), Value::Int(1));
    assert_eq!(
        if_match_param(&args(IF_MATCH, Value::Map(entries)), &ctx)
            .unwrap_err()
            .code(),
        ErrorCode::Type
    );
    assert_eq!(
        if_match_param(&args(IF_MATCH, Value::Int(1)), &ctx)
            .unwrap_err()
            .code(),
        ErrorCode::Type
    );
}

#[test]
fn walk_filters_have_catalog_defaults() {
    let filters = walk_filters(&BoundArgs::new("list")).unwrap();
    assert_eq!(filters, WalkFilters::default());
    assert!(filters.hidden);
    assert!(!filters.gitignore);
}

#[test]
fn walk_filters_read_every_parameter() {
    let given = BoundArgs::new("find")
        .with(HIDDEN, ArgValue::Value(Value::Bool(false)), false)
        .with(GITIGNORE, ArgValue::Value(Value::Bool(true)), false)
        .with(
            EXCLUDE,
            ArgValue::Value(Value::List(vec![
                Value::Glob("*.log".to_owned()),
                text("!keep.log"),
            ])),
            false,
        )
        .with(
            EXCLUDE_PRESET,
            ArgValue::Value(Value::List(vec![
                choice_value("vcs"),
                choice_value("deps"),
                choice_value("build"),
                choice_value("cache"),
            ])),
            false,
        );
    let filters = walk_filters(&given).unwrap();
    assert!(!filters.hidden);
    assert!(filters.gitignore);
    assert_eq!(filters.exclude, ["*.log", "!keep.log"]);
    assert_eq!(
        filters.exclude_presets,
        [
            ExcludePreset::Vcs,
            ExcludePreset::Deps,
            ExcludePreset::Build,
            ExcludePreset::Cache
        ]
    );
    let mut options = WalkOptions::default();
    filters.apply(&mut options);
    assert!(!options.hidden);
    assert!(options.gitignore);
    assert_eq!(options.exclude, filters.exclude);
    assert_eq!(options.exclude_presets, filters.exclude_presets);
}

#[test]
fn walk_filters_accept_a_single_pattern() {
    let filters = walk_filters(&args(EXCLUDE, Value::Glob("target".to_owned()))).unwrap();
    assert_eq!(filters.exclude, ["target"]);
}

#[test]
fn walk_filters_reject_unknown_presets_and_types() {
    let unknown = walk_filters(&args(
        EXCLUDE_PRESET,
        Value::List(vec![choice_value("docs")]),
    ))
    .unwrap_err();
    assert_eq!(unknown.code(), ErrorCode::UnknownValue);
    let wrong = walk_filters(&args(EXCLUDE, Value::List(vec![Value::Int(1)]))).unwrap_err();
    assert_eq!(wrong.code(), ErrorCode::Type);
    assert_eq!(
        walk_filters(&args(HIDDEN, text("yes"))).unwrap_err().code(),
        ErrorCode::Type
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
