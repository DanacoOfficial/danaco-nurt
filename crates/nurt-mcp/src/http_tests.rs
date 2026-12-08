// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-mcp/src/http_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (http_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::net::SocketAddr;

use super::{
    LOOPBACK_HOSTS, LOOPBACK_ORIGINS, McpHttpOptions, bearer_credentials, non_empty_token,
    same_token,
};

#[test]
fn bearer_scheme_is_matched_without_regard_to_case() {
    assert_eq!(bearer_credentials(b"Bearer abc"), Some(&b"abc"[..]));
    assert_eq!(bearer_credentials(b"bearer abc"), Some(&b"abc"[..]));
    assert_eq!(bearer_credentials(b"BEARER abc"), Some(&b"abc"[..]));
    assert_eq!(bearer_credentials(b"Basic abc"), None);
    assert_eq!(bearer_credentials(b"Bearer"), None);
}

#[test]
fn tokens_match_only_when_equal() {
    assert!(same_token(b"secret", b"secret"));
    assert!(!same_token(b"secret", b"secreT"));
    assert!(!same_token(b"secret", b"secret2"));
}

#[test]
fn remote_address_requires_explicit_permission() {
    let remote: SocketAddr = "0.0.0.0:8080".parse().unwrap();
    let options = McpHttpOptions::new(0);
    assert!(options.validate(remote).is_err());
    assert!(options.clone().allow_remote(true).validate(remote).is_ok());
    assert!(options.validate(options.address).is_ok());
    assert!(
        McpHttpOptions::new(0)
            .with_bearer_token(" ")
            .validate("127.0.0.1:1".parse().unwrap())
            .is_err()
    );
}

#[test]
fn transport_accepts_loopback_the_listener_and_listed_names() {
    let options = McpHttpOptions::new(0)
        .with_allowed_host("example.com")
        .with_allowed_origin("https://example.com:443");
    let config = options.transport_config("192.0.2.7:8080".parse().unwrap());
    let mut hosts: Vec<&str> = LOOPBACK_HOSTS.to_vec();
    hosts.extend(["192.0.2.7", "example.com"]);
    assert_eq!(config.allowed_hosts, hosts);
    let mut origins: Vec<&str> = LOOPBACK_ORIGINS.to_vec();
    origins.push("https://example.com:443");
    assert_eq!(config.allowed_origins, origins);

    let unspecified = options.transport_config("0.0.0.0:8080".parse().unwrap());
    assert!(
        !unspecified
            .allowed_hosts
            .iter()
            .any(|host| host == "0.0.0.0")
    );
}

#[test]
fn options_listen_on_the_loopback_address_and_collect_the_allowed_names() {
    let options = McpHttpOptions::new(8765);
    assert_eq!(
        options.address,
        "127.0.0.1:8765".parse::<SocketAddr>().unwrap()
    );
    assert!(!options.allow_remote);
    assert!(options.allowed_hosts.is_empty() && options.allowed_origins.is_empty());
    assert_eq!(options.bearer_token, None);
    let address: SocketAddr = "[::1]:9000".parse().unwrap();
    let options = options
        .with_address(address)
        .allow_remote(true)
        .with_allowed_host("a.example.com")
        .with_allowed_host("b.example.com:8443")
        .with_allowed_origin("https://a.example.com:*")
        .with_bearer_token("t");
    assert_eq!(options.address, address);
    assert!(options.allow_remote);
    assert_eq!(
        options.allowed_hosts,
        ["a.example.com", "b.example.com:8443"]
    );
    assert_eq!(options.allowed_origins, ["https://a.example.com:*"]);
    assert_eq!(options.bearer_token.as_deref(), Some("t"));
}

#[test]
fn loopback_addresses_of_both_families_need_no_permission() {
    let options = McpHttpOptions::new(0);
    for address in ["127.0.0.1:1", "127.9.9.9:1", "[::1]:1"] {
        assert!(
            options.validate(address.parse().unwrap()).is_ok(),
            "{address}"
        );
    }
    for address in ["192.0.2.1:1", "[2001:db8::1]:1", "0.0.0.0:1", "[::]:1"] {
        assert!(
            options.validate(address.parse().unwrap()).is_err(),
            "{address}"
        );
    }
}

#[test]
fn a_token_of_white_space_only_is_not_a_token() {
    assert_eq!(non_empty_token(" \t\n"), None);
    assert_eq!(non_empty_token(""), None);
    assert_eq!(
        non_empty_token("  t\u{142}  \n").as_deref(),
        Some("t\u{142}")
    );
}

#[test]
fn tokens_of_different_lengths_or_with_one_changed_byte_do_not_match() {
    assert!(same_token(b"", b""));
    assert!(!same_token(b"", b"a"));
    assert!(!same_token(b"a", b""));
    assert!(!same_token(b"abc", b"abd"));
    assert!(!same_token(b"abc", b"Abc"));
    assert!(same_token("t\u{142}".as_bytes(), "t\u{142}".as_bytes()));
}

#[test]
fn a_listener_address_in_the_loopback_range_is_added_to_the_hosts() {
    let config = McpHttpOptions::new(0).transport_config("[::1]:8080".parse().unwrap());
    assert!(config.allowed_hosts.iter().any(|host| host == "::1"));
    let config = McpHttpOptions::new(0).transport_config("[::]:8080".parse().unwrap());
    assert!(!config.allowed_hosts.iter().any(|host| host == "::"));
}

#[test]
fn debug_output_hides_the_token() {
    let options = McpHttpOptions::new(8080).with_bearer_token("secret");
    let text = format!("{options:?}");
    assert!(!text.contains("secret"));
    assert!(text.contains("<redacted>"));
}

#[test]
fn token_is_read_from_a_file_without_white_space() {
    let directory = std::env::temp_dir().join(format!("nurt-mcp-token-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("token");
    std::fs::write(&path, "  abc123\n").unwrap();
    let options = McpHttpOptions::new(0)
        .with_bearer_token_file(&path)
        .unwrap();
    assert_eq!(options.bearer_token.as_deref(), Some("abc123"));
    std::fs::write(&path, "\n").unwrap();
    assert!(
        McpHttpOptions::new(0)
            .with_bearer_token_file(&path)
            .is_err()
    );
    assert!(
        McpHttpOptions::new(0)
            .with_bearer_token_file(directory.join("missing"))
            .is_err()
    );
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn missing_environment_token_is_rejected() {
    let result =
        McpHttpOptions::new(0).with_bearer_token_env("NURT_MCP_TEST_TOKEN_THAT_IS_NEVER_SET");
    assert!(result.is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
