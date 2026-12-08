// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/serve/protocol_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (protocol_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;

fn rejected_error(bytes: &[u8]) -> (Value, Value) {
    match parse_message(bytes) {
        Incoming::Rejected(reply) => (reply["id"].clone(), reply["error"].clone()),
        other => panic!("expected a rejection, got {other:?}"),
    }
}

#[test]
fn every_failure_status_has_its_own_application_code() {
    let expected = [
        (AbiStatus::Timeout, -32001),
        (AbiStatus::Cancelled, -32002),
        (AbiStatus::Arg, -32003),
        (AbiStatus::Abi, -32004),
        (AbiStatus::Io, -32005),
        (AbiStatus::Internal, -32006),
    ];
    for (status, code) in expected {
        assert_eq!(application_code(status), code);
        assert_eq!(status_for_code(code), Some(status));
    }
    assert_eq!(status_for_code(-32000), None);
    assert_eq!(status_for_code(INTERNAL_ERROR), None);
    assert_eq!(AbiStatus::ALL.len(), expected.len() + 1);
}

#[test]
fn status_errors_name_the_status() {
    let error = RpcError::status(AbiStatus::Io, "cannot read").with_data("path", json!("/x"));
    assert_eq!(
        error.to_json(),
        json!({"code": -32005, "message": "cannot read", "data": {"status": "NURT_E_IO", "path": "/x"}})
    );
    assert_eq!(
        RpcError::internal("x").to_json(),
        json!({"code": INTERNAL_ERROR, "message": "x"})
    );
    let cancelled = RpcError::cancelled(json!({"report": {}}));
    assert_eq!(cancelled.code, -32002);
    assert_eq!(cancelled.data["response"], json!({"report": {}}));
}

#[test]
fn requests_and_notifications_are_read() {
    let request = parse_message(br#"{"jsonrpc":"2.0","id":"a","method":"info","params":{}}"#);
    assert_eq!(
        request,
        Incoming::Message(Message {
            id: Some(json!("a")),
            method: "info".to_owned(),
            params: Some(json!({})),
        })
    );
    let notification = parse_message(br#"{"jsonrpc":"2.0","method":"cancel","params":null}"#);
    assert_eq!(
        notification,
        Incoming::Message(Message {
            id: None,
            method: "cancel".to_owned(),
            params: None,
        })
    );
    let null_id = parse_message(br#"{"jsonrpc":"2.0","id":null,"method":"info"}"#);
    assert!(matches!(
        null_id,
        Incoming::Message(Message {
            id: Some(Value::Null),
            ..
        })
    ));
}

#[test]
fn replies_of_the_client_are_ignored() {
    assert_eq!(
        parse_message(br#"{"jsonrpc":"2.0","id":1,"result":null}"#),
        Incoming::Ignored
    );
    assert_eq!(
        parse_message(br#"{"jsonrpc":"2.0","id":1,"error":{"code":1,"message":"x"}}"#),
        Incoming::Ignored
    );
}

#[test]
fn invalid_messages_are_rejected_with_their_code() {
    let (id, error) = rejected_error(b"{not json");
    assert_eq!(
        (id, error["code"].clone()),
        (Value::Null, json!(PARSE_ERROR))
    );
    let (_, error) = rejected_error(br#"[{"jsonrpc":"2.0","id":1,"method":"info"}]"#);
    assert_eq!(error["code"], INVALID_REQUEST);
    assert!(error["message"].as_str().unwrap().contains("batch"));
    let (_, error) = rejected_error(b"7");
    assert_eq!(error["code"], INVALID_REQUEST);
    let (id, error) = rejected_error(br#"{"jsonrpc":"2.0","id":{},"method":"info"}"#);
    assert_eq!(
        (id, error["code"].clone()),
        (Value::Null, json!(INVALID_REQUEST))
    );
    let (id, error) = rejected_error(br#"{"jsonrpc":"1.0","id":4,"method":"info"}"#);
    assert_eq!(
        (id, error["code"].clone()),
        (json!(4), json!(INVALID_REQUEST))
    );
    let (_, error) = rejected_error(br#"{"jsonrpc":"2.0","id":4}"#);
    assert!(error["message"].as_str().unwrap().contains("missing"));
    let (_, error) = rejected_error(br#"{"jsonrpc":"2.0","id":4,"method":7}"#);
    assert!(error["message"].as_str().unwrap().contains("string"));
    let (_, error) = rejected_error(br#"{"jsonrpc":"2.0","id":4,"method":"info","params":3}"#);
    assert!(error["message"].as_str().unwrap().contains("params"));
}

#[test]
fn parameters_may_be_an_array_and_numbers_may_be_fractions() {
    let request = parse_message(br#"{"jsonrpc":"2.0","id":1.5,"method":"info","params":[1,2]}"#);
    assert_eq!(
        request,
        Incoming::Message(Message {
            id: Some(json!(1.5)),
            method: "info".to_owned(),
            params: Some(json!([1, 2])),
        })
    );
}

#[test]
fn a_message_without_the_version_is_rejected_with_its_identifier() {
    let (id, error) = rejected_error(br#"{"id":3,"method":"info"}"#);
    assert_eq!(
        (id, error["code"].clone()),
        (json!(3), json!(INVALID_REQUEST))
    );
    let (_, error) = rejected_error(br#"{"jsonrpc":2,"id":3,"result":null}"#);
    assert_eq!(error["code"], INVALID_REQUEST);
}

#[test]
fn invalid_utf8_and_empty_messages_are_parse_errors() {
    for bytes in [&b"\xff\xfe"[..], b"", b"   "] {
        let (id, error) = rejected_error(bytes);
        assert_eq!(
            (id, error["code"].clone()),
            (Value::Null, json!(PARSE_ERROR))
        );
    }
}

#[test]
fn identifiers_of_the_wrong_type_are_rejected_with_a_null_identifier() {
    for id in ["true", "[1]", "{\"a\":1}"] {
        let text = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"info"}}"#);
        let (reply_id, error) = rejected_error(text.as_bytes());
        assert_eq!(reply_id, Value::Null, "{id}");
        assert_eq!(error["code"], INVALID_REQUEST, "{id}");
    }
}

#[test]
fn a_method_name_with_multi_byte_characters_is_kept() {
    let text = "{\"jsonrpc\":\"2.0\",\"method\":\"\u{142}\u{f3}d\u{17a}\"}";
    assert_eq!(
        parse_message(text.as_bytes()),
        Incoming::Message(Message {
            id: None,
            method: "\u{142}\u{f3}d\u{17a}".to_owned(),
            params: None,
        })
    );
}

#[test]
fn the_success_status_has_the_base_code_and_unknown_codes_have_no_status() {
    assert_eq!(application_code(AbiStatus::Ok), -32000);
    assert_eq!(status_for_code(-32007), None);
    assert_eq!(status_for_code(0), None);
    assert_eq!(status_for_code(i64::MIN), None);
    assert_eq!(status_for_code(i64::MAX), None);
}

#[test]
fn errors_with_data_serialize_the_members_in_a_data_object() {
    let error = RpcError::invalid_params("bad").with_data("path", json!("/x"));
    assert_eq!(
        error_message(json!("a"), &error),
        json!({"jsonrpc": "2.0", "id": "a", "error": {"code": INVALID_PARAMS, "message": "bad", "data": {"path": "/x"}}})
    );
    let plain = RpcError::invalid_request("no");
    assert_eq!(
        plain.to_json(),
        json!({"code": INVALID_REQUEST, "message": "no"})
    );
}

#[test]
fn messages_have_the_shape_of_json_rpc() {
    assert_eq!(
        reply(json!(1), Ok(json!(true))),
        json!({"jsonrpc": "2.0", "id": 1, "result": true})
    );
    assert_eq!(
        reply(
            json!(2),
            Err(RpcError::method_not_found("x", &["info", "run"]))
        ),
        json!({"jsonrpc": "2.0", "id": 2, "error": {"code": METHOD_NOT_FOUND, "message": "unknown method `x`; known: info, run"}})
    );
    assert_eq!(
        notification(EVENT_METHOD, json!({"t": "log"})),
        json!({"jsonrpc": "2.0", "method": "nurt/event", "params": {"t": "log"}})
    );
    assert_eq!(RpcError::parse("x").code, PARSE_ERROR);
    assert_eq!(RpcError::invalid_params("x").code, INVALID_PARAMS);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
