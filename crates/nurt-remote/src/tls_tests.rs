// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-remote/src/tls_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tls_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::io::Cursor;

use super::*;

#[test]
fn splits_an_address_into_host_port_and_path() {
    assert_eq!(
        split_url("https://host:5986/wsman").unwrap(),
        (
            "host".to_owned(),
            5986,
            "/wsman".to_owned(),
            "host:5986".to_owned()
        )
    );
    assert_eq!(
        split_url("https://[fe80::1]:5986/wsman").unwrap(),
        (
            "fe80::1".to_owned(),
            5986,
            "/wsman".to_owned(),
            "[fe80::1]:5986".to_owned()
        )
    );
    assert_eq!(split_url("https://h").unwrap().1, 443);
    assert!(split_url("http://h/x").is_err());
    assert!(split_url("https://h:x/").is_err());
}

#[test]
fn reads_a_body_with_a_length() {
    let text = "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: 5\r\n\r\nhelloEXTRA";
    let (reply, keep) = read_reply(&mut Cursor::new(text.as_bytes())).unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "hello");
    assert!(keep);
    assert!(reply.headers.iter().any(|(name, _)| name == "content-type"));
}

#[test]
fn reads_a_chunked_body() {
    let text =
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=1\r\nde\r\n0\r\n\r\n";
    let (reply, keep) = read_reply(&mut Cursor::new(text.as_bytes())).unwrap();
    assert_eq!(reply.body, "abcde");
    assert!(keep);
}

#[test]
fn a_challenge_without_a_body_keeps_its_headers() {
    let text = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Negotiate TlRMTVNTUAA=\r\nContent-Length: 0\r\n\r\n";
    let (reply, _) = read_reply(&mut Cursor::new(text.as_bytes())).unwrap();
    assert_eq!(reply.status, 401);
    assert_eq!(reply.headers[0].0, "www-authenticate");
    assert!(reply.body.is_empty());
}

#[test]
fn a_closed_connection_and_a_body_without_a_length_end_the_reuse() {
    let closed = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx";
    assert!(!read_reply(&mut Cursor::new(closed.as_bytes())).unwrap().1);
    let open_ended = "HTTP/1.1 200 OK\r\n\r\nuntil the end";
    let (reply, keep) = read_reply(&mut Cursor::new(open_ended.as_bytes())).unwrap();
    assert_eq!(reply.body, "until the end");
    assert!(!keep);
}

#[test]
fn refuses_a_status_line_that_is_not_valid() {
    assert!(read_reply(&mut Cursor::new(b"garbage\r\n\r\n".as_slice())).is_err());
    assert!(
        read_reply(&mut Cursor::new(
            b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nab".as_slice()
        ))
        .is_err()
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
