// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/common/etag_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (etag_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_testkit::ctx::TestContext;

use nurt_contracts::fs::FileId;

use super::*;
use crate::common::fixture::{abs, with_file};

fn tag(modified_ns: i64, hash: Option<ContentHash>) -> Etag {
    Etag {
        size: 1024,
        modified_ns,
        file_id: FileId {
            volume: 0xfd01,
            low: 42,
            high: 7,
        },
        hash,
    }
}

#[test]
fn text_form_round_trips_negative_times_and_hashes() {
    let hash = ContentHash([0xab; 32]);
    for etag in [
        tag(-1, None),
        tag(i64::MIN, Some(hash)),
        tag(i64::MAX, None),
    ] {
        assert_eq!(parse_etag(&etag_text(&etag)).unwrap(), etag);
    }
    let text = etag_text(&tag(0, Some(hash)));
    assert!(text.ends_with(&format!("-{hash}")));
}

#[test]
fn malformed_text_is_rejected() {
    for text in [
        "",
        "1-2-3-4",
        "1-2-3-4-x",
        "1-2-3--5",
        "+1-2-3-4-5",
        "1-2-3-4-5-sha256:00",
        "1-2-3-4-5-sha256:0000000000000000000000000000000000000000000000000000000000000000-6",
        "10000000000000000-0-0-0-0",
    ] {
        let error = parse_etag(text).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{text}");
        assert_eq!(error.problem.as_deref(), Some("etag_syntax"));
    }
}

#[test]
fn observation_reports_present_and_absent_targets() {
    let (test, path) = with_file("/data/a.txt", b"abc");
    let observed = observe(test.fs().as_ref(), &path).unwrap();
    assert!(observed.exists());
    assert_eq!(observed.meta().map(|meta| meta.size), Some(3));
    let tag = observed.etag().unwrap();
    assert_eq!(observed.expectation(), Expect::Etag(tag));

    let missing = observe(test.fs().as_ref(), &abs("/data/b.txt")).unwrap();
    assert_eq!(missing, Observed::Absent);
    assert!(!missing.exists());
    assert_eq!(missing.etag(), None);
    assert_eq!(missing.expectation(), Expect::Absent);
}

#[test]
fn observation_propagates_other_failures() {
    let (test, path) = with_file("/data/a.txt", b"abc");
    let inner = path.join_name("inner").unwrap();
    let error = observe(test.fs().as_ref(), &inner).unwrap_err();
    assert_ne!(error.code(), ErrorCode::NotFound);
}

#[test]
fn if_match_passes_for_the_observed_tag() {
    let (test, path) = with_file("/data/a.txt", b"abc");
    let observed = observe(test.fs().as_ref(), &path).unwrap();
    let current = observed.etag().unwrap();
    check_if_match(&path, &observed, Some(&current)).unwrap();
    check_if_match(&path, &observed, None).unwrap();
    check_if_match(&path, &Observed::Absent, None).unwrap();
}

#[test]
fn if_match_fails_with_stale_for_changed_or_missing_targets() {
    let test = TestContext::new();
    let path = abs("/data/a.txt");
    test.fs().write_file(&path, b"abc").unwrap();
    let before = observe(test.fs().as_ref(), &path).unwrap().etag().unwrap();
    test.fs().write_file(&path, b"abcdef").unwrap();
    let after = observe(test.fs().as_ref(), &path).unwrap();

    let changed = check_if_match(&path, &after, Some(&before)).unwrap_err();
    assert_eq!(changed.code(), ErrorCode::Stale);
    assert_eq!(changed.expected, Some(Json::from(etag_text(&before))));
    assert_eq!(
        changed.actual,
        Some(Json::from(etag_text(&after.etag().unwrap())))
    );
    assert_eq!(
        changed.details.get("path"),
        Some(&Json::from(path.to_language_string()))
    );

    let missing = check_if_match(&path, &Observed::Absent, Some(&before)).unwrap_err();
    assert_eq!(missing.code(), ErrorCode::Stale);
    assert_eq!(missing.actual, Some(Json::Null));
    assert!(missing.message.contains("no longer exists"));
}

#[test]
fn hashed_check_rejects_a_tag_with_the_same_stat_and_another_hash() {
    let (test, path) = with_file("/data/a.txt", b"abc");
    let observed = observe(test.fs().as_ref(), &path).unwrap();
    let stat_only = observed.etag().unwrap();
    let real = test.fs().content_hash(&path).unwrap();
    let forged = Etag {
        hash: Some(ContentHash([0xab; 32])),
        ..stat_only.clone()
    };
    assert_ne!(forged.hash, Some(real));

    check_if_match(&path, &observed, Some(&forged)).unwrap();
    let stale =
        check_if_match_hashed(test.fs().as_ref(), &path, &observed, Some(&forged)).unwrap_err();
    assert_eq!(stale.code(), ErrorCode::Stale);

    let genuine = Etag {
        hash: Some(real),
        ..stat_only.clone()
    };
    check_if_match_hashed(test.fs().as_ref(), &path, &observed, Some(&genuine)).unwrap();
    check_if_match_hashed(test.fs().as_ref(), &path, &observed, Some(&stat_only)).unwrap();
    check_if_match_hashed(test.fs().as_ref(), &path, &observed, None).unwrap();
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
