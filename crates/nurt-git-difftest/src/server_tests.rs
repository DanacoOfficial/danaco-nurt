// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-difftest/src/server_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (server_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn parse(text: &[u8]) -> io::Result<Request> {
    read_request(&mut BufReader::new(text))
}

#[test]
fn reads_a_request_with_a_length_and_a_query() {
    let request = parse(
            b"POST /a/up.git/git-upload-pack?x=1 HTTP/1.1\r\nContent-Type: application/x-git-upload-pack-request\r\nGit-Protocol: version=2\r\nContent-Length: 4\r\n\r\nbodyrest",
        )
        .unwrap();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/a/up.git/git-upload-pack");
    assert_eq!(request.query, "x=1");
    assert_eq!(request.headers["git-protocol"], "version=2");
    assert_eq!(request.body, b"body");
}

#[test]
fn decodes_chunked_bodies() {
    let request = parse(
            b"POST /r HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n4;ext=1\r\nabcd\r\n2\r\nef\r\n0\r\nTrailer: x\r\n\r\n",
        )
        .unwrap();
    assert_eq!(request.body, b"abcdef");
    assert!(parse(b"POST /r HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n").is_err());
}

#[test]
fn rejects_malformed_requests() {
    assert!(parse(b"").is_err());
    assert!(parse(b"GET\r\n\r\n").is_err());
    assert!(parse(b"GET / HTTP/1.1\r\nbroken\r\n\r\n").is_err());
    assert!(parse(b"GET / HTTP/1.1\r\nContent-Length: x\r\n\r\n").is_err());
    assert!(parse(b"POST / HTTP/1.1\r\nContent-Length: 9\r\n\r\nshort").is_err());
}

#[test]
fn refuses_bodies_above_the_limit_before_allocating_them() {
    let declared = format!(
        "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY + 1
    );
    let error = parse(declared.as_bytes()).unwrap_err();
    assert!(error.to_string().contains("too large"), "{error}");
    let chunk = format!(
        "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n",
        MAX_BODY + 1
    );
    assert!(
        parse(chunk.as_bytes())
            .unwrap_err()
            .to_string()
            .contains("too large")
    );
}

#[test]
fn converts_cgi_output_to_a_response() {
    let response =
        cgi_response(b"Status: 404 Not Found\r\nContent-Type: text/plain\r\n\r\nmissing");
    assert_eq!(response.status, "404 Not Found");
    assert_eq!(
        response.headers,
        vec![("Content-Type".to_owned(), "text/plain".to_owned())]
    );
    assert_eq!(response.body, b"missing");
    let plain = cgi_response(b"Content-Type: x\n\n\r\n\r\nbody");
    assert_eq!(plain.status, "200 OK");
    assert_eq!(plain.body, b"\r\n\r\nbody");
    assert_eq!(cgi_response(b"no head").body, b"no head");
}

#[test]
fn writes_responses_with_length_and_close() {
    let mut out = Vec::new();
    Response::plain("200 OK", "hi").write_to(&mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(text.contains("Content-Length: 2\r\nConnection: close\r\n\r\nhi"));
}

#[test]
fn decodes_percent_escapes() {
    assert_eq!(percent_decode("/a%20b/%7Ex"), "/a b/~x");
    assert_eq!(percent_decode("/bad%zz%4"), "/bad%zz%4");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
