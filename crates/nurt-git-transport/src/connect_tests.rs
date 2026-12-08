// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/connect_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (connect_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use bstr::ByteSlice;

use super::*;

fn options() -> TransportOptions {
    TransportOptions::new(HttpSettings::default())
}

fn parse_config(text: &str) -> gix::config::File {
    gix::config::File::from_bytes_owned(
        &mut text.as_bytes().to_vec(),
        gix::config::file::Metadata::from(gix::config::Source::Local),
        gix::config::file::init::Options::default(),
    )
    .expect("valid configuration")
}

#[test]
fn longest_prefix_wins() {
    let mut rewrites = UrlRewrites::default();
    rewrites.add("https://a.example/", "work:");
    rewrites.add("https://b.example/team/", "work:team/");
    assert_eq!(
        rewrites.rewrite("work:team/x", Direction::Fetch),
        "https://b.example/team/x"
    );
    assert_eq!(
        rewrites.rewrite("work:y", Direction::Fetch),
        "https://a.example/y"
    );
    assert_eq!(rewrites.rewrite("other:z", Direction::Fetch), "other:z");
}

#[test]
fn rewrites_prefixes_with_multibyte_characters() {
    let mut rewrites = UrlRewrites::default();
    rewrites.add("https://example.com/", "zażółć:");
    assert_eq!(
        rewrites.rewrite("zażółć:żółw", Direction::Fetch),
        "https://example.com/żółw"
    );
    assert_eq!(rewrites.rewrite("zażół", Direction::Fetch), "zażół");
}

#[test]
fn push_rules_apply_only_to_pushes_and_take_precedence() {
    let mut rewrites = UrlRewrites::default();
    rewrites.add("https://mirror.example/", "https://origin.example/");
    rewrites.add_push("ssh://git@origin.example/", "https://origin.example/");
    let url = "https://origin.example/r.git";
    assert_eq!(
        rewrites.rewrite(url, Direction::Fetch),
        "https://mirror.example/r.git"
    );
    assert_eq!(
        rewrites.rewrite(url, Direction::Push),
        "ssh://git@origin.example/r.git"
    );
}

#[test]
fn push_falls_back_to_instead_of_rules() {
    let mut rewrites = UrlRewrites::default();
    rewrites.add("https://example.com/", "ex:");
    assert_eq!(
        rewrites.rewrite("ex:r", Direction::Push),
        "https://example.com/r"
    );
}

#[test]
fn rules_are_read_from_url_sections() {
    let config = parse_config(
        "[url \"https://github.com/\"]\n\tinsteadOf = gh:\n\tinsteadOf = github:\n[url \"ssh://git@github.com/\"]\n\tpushInsteadOf = https://github.com/\n",
    );
    let rewrites = UrlRewrites::from_config(&config);
    assert_eq!(
        rewrites.rewrite("github:o/r", Direction::Fetch),
        "https://github.com/o/r"
    );
    assert_eq!(
        rewrites.rewrite("https://github.com/o/r", Direction::Push),
        "ssh://git@github.com/o/r"
    );
    assert_eq!(
        rewrites.rewrite("gh:o/r", Direction::Push),
        "https://github.com/o/r"
    );
    assert!(UrlRewrites::from_config(&parse_config("")).is_empty());
}

#[test]
fn git_and_ext_addresses_are_unsupported() {
    let error = connect("git://example.com/r.git", Direction::Fetch, &options())
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::GitUnsupported);
    assert_eq!(error.problem.as_deref(), Some("unsupported_transport"));
}

#[test]
fn remote_helper_addresses_are_unsupported() {
    for address in [
        "ext::sh -c 'echo x' %S",
        "fd::17",
        "ext::ssh -o ProxyCommand=x host",
    ] {
        let error = connect(address, Direction::Fetch, &options())
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::GitUnsupported, "{address}");
        assert_eq!(error.problem.as_deref(), Some("unsupported_transport"));
    }
    let mut rewrites = UrlRewrites::default();
    rewrites.add("ext::sh -c x ", "safe:");
    let error = resolve_url(
        "safe:repo",
        Direction::Fetch,
        &options().with_rewrites(rewrites),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::GitUnsupported);
}

#[test]
fn finds_the_name_of_a_remote_helper_only_before_double_colon() {
    assert_eq!(remote_helper("ext::cmd"), Some("ext"));
    assert_eq!(remote_helper("git+x.y-z::addr"), Some("git+x.y-z"));
    assert_eq!(remote_helper("host:path"), None);
    assert_eq!(remote_helper("user@host::path"), None);
    assert_eq!(remote_helper("::x"), None);
    assert_eq!(remote_helper("https://example.com/r.git"), None);
    assert_eq!(remote_helper("/srv/repo"), None);
    assert_eq!(remote_helper(""), None);
}

#[test]
fn http_addresses_open_without_contacting_the_server() {
    let transport = connect(
        "https://example.invalid/r.git",
        Direction::Fetch,
        &options(),
    )
    .unwrap();
    assert!(transport.to_url().contains_str("example.invalid"));
}

#[test]
fn local_path_that_is_not_a_repository_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let error = connect(&dir.path().to_string_lossy(), Direction::Fetch, &options())
        .err()
        .unwrap();
    assert_eq!(error.code, ErrorCode::GitNotRepository);
}

#[test]
fn local_repository_opens_the_in_process_transport() {
    let dir = tempfile::tempdir().unwrap();
    crate::send_pack::testing::init_isolated(dir.path(), true);
    let url = format!("file://{}", dir.path().display());
    assert!(connect(&url, Direction::Fetch, &options()).is_ok());
}

#[test]
fn rewritten_address_is_parsed() {
    let mut rewrites = UrlRewrites::default();
    rewrites.add("https://example.com/", "ex:");
    let resolved = resolve_url(
        "ex:a/b.git",
        Direction::Fetch,
        &options().with_rewrites(rewrites),
    )
    .unwrap();
    assert_eq!(resolved.scheme, gix_url::Scheme::Https);
    assert_eq!(resolved.host(), Some("example.com"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
