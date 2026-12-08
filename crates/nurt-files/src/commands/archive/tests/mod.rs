// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/commands/archive/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_archive::codec::Algorithm;
use nurt_archive::list::LimitKind;
use nurt_contracts::journal::JournalStore;
use nurt_contracts::report::Notable;
use nurt_contracts::stage::{ArgValue, StageInput};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::fixtures::begin_request;

use super::*;

fn abs(path: &str) -> nurt_contracts::fs::AbsPath {
    nurt_testkit::vfs::test_path(path).unwrap()
}

fn args(name: &str, value: Value) -> BoundArgs {
    BoundArgs::new("archive.list").with(name, ArgValue::Value(value), false)
}

#[test]
fn format_names_follow_the_catalog() {
    assert_eq!(format_name(Format::SevenZ), "seven_zip");
    assert_eq!(format_name(Format::Zip), "zip");
    assert_eq!(format_name(Format::Tar(Some(Algorithm::Xz))), "tar_xz");
}

#[test]
fn patterns_without_separator_match_the_name() {
    let filter = path_filter(&args("glob", Value::Glob("*.rs".to_owned())), "glob")
        .unwrap()
        .unwrap();
    assert!(filter.matches("src/lib.rs"));
    assert!(filter.matches("main.rs"));
    assert!(!filter.matches("src/lib.rs.bak"));
}

#[test]
fn patterns_with_separator_match_the_whole_path() {
    let filter = path_filter(&args("glob", Value::Glob("src/*.rs".to_owned())), "glob")
        .unwrap()
        .unwrap();
    assert!(filter.matches("src/lib.rs"));
    assert!(!filter.matches("src/a/lib.rs"));
    let deep = path_filter(&args("glob", Value::Text("src/**/*.rs".to_owned())), "glob")
        .unwrap()
        .unwrap();
    assert!(deep.matches("src/a/b/lib.rs"));
}

#[test]
fn patterns_match_member_names_in_either_normalization_form() {
    let filter = |pattern: &str| {
        path_filter(&args("glob", Value::Glob(pattern.to_owned())), "glob")
            .unwrap()
            .unwrap()
    };
    let composed = filter("caf\u{e9}.txt");
    assert!(composed.matches("cafe\u{301}.txt"));
    assert!(composed.matches("docs/cafe\u{301}.txt"));
    assert!(composed.matches("caf\u{e9}.txt"));
    assert!(!composed.matches("cafe.txt"));
    let decomposed = filter("cafe\u{301}.txt");
    assert!(decomposed.matches("caf\u{e9}.txt"));
    assert!(decomposed.matches("cafe\u{301}.txt"));
    let nested = filter("r\u{e9}sum\u{e9}/*.txt");
    assert!(nested.matches("re\u{301}sume\u{301}/cv.txt"));
    assert!(!nested.matches("re\u{301}sume\u{301}/sub/cv.txt"));
}

#[test]
fn invalid_patterns_and_types_are_rejected() {
    let invalid = path_filter(&args("glob", Value::Glob("[a".to_owned())), "glob").unwrap_err();
    assert_eq!(invalid.code(), ErrorCode::InvalidValue);
    assert_eq!(invalid.found.as_deref(), Some("[a"));
    let wrong = path_filter(&args("glob", Value::Int(1)), "glob").unwrap_err();
    assert_eq!(wrong.code(), ErrorCode::Type);
    assert!(
        path_filter(&BoundArgs::new("archive.list"), "glob")
            .unwrap()
            .is_none()
    );
}

#[test]
fn limit_errors_carry_the_limit_and_values() {
    let error = archive_error(
        &ArchiveError::Limit {
            limit: LimitKind::Ratio,
            allowed: 1000,
            actual: 5000,
        },
        &abs("/data/bomb.zip"),
    );
    assert_eq!(error.code(), ErrorCode::Limit);
    assert_eq!(error.details.get("limit"), Some(&Json::from("ratio")));
    assert_eq!(error.expected, Some(Json::from(1000)));
    assert_eq!(error.actual, Some(Json::from(5000)));
}

#[test]
fn carried_errors_replace_the_library_error() {
    let mut carried = Carried::default();
    let stopped = carried.stop(Error::new(ErrorCode::Cancelled, "cancelled"));
    let archive = abs("/data/a.zip");
    assert_eq!(
        carried.resolve(&stopped, &archive).code(),
        ErrorCode::Cancelled
    );
    assert_eq!(carried.resolve(&stopped, &archive).code(), ErrorCode::Io);
}

#[test]
fn effect_codes_are_listed_once_in_order_of_appearance() {
    let test = TestContext::new();
    let tx = test.journal().begin(begin_request("archive.extract"));
    let notable = [
        NotableEntry::new(Notable::ArchivePathEscape),
        NotableEntry::new(Notable::SpecialFile),
        NotableEntry::new(Notable::ArchivePathEscape),
    ];
    let output = effect_output("archive.extract", &*tx, &[], &notable, &[("files", 0)]);
    let record = StageInput::from(output)
        .into_records()
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let effect = Effect::try_from(record).unwrap();
    assert_eq!(
        effect.notable,
        Some(vec![
            Notable::ArchivePathEscape.as_str().to_owned(),
            Notable::SpecialFile.as_str().to_owned()
        ])
    );
    assert_eq!(effect.targets, Some(0));
    assert_eq!(effect.kind, "archive.extract");
}

#[test]
fn member_paths_use_the_archive_scheme() {
    let archive = abs("/srv/a.zip");
    assert_eq!(
        member_path(&archive, "dir/file"),
        format!("archive:{}!/dir/file", archive.to_language_string())
    );
}

#[test]
fn enumeration_and_flag_values_are_read() {
    let given = args("on_conflict", Value::Enum("skip".to_owned()));
    assert_eq!(choice(&given, "on_conflict").unwrap(), Some("skip"));
    assert_eq!(choice(&given, "other").unwrap(), None);
    assert_eq!(
        choice(&args("on_conflict", Value::Int(1)), "on_conflict")
            .unwrap_err()
            .code(),
        ErrorCode::Type
    );
    assert!(flag(&given, "allow_outside", true).unwrap());
    assert_eq!(
        unknown_value("format", "rar", &["zip"]).code(),
        ErrorCode::UnknownValue
    );
    assert_eq!(
        missing_state("archive.extract").code(),
        ErrorCode::StageFailed
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
