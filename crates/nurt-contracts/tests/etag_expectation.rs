// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-contracts/tests/etag_expectation.rs
// Responsibility:   Text form of entity tags and the expectation of `if_match`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text form of entity tags and the expectation of `if_match`: both forms
//! that records carry are parsed, and a tag compares as it was issued.

use nurt_contracts::fs::{ContentHash, Etag, EtagExpectation, FileId};

fn tag(hash: Option<ContentHash>) -> Etag {
    Etag {
        size: 75,
        modified_ns: 1_700_000_000_123_456_789,
        file_id: FileId {
            volume: 0x389,
            low: 0x5e0_6f99,
            high: 0,
        },
        hash,
    }
}

#[test]
fn the_text_form_round_trips_with_and_without_a_hash() {
    let hash = ContentHash([0xab; 32]);
    for original in [tag(None), tag(Some(hash))] {
        assert_eq!(Etag::parse_text(&original.to_text()), Some(original));
    }
    assert!(tag(None).to_text().starts_with("4b-"));
}

#[test]
fn malformed_text_is_not_an_etag() {
    for text in [
        "",
        "4b",
        "4b-1-2-3",
        "zz-1-2-3-4",
        "1-2-3-4-5-sha256:00",
        "W/\"1\"",
    ] {
        assert_eq!(Etag::parse_text(text), None, "{text}");
        assert_eq!(EtagExpectation::parse(text), None, "{text}");
    }
}

#[test]
fn an_expectation_is_a_full_tag_or_a_content_hash() {
    let hash = ContentHash([7; 32]);
    assert_eq!(
        EtagExpectation::parse(&hash.to_string()),
        Some(EtagExpectation::Hash(hash))
    );
    assert_eq!(
        EtagExpectation::parse(&tag(None).to_text()),
        Some(EtagExpectation::Tag(tag(None)))
    );
}

#[test]
fn the_first_digits_of_a_hash_are_an_expectation_as_the_reports_show_them() {
    let hash = ContentHash([0x4f; 32]);
    let shown = &hash.to_string()[ContentHash::PREFIX.len()..][..8];
    for text in [shown.to_owned(), format!("sha256:{}", shown.to_uppercase())] {
        let expected = EtagExpectation::parse(&text).unwrap();
        assert!(expected.needs_hash(), "{text}");
        assert!(expected.matches(&tag(Some(hash))), "{text}");
        assert!(
            !expected.matches(&tag(Some(ContentHash([1; 32])))),
            "{text}"
        );
        assert!(!expected.matches(&tag(None)), "{text}");
    }
    assert_eq!(EtagExpectation::parse(&shown[..7]), None);
    assert_eq!(EtagExpectation::parse("4f4f4f4g"), None);
}

#[test]
fn a_weak_tag_matches_the_state_it_was_issued_for() {
    let hash = ContentHash([9; 32]);
    let expected = EtagExpectation::Tag(tag(None));
    assert!(expected.matches(&tag(None)));
    assert!(expected.matches(&tag(Some(hash))));
    let mut later = tag(Some(hash));
    later.modified_ns += 1;
    assert!(!expected.matches(&later));
}

#[test]
fn a_hash_expectation_needs_the_hash_of_the_actual_state() {
    let hash = ContentHash([9; 32]);
    let expected = EtagExpectation::Hash(hash);
    assert!(expected.matches(&tag(Some(hash))));
    assert!(!expected.matches(&tag(None)));
    assert!(!expected.matches(&tag(Some(ContentHash([1; 32])))));
}

#[test]
fn the_actual_state_is_shown_in_the_form_of_the_expectation() {
    let hash = ContentHash([9; 32]);
    let actual = tag(Some(hash));
    assert_eq!(
        EtagExpectation::Hash(ContentHash([1; 32])).render_actual(&actual),
        hash.to_string()
    );
    assert_eq!(
        EtagExpectation::Tag(tag(None)).render_actual(&actual),
        tag(None).to_text()
    );
    assert_eq!(
        EtagExpectation::Tag(tag(Some(ContentHash([3; 32])))).render_actual(&actual),
        actual.to_text()
    );
    assert_eq!(
        EtagExpectation::Hash(hash).render_actual(&tag(None)),
        tag(None).to_text()
    );
}
