// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/src/serve/spec_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (spec_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::stage::ArgValue;
use nurt_contracts::value::{Fields, Size};

use super::*;

fn args(pairs: &[(&str, Value)]) -> BoundArgs {
    let mut bound = BoundArgs::new(COMMAND);
    for (name, value) in pairs {
        bound.insert(*name, ArgValue::Value(value.clone()), false);
    }
    bound
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn files(port: i64) -> Vec<(&'static str, Value)> {
    vec![
        ("port", Value::Int(port)),
        ("root", Value::Path("/srv/www".to_owned())),
    ]
}

#[test]
fn a_root_alone_is_a_complete_call_with_the_defaults() {
    let spec = Spec::from_args(&args(&files(8080))).unwrap();
    assert_eq!(spec.port, 8080);
    assert_eq!(spec.host, "127.0.0.1");
    assert_eq!(spec.index, "index.html");
    assert_eq!(spec.ws_path, "/ws");
    assert_eq!(spec.max_body, 1 << 20);
    assert_eq!(spec.max_response, 16 << 20);
    assert_eq!(spec.max_connections, 256);
    assert_eq!(spec.rate_limit, 0);
    assert_eq!(spec.request_timeout, Duration::from_secs(30));
    assert!(!spec.secure());
    assert!(spec.lifetime.is_none());
    assert_eq!(spec.target().scheme, "http");
    assert_eq!(spec.paths(), ["/srv/www"]);
}

#[test]
fn the_port_is_required_and_must_fit() {
    let none = Spec::from_args(&args(&[("root", Value::Path("/srv".to_owned()))]));
    assert_eq!(none.unwrap_err().code(), ErrorCode::MissingParam);
    let large = Spec::from_args(&args(&files(70_000)));
    assert_eq!(large.unwrap_err().code(), ErrorCode::InvalidValue);
    let words = Spec::from_args(&args(&[("port", text("web"))]));
    assert_eq!(words.unwrap_err().code(), ErrorCode::Type);
    assert!(Spec::from_args(&args(&files(0))).is_ok());
}

#[test]
fn a_call_that_answers_nothing_is_refused() {
    let error = Spec::from_args(&args(&[("port", Value::Int(80))])).unwrap_err();
    assert_eq!(error.code(), ErrorCode::MissingParam);
    assert!(error.message.contains("root"));
}

#[test]
fn tls_needs_the_certificate_and_the_key_together() {
    let mut only_cert = files(443);
    only_cert.push(("cert", Value::Path("/etc/cert.pem".to_owned())));
    let error = Spec::from_args(&args(&only_cert)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::MissingParam);
    only_cert.push(("key", Value::Path("/etc/key.pem".to_owned())));
    let spec = Spec::from_args(&args(&only_cert)).unwrap();
    assert!(spec.secure());
    assert_eq!(spec.target().scheme, "https");
    assert_eq!(spec.paths().len(), 3);
    assert!(
        spec.irreversible()
            .detail
            .unwrap()
            .starts_with("https listen 127.0.0.1:443")
    );
}

#[test]
fn limits_take_sizes_durations_and_counts() {
    let mut pairs = files(8080);
    pairs.extend([
        ("max_body", Value::Size(Size::from_bytes(2048))),
        ("max_connections", Value::Int(4)),
        ("rate_limit", Value::Int(60)),
        ("max_requests", Value::Int(3)),
        (
            "request_timeout",
            Value::Duration(
                nurt_contracts::value::Duration::from_std(Duration::from_secs(5)).unwrap(),
            ),
        ),
    ]);
    let spec = Spec::from_args(&args(&pairs)).unwrap();
    assert_eq!(spec.max_body, 2048);
    assert_eq!(spec.max_connections, 4);
    assert_eq!(spec.rate_limit, 60);
    assert_eq!(spec.max_requests, 3);
    assert_eq!(spec.request_timeout, Duration::from_secs(5));
}

#[test]
fn values_out_of_range_are_refused_with_the_name_of_the_parameter() {
    let cases: Vec<(&str, Value, ErrorCode)> = vec![
        ("max_body", Value::Int(0), ErrorCode::InvalidValue),
        ("max_body", Value::Int(-1), ErrorCode::InvalidValue),
        ("max_body", text("big"), ErrorCode::Type),
        ("max_connections", Value::Int(0), ErrorCode::InvalidValue),
        ("rate_limit", Value::Int(-5), ErrorCode::InvalidValue),
        ("host", text("two words"), ErrorCode::InvalidValue),
        ("index", text("a/b.html"), ErrorCode::InvalidValue),
        ("ws_path", text("ws"), ErrorCode::InvalidValue),
        ("request_timeout", Value::Int(5), ErrorCode::Type),
    ];
    for (name, value, code) in cases {
        let mut pairs = files(8080);
        pairs.push((name, value));
        let error = Spec::from_args(&args(&pairs)).unwrap_err();
        assert_eq!(error.code(), code, "{name}");
    }
}

#[test]
fn default_headers_are_checked() {
    let mut headers = Fields::new();
    headers.insert("X-Frame-Options".to_owned(), text("DENY"));
    let mut pairs = files(8080);
    pairs.push(("headers", Value::Map(headers)));
    let spec = Spec::from_args(&args(&pairs)).unwrap();
    assert_eq!(
        spec.headers,
        [("X-Frame-Options".to_owned(), "DENY".to_owned())]
    );
    let mut bad = Fields::new();
    bad.insert("X-A".to_owned(), text("a\r\nB: c"));
    let mut pairs = files(8080);
    pairs.push(("headers", Value::Map(bad)));
    assert_eq!(
        Spec::from_args(&args(&pairs)).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let mut number = Fields::new();
    number.insert("X-A".to_owned(), Value::Int(1));
    let mut pairs = files(8080);
    pairs.push(("headers", Value::Map(number)));
    assert_eq!(
        Spec::from_args(&args(&pairs)).unwrap_err().code(),
        ErrorCode::Type
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
