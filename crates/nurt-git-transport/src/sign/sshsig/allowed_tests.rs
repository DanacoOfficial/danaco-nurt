// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/sign/sshsig/allowed_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (allowed_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::super::fixtures::{PUBLIC, private_key};
use super::*;
use ssh_key::PrivateKey;
use ssh_key::private::{Ed25519Keypair, KeypairData};

/// 2026-01-01T00:00:00Z.
const AT: i64 = 1_767_225_600;
const HOUR: i32 = 3600;

fn other_public() -> String {
    PrivateKey::new(
        KeypairData::from(Ed25519Keypair::from_seed(&[8; 32])),
        "other@example.test",
    )
    .expect("key")
    .public_key()
    .to_openssh()
    .expect("encode")
}

fn find(content: &str, at: Option<i64>, offset: i32) -> Option<String> {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("allowed_signers");
    std::fs::write(&path, content).expect("write");
    find_principal(&path, private_key().public_key(), at, offset).expect("read")
}

#[test]
fn finds_principals_of_first_matching_key() {
    let content = format!(
        "# team keys\n\nother@example.test {}\n\"a@example.test,b@example.test\" {PUBLIC}\nlate@example.test {PUBLIC}\n",
        other_public()
    );
    assert_eq!(
        find(&content, Some(AT), 0).as_deref(),
        Some("a@example.test,b@example.test")
    );
    assert_eq!(
        find(
            &format!("other@example.test {}\n", other_public()),
            Some(AT),
            0
        ),
        None
    );
}

#[test]
fn applies_namespace_patterns() {
    for (namespaces, accepted) in [
        ("git", true),
        ("file,git", true),
        ("g?t", true),
        ("*", true),
        ("!git,*", false),
        ("file", false),
    ] {
        let content = format!("tester@example.test namespaces=\"{namespaces}\" {PUBLIC}\n");
        assert_eq!(
            find(&content, Some(AT), 0).is_some(),
            accepted,
            "{namespaces}"
        );
    }
}

#[test]
fn applies_validity_period_in_utc_and_local_time() {
    let line = |options: &str| format!("tester@example.test {options} {PUBLIC}\n");
    assert!(find(&line("valid-after=\"20260101\""), Some(AT), HOUR).is_some());
    assert!(find(&line("valid-after=\"20260101010001Z\""), Some(AT), 0).is_none());
    assert!(find(&line("valid-before=\"20251231Z\""), Some(AT), 0).is_none());
    assert!(find(&line("valid-before=\"20251231Z\""), None, 0).is_some());
    assert!(
        find(
            &line("namespaces=\"git\",valid-before=\"202601010000Z\""),
            Some(AT),
            0
        )
        .is_some()
    );
}

#[test]
fn skips_certificate_authorities_and_malformed_lines() {
    let content = format!(
        "ca@example.test cert-authority {PUBLIC}\nbad@example.test unknown-option {PUBLIC}\ndate@example.test valid-after=\"2026\" {PUBLIC}\nlonely\n"
    );
    assert_eq!(find(&content, Some(AT), 0), None);
}

#[test]
fn treats_missing_files_as_empty_and_unreadable_ones_as_errors() {
    let dir = tempfile::tempdir().expect("tempdir");
    let public = private_key().public_key().clone();
    let absent = dir.path().join("absent");
    assert_eq!(
        find_principal(&absent, &public, None, 0).expect("missing"),
        None
    );
    assert!(!is_revoked(&absent, &public).expect("missing"));
    let error = find_principal(dir.path(), &public, None, 0).expect_err("directory");
    assert_eq!(error.code().as_str(), "E_IO");
}

#[test]
fn finds_revoked_keys() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("revoked");
    let public = private_key().public_key().clone();
    std::fs::write(&path, format!("# revoked\n{}\n", other_public())).expect("write");
    assert!(!is_revoked(&path, &public).expect("read"));
    std::fs::write(&path, format!("not a key\n{PUBLIC}\n")).expect("write");
    assert!(is_revoked(&path, &public).expect("read"));
}

#[test]
fn parses_allowed_signer_times() {
    assert_eq!(parse_time("20260101", 0), Some(AT));
    assert_eq!(parse_time("20260101Z", HOUR), Some(AT));
    assert_eq!(parse_time("20260101", HOUR), Some(AT - i64::from(HOUR)));
    assert_eq!(parse_time("202601010130Z", 0), Some(AT + 5400));
    assert_eq!(parse_time("20260101000059z", 0), Some(AT + 59));
    assert_eq!(parse_time("20261301", 0), None);
    assert_eq!(parse_time("2026010", 0), None);
    assert_eq!(parse_time("2026-01-01", 0), None);
}

#[test]
fn splits_tokens_outside_quotes() {
    assert_eq!(next_token("\"a b\" rest"), Some(("\"a b\"", " rest")));
    assert_eq!(next_token("single"), Some(("single", "")));
    assert_eq!(next_token(""), None);
    assert_eq!(split_unquoted("a,\"b,c\",d", ','), ["a", "\"b,c\"", "d"]);
    assert_eq!(unquote("\"x\""), "x");
    assert_eq!(unquote("\"x"), "\"x");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
