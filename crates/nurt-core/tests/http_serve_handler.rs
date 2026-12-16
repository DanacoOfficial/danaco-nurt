// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/http_serve_handler.rs
// Responsibility:   Tests `http.serve` with a handler pipeline run by the real executor.
// Dependencies:     nurt-core, nurt-contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `http.serve` answers a request through the pipeline `handler` of the call,
//! which the real `SubpipelineRunner` of the executor runs. The tests of
//! `nurt-net` use doubles for the runner, so a handler of the examples of the
//! documentation never went through the executor there.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::value::{Record, Value};
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// Time in which the server must listen and the call must end.
const LIMIT: Duration = Duration::from_secs(20);

fn engine(state: &std::path::Path) -> Engine {
    let frontend = LanguageFrontend::new().expect("embedded front end");
    let scope = nurt_core::config::toml_table("[space]\nreserve = \"1mib\"\n", "test")
        .expect("the configuration of the test is a table");
    Engine::open(
        EngineConfig::system()
            .with_sources(ConfigSources::isolated().with_embedded(scope))
            .with_state_dir(state)
            .with_frontend(Arc::new(frontend)),
    )
    .expect("engine opens in a temporary directory")
}

/// A port that is free now.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The first line and the body of the answer to `GET path`, once the server
/// listens.
fn get(port: u16, path: &str) -> (String, String) {
    let started = Instant::now();
    let mut stream = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => break stream,
            Err(error) => {
                assert!(
                    started.elapsed() < LIMIT,
                    "the server does not listen: {error}"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    };
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: nurt-test\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head.lines().next().unwrap_or_default().to_owned();
    (status, body.to_owned())
}

/// Runs `http.serve` with the given handler for one request and returns the
/// answer to `GET path` and the record of the command.
fn serve_once(handler: &str, path: &str) -> ((String, String), Record) {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let engine = engine(&temp.path().join("state"));
    let port = free_port();
    let program = format!("http.serve {port} handler: ({handler}) max_requests: 1 duration: 18s");
    let options = RequestOptions {
        approve: Some(true),
        ..RequestOptions::default()
    };
    let request = Request::program(program).with_options(options);
    let (answer, response) = std::thread::scope(|scope| {
        let call = scope.spawn(|| -> Response { engine.run(&request) });
        let answer = get(port, path);
        (answer, call.join().unwrap())
    });
    response.validate().unwrap();
    let rows = response
        .report
        .records
        .as_ref()
        .unwrap_or_else(|| panic!("no records: {:?}", response.report.error))
        .rows
        .clone();
    (
        answer,
        rows.into_iter().next().expect("the record of the server"),
    )
}

fn int(record: &Record, name: &str) -> i64 {
    match record.get(name) {
        Some(Value::Int(number)) => *number,
        other => panic!("`{name}` is {other:?}"),
    }
}

#[test]
fn a_handler_of_the_documentation_answers_through_the_real_runner() {
    let ((status, body), record) = serve_once(
        "filter path == \"/health\" |> select status: 200 body: \"ok\"",
        "/health",
    );
    assert_eq!(status, "HTTP/1.1 200 OK", "{record:?}");
    assert_eq!(body, "ok");
    assert_eq!(int(&record, "handled"), 1, "{record:?}");
    assert_eq!(int(&record, "failures"), 0, "{record:?}");
    assert_eq!(record.get("last_error"), Some(&Value::Null));
}

/// A header whose name has a hyphen is written as a quoted text after the dot
/// in an expression: `headers.user-agent` would be a subtraction.
#[test]
fn a_header_with_a_hyphen_is_read_by_its_text() {
    let ((status, body), record) = serve_once(
        "filter headers.\"user-agent\" == \"nurt-test\" |> select status: 200 body: \"ok\"",
        "/any",
    );
    assert_eq!(status, "HTTP/1.1 200 OK", "{record:?}");
    assert_eq!(body, "ok");
    assert_eq!(int(&record, "failures"), 0, "{record:?}");
}

/// The same header read by its key in brackets, `at(headers, "user-agent")`.
#[test]
fn a_header_with_a_hyphen_is_read_by_its_key_in_brackets() {
    let ((status, body), record) = serve_once(
        "filter headers[\"user-agent\"] == \"nurt-test\" |> select status: 200 body: \"ok\"",
        "/any",
    );
    assert_eq!(status, "HTTP/1.1 200 OK", "{record:?}");
    assert_eq!(body, "ok");
    assert_eq!(int(&record, "failures"), 0, "{record:?}");
}

#[test]
fn the_simplest_handler_answers() {
    let ((status, body), record) = serve_once("select status: 201 body: \"made\"", "/any");
    assert_eq!(status, "HTTP/1.1 201 Created", "{record:?}");
    assert_eq!(body, "made");
    assert_eq!(int(&record, "failures"), 0, "{record:?}");
}

/// A handler that fails while it runs (a check that does not hold) is
/// answered with 500. Before the records of `http.serve` were typed, a field
/// that the request does not have was such a failure; now the call refuses it
/// before the server starts (see the next test).
#[test]
fn a_failing_handler_is_answered_with_500_and_its_error_is_in_the_result() {
    let ((status, body), record) = serve_once("assert count: 2", "/any");
    assert_eq!(status, "HTTP/1.1 500 Internal Server Error");
    assert_eq!(body, "internal server error");
    assert_eq!(int(&record, "failures"), 1, "{record:?}");
    let error = match record.get("last_error") {
        Some(Value::Text(text)) => text.clone(),
        other => panic!("`last_error` is {other:?}"),
    };
    assert!(error.contains("GET /any"), "{error}");
}

/// A field that the request does not have ends the call with
/// `E_UNKNOWN_FIELD` before the server starts.
#[test]
fn a_handler_that_reads_a_missing_field_is_refused_before_the_server_starts() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let engine = engine(&temp.path().join("state"));
    let port = free_port();
    let program = format!(
        "http.serve {port} handler: (filter missing_field == 1) max_requests: 1 duration: 5s"
    );
    let options = RequestOptions {
        approve: Some(true),
        ..RequestOptions::default()
    };
    let response = engine.run(&Request::program(program).with_options(options));
    let error = response.report.error.as_ref().expect("the call is refused");
    assert_eq!(
        error.code,
        nurt_contracts::error::ErrorCode::UnknownField,
        "{error:?}"
    );
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}
