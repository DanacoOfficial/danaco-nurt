// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/src/serve/tests/mapping.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (mapping).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn fields(pairs: &[(&str, Value)]) -> Fields {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}

fn peer() -> SocketAddr {
    "192.0.2.7:5000".parse().unwrap()
}

fn request(text: &[u8]) -> Request {
    let mut input = text;
    super::super::http_wire::read_request(&mut input, 1000).unwrap()
}

#[test]
fn a_request_becomes_a_record_with_its_json_body() {
    let request = request(
            b"POST /api/items?id=7&id=8&name=a+b HTTP/1.1\r\nContent-Type: application/json\r\nX-A: 1\r\nX-A: 2\r\nContent-Length: 10\r\n\r\n{\"n\": [1]}",
        );
    let record = request_record(&request, peer(), true);
    assert_eq!(record.kind, RecordKind::ServeRequest);
    assert_eq!(record.get("method"), Some(&Value::Text("POST".to_owned())));
    assert_eq!(
        record.get("path"),
        Some(&Value::Text("/api/items".to_owned()))
    );
    let query = record.get("query").and_then(Value::as_map).unwrap();
    assert_eq!(query.get("id"), Some(&Value::Text("8".to_owned())));
    assert_eq!(query.get("name"), Some(&Value::Text("a b".to_owned())));
    let headers = record.get("headers").and_then(Value::as_map).unwrap();
    assert_eq!(headers.get("x-a"), Some(&Value::Text("1, 2".to_owned())));
    assert_eq!(
        record.get("json").map(Value::to_plain_json),
        Some(serde_json::json!({"n": [1]}))
    );
    assert_eq!(
        record.get("remote"),
        Some(&Value::Text("192.0.2.7".to_owned()))
    );
    assert_eq!(record.get("secure"), Some(&Value::Bool(true)));
    assert_eq!(record.get("size"), Some(&Value::Int(10)));
}

#[test]
fn a_body_that_is_not_text_or_json_gives_null_fields() {
    let request = request(b"POST /p HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: 3\r\n\r\n\xff\xfe\xfd");
    let record = request_record(&request, peer(), false);
    assert_eq!(record.get("body"), Some(&Value::Null));
    assert_eq!(record.get("json"), Some(&Value::Null));
}

#[test]
fn a_message_becomes_a_record_in_text_or_base64() {
    let text = message_record(b"hello", false, "/ws", peer(), 3);
    assert_eq!(text.kind, RecordKind::ServeMessage);
    assert_eq!(text.get("type"), Some(&Value::Text("text".to_owned())));
    assert_eq!(text.get("data"), Some(&Value::Text("hello".to_owned())));
    assert_eq!(text.get("connection"), Some(&Value::Int(3)));
    let binary = message_record(&[0, 1, 2], true, "/ws", peer(), 3);
    assert_eq!(binary.get("type"), Some(&Value::Text("binary".to_owned())));
    assert_eq!(binary.get("data"), Some(&Value::Text("AAEC".to_owned())));
}

#[test]
fn fields_describe_a_response() {
    let response = response_from_fields(
        &fields(&[
            ("status", Value::Int(201)),
            ("json", Value::Map(fields(&[("ok", Value::Bool(true))]))),
            (
                "headers",
                Value::Map(fields(&[
                    ("X-Id", Value::Int(5)),
                    ("X-Flag", Value::Bool(true)),
                ])),
            ),
        ]),
        1000,
    )
    .unwrap();
    assert_eq!(response.status, 201);
    assert_eq!(response.bytes(), b"{\"ok\":true}");
    let header = |name: &str| {
        response
            .headers
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(header("Content-Type"), Some("application/json"));
    assert_eq!(header("X-Id"), Some("5"));
    assert_eq!(header("X-Flag"), Some("true"));
}

#[test]
fn a_location_is_a_redirect_and_a_body_is_text_or_bytes() {
    let redirect = response_from_fields(
        &fields(&[("location", Value::Text("/next".to_owned()))]),
        10,
    )
    .unwrap();
    assert_eq!(redirect.status, 302);
    assert!(
        redirect
            .headers
            .contains(&("Location".to_owned(), "/next".to_owned()))
    );
    let text = response_from_fields(
        &fields(&[
            ("body", Value::Text("hi".to_owned())),
            ("content_type", Value::Text("text/plain".to_owned())),
        ]),
        10,
    )
    .unwrap();
    assert_eq!(text.bytes(), b"hi");
    assert_eq!(text.status, 200);
}

#[test]
fn a_description_that_cannot_be_a_response_is_refused_with_the_reason() {
    let cases: Vec<(Fields, &str)> = vec![
        (fields(&[("status", Value::Int(99))]), "from 200 to 599"),
        (
            fields(&[("status", Value::Text("ok".to_owned()))]),
            "integer",
        ),
        (
            fields(&[
                ("body", Value::Text("a".to_owned())),
                ("json", Value::Int(1)),
            ]),
            "one of",
        ),
        (fields(&[("body", Value::Int(1))]), "text or bytes"),
        (
            fields(&[("body", Value::Text("0123456789ab".to_owned()))]),
            "larger",
        ),
        (
            fields(&[("file", Value::Path("relative".to_owned()))]),
            "absolute",
        ),
        (fields(&[("headers", Value::Int(1))]), "map"),
        (
            fields(&[(
                "headers",
                Value::Map(fields(&[("X-A", Value::Text("a\r\nB: c".to_owned()))])),
            )]),
            "not a valid header",
        ),
    ];
    for (description, reason) in cases {
        let error = response_from_fields(&description, 10)
            .map(|_| ())
            .unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn a_file_in_a_description_is_streamed_with_its_type() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    std::fs::write(&path, "[1,2]").unwrap();
    let response = response_from_fields(
        &fields(&[(
            "file",
            Value::Path(path.to_string_lossy().replace('\\', "/")),
        )]),
        1,
    )
    .unwrap();
    assert_eq!(response.body.len(), 5);
    assert!(
        response
            .headers
            .contains(&("Content-Type".to_owned(), "application/json".to_owned()))
    );
}

#[test]
fn records_become_a_response() {
    assert_eq!(response_from_records(&[], 100).unwrap().status, 404);
    let described = Record::new(RecordKind::Map)
        .with("status", Value::Int(202))
        .with("body", Value::Text("later".to_owned()));
    let response = response_from_records(&[described], 100).unwrap();
    assert_eq!(response.status, 202);
    assert_eq!(response.bytes(), b"later");
    let plain = Record::new(RecordKind::Map).with("name", Value::Text("a".to_owned()));
    let array = response_from_records(&[plain.clone(), plain], 100).unwrap();
    assert_eq!(array.status, 200);
    assert_eq!(array.bytes(), b"[{\"name\":\"a\"},{\"name\":\"a\"}]");
    let wrong = Record::new(RecordKind::Map).with("status", Value::Int(1));
    assert!(
        response_from_records(&[wrong], 100)
            .unwrap_err()
            .contains("`status` must be from 200 to 599")
    );
    let large = Record::new(RecordKind::Map).with("name", Value::Text("a".repeat(100)));
    assert!(
        response_from_records(&[large], 10)
            .unwrap_err()
            .contains("larger than 10 bytes")
    );
}

#[test]
fn records_become_messages() {
    let text = Record::new(RecordKind::Map).with("text", Value::Text("hi".to_owned()));
    let json = Record::new(RecordKind::Map).with("json", Value::Int(5));
    let binary = Record::new(RecordKind::Map).with("binary", Value::Text("AAEC".to_owned()));
    let plain = Record::new(RecordKind::Map).with("n", Value::Int(1));
    let close = Record::new(RecordKind::Map)
        .with("close", Value::Bool(true))
        .with("code", Value::Int(4000))
        .with("reason", Value::Text("done".to_owned()));
    let after = Record::new(RecordKind::Map).with("text", Value::Text("lost".to_owned()));
    assert_eq!(
        ws_outputs(&[text, json, binary, plain, close, after], 100),
        [
            WsOut::Text("hi".to_owned()),
            WsOut::Text("5".to_owned()),
            WsOut::Binary(vec![0, 1, 2]),
            WsOut::Text("{\"n\":1}".to_owned()),
            WsOut::Close(4000, "done".to_owned()),
        ]
    );
}

#[test]
fn a_reply_above_the_limit_and_a_bad_close_code_are_handled() {
    let long = Record::new(RecordKind::Map).with("text", Value::Text("a".repeat(20)));
    assert_eq!(
        ws_outputs(&[long], 10),
        [WsOut::Close(
            1009,
            "the reply is larger than the limit".to_owned()
        )]
    );
    let close = Record::new(RecordKind::Map)
        .with("close", Value::Bool(true))
        .with("code", Value::Int(1005));
    assert_eq!(
        ws_outputs(&[close], 10),
        [WsOut::Close(1000, String::new())]
    );
    let bad = Record::new(RecordKind::Map).with("binary", Value::Text("***".to_owned()));
    assert!(matches!(ws_outputs(&[bad], 10)[0], WsOut::Close(1011, _)));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
