// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/tests/serve_catalog.rs
// Responsibility:   `http.serve` and `ws.connect` against the catalog: the parameters of the entries, the static check, the plan and a call that serves a file.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `http.serve` and `ws.connect` against the catalog: the parameters of the
//! entries, the static check, the plan and a call that serves a file.

#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail the test on an unexpected result"
)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use nurt_contracts::bound::{BoundArg, BoundExpr, BoundHead, BoundPipeline, BoundStage, Phase};
use nurt_contracts::config::Config;
use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::kinds::EffectKind;
use nurt_contracts::log::LogStore;
use nurt_contracts::report::Irreversible;
use nurt_contracts::spec::StageSpec;
use nurt_contracts::stage::{
    ArgValue, BoundArgs, CheckCtx, ExecCtx, InputKinds, PipelineRunner, RecordStream, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Duration as ValueDuration, Record, RecordKind, Value};
use nurt_net::serve::HttpServe;
use nurt_net::ws_client::WsConnect;
use nurt_testkit::ctx::TestContext;
use nurt_testkit::fixtures::begin_request;
use nurt_testkit::host::TestHost;

/// Catalog entry of `command` in `catalog/network.toml`.
fn entry(command: &str) -> toml::Value {
    let path = format!(
        "{}/../../catalog/network.toml",
        std::env::var("CARGO_MANIFEST_DIR")
            .as_deref()
            .unwrap_or(env!("CARGO_MANIFEST_DIR"))
    );
    let text = std::fs::read_to_string(path).unwrap();
    let catalog: toml::Table = text.parse().unwrap();
    catalog["command"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"].as_str() == Some(command))
        .expect("the command is in the catalog")
        .clone()
}

fn parameter_names(command: &str) -> Vec<String> {
    entry(command)
        .get("param")
        .and_then(toml::Value::as_array)
        .map(|params| {
            params
                .iter()
                .map(|param| param["name"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn args(command: &str, values: &[(&str, Value)]) -> BoundArgs {
    values
        .iter()
        .fold(BoundArgs::new(command), |args, (name, value)| {
            args.with(*name, ArgValue::Value(value.clone()), false)
        })
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn check(stage: &dyn StageImpl, args: &BoundArgs) -> Result<StaticInfo> {
    let command = stage.descriptor().command;
    let spec: StageSpec = entry(&command).try_into().unwrap();
    let host = TestHost::native();
    let config = Config::default();
    stage.check(args, &CheckCtx::new(&spec, &host, &config))
}

#[test]
fn catalog_parameters_match_the_commands() {
    assert_eq!(
        parameter_names("http.serve"),
        [
            "port",
            "host",
            "root",
            "index",
            "handler",
            "websocket",
            "ws_path",
            "on_listen",
            "cert",
            "key",
            "max_body",
            "max_response",
            "max_message",
            "max_connections",
            "rate_limit",
            "request_timeout",
            "handler_timeout",
            "headers",
            "max_requests",
            "duration",
        ]
    );
    assert_eq!(
        parameter_names("ws.connect"),
        [
            "url",
            "send",
            "receive",
            "timeout",
            "headers",
            "protocol",
            "max_message",
            "ca"
        ]
    );
}

#[test]
fn both_commands_are_irreversible_external_effects_that_return_maps() {
    for command in ["http.serve", "ws.connect"] {
        let entry = entry(command);
        assert_eq!(entry["category"].as_str(), Some("change"), "{command}");
        assert_eq!(entry["effect"].as_str(), Some("external"), "{command}");
        assert_eq!(
            entry["reversibility"].as_str(),
            Some("irreversible"),
            "{command}"
        );
        assert_eq!(entry["output"][0].as_str(), Some("map"), "{command}");
    }
}

#[test]
fn the_stages_are_effect_sources_without_input() {
    let stages: [&dyn StageImpl; 2] = [&HttpServe, &WsConnect];
    for stage in stages {
        let descriptor = stage.descriptor();
        assert!(descriptor.source, "{}", descriptor.command);
        assert_eq!(descriptor.input, InputKinds::None);
        assert!(stage.as_effect().is_some() && stage.as_read().is_none());
    }
}

#[test]
fn serve_check_reports_the_endpoint_and_the_paths() {
    let info = check(
        &HttpServe,
        &args(
            "http.serve",
            &[
                ("port", Value::Int(8080)),
                ("root", Value::Path("/home/user/www".to_owned())),
            ],
        ),
    )
    .unwrap();
    assert!(info.waits);
    assert_eq!(info.network.len(), 1);
    assert_eq!(info.network[0].scheme, "http");
    assert_eq!(info.network[0].host, "127.0.0.1");
    assert_eq!(info.network[0].port, Some(8080));
    assert_eq!(info.paths, ["/home/user/www"]);

    let secure = check(
        &HttpServe,
        &args(
            "http.serve",
            &[
                ("port", Value::Int(0)),
                ("host", text("0.0.0.0")),
                ("root", Value::Path("/home/user/www".to_owned())),
                ("cert", Value::Path("/home/user/tls/cert.pem".to_owned())),
                ("key", Value::Path("/home/user/tls/key.pem".to_owned())),
            ],
        ),
    )
    .unwrap();
    assert_eq!(secure.network[0].scheme, "https");
    assert_eq!(secure.network[0].host, "0.0.0.0");
    assert_eq!(secure.paths.len(), 3);
}

#[test]
fn serve_check_refuses_incomplete_and_invalid_calls() {
    let cases: Vec<(Vec<(&str, Value)>, ErrorCode)> = vec![
        (
            vec![("root", Value::Path("/home/user/www".to_owned()))],
            ErrorCode::MissingParam,
        ),
        (vec![("port", Value::Int(8080))], ErrorCode::MissingParam),
        (
            vec![
                ("port", Value::Int(70_000)),
                ("root", Value::Path("/home/user/www".to_owned())),
            ],
            ErrorCode::InvalidValue,
        ),
        (
            vec![
                ("port", Value::Int(8080)),
                ("root", Value::Path("/home/user/www".to_owned())),
                ("cert", Value::Path("/home/user/tls/cert.pem".to_owned())),
            ],
            ErrorCode::MissingParam,
        ),
        (
            vec![
                ("port", Value::Int(8080)),
                ("root", Value::Path("/home/user/www".to_owned())),
                ("max_connections", Value::Int(0)),
            ],
            ErrorCode::InvalidValue,
        ),
    ];
    for (values, code) in cases {
        let error = check(&HttpServe, &args("http.serve", &values)).unwrap_err();
        assert_eq!(error.code(), code, "{values:?}");
    }
}

#[test]
fn connect_check_reports_the_endpoint_with_the_default_port() {
    let plain = check(
        &WsConnect,
        &args("ws.connect", &[("url", text("ws://example.test/chat"))]),
    )
    .unwrap();
    assert!(plain.waits);
    assert_eq!(plain.network[0].scheme, "ws");
    assert_eq!(plain.network[0].host, "example.test");
    assert_eq!(plain.network[0].port, Some(80));

    let secure = check(
        &WsConnect,
        &args(
            "ws.connect",
            &[
                ("url", text("wss://example.test:9443/chat")),
                ("ca", Value::Path("/home/user/tls/ca.pem".to_owned())),
            ],
        ),
    )
    .unwrap();
    assert_eq!(secure.network[0].scheme, "wss");
    assert_eq!(secure.network[0].port, Some(9443));
    assert_eq!(secure.paths, ["/home/user/tls/ca.pem"]);

    let wrong = check(
        &WsConnect,
        &args("ws.connect", &[("url", text("https://example.test/"))]),
    );
    assert_eq!(wrong.unwrap_err().code(), ErrorCode::InvalidValue);
}

fn handler() -> BoundPipeline {
    BoundPipeline {
        head: BoundHead::Stage(BoundStage {
            name: "select".to_owned(),
            effect: EffectKind::Read,
            phase: Phase::Run,
            waits: false,
            args: vec![BoundArg::given(
                "fields",
                BoundExpr::List {
                    items: vec![BoundExpr::Text {
                        v: "path".to_owned(),
                    }],
                },
            )],
            span: None,
        }),
        stages: Vec::new(),
        span: None,
    }
}

/// Runner that answers every request with the text `pong` and announces the
/// address that `on_listen` receives.
#[derive(Default)]
struct Pong {
    address: Mutex<Option<SocketAddr>>,
    ready: Condvar,
}

impl PipelineRunner for Pong {
    fn run<'a>(
        &'a self,
        _pipeline: &'a BoundPipeline,
        input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let record = input.into_records()?.next().transpose()?.unwrap();
        if let Some(address) = record.get("address").and_then(Value::as_str) {
            *self.address.lock().unwrap() = Some(address.parse().unwrap());
            self.ready.notify_all();
            return Ok(StageOutput::records(RecordStream::empty()));
        }
        let answer = Record::new(RecordKind::Map)
            .with("status", Value::Int(202))
            .with("body", Value::Text("pong".to_owned()));
        Ok(StageOutput::records(RecordStream::once(answer)))
    }
}

#[test]
fn a_call_serves_a_request_and_reports_the_irreversible_effect() {
    let runner = Arc::new(Pong::default());
    let context = TestContext::new();
    let ctx = context.builder().pipelines(runner.clone()).build();
    let bound = BoundArgs::new("http.serve")
        .with("port", ArgValue::Value(Value::Int(0)), false)
        .with("handler", ArgValue::Pipeline(handler()), false)
        .with("on_listen", ArgValue::Pipeline(handler()), false)
        .with("max_requests", ArgValue::Value(Value::Int(1)), false)
        .with(
            "handler_timeout",
            ArgValue::Value(Value::Duration(ValueDuration::from_millis(5000))),
            false,
        );

    let plan = HttpServe
        .as_effect()
        .unwrap()
        .plan(&bound, StageInput::none(), &ctx)
        .unwrap();
    assert_eq!(plan.irreversible.len(), 1);
    assert_eq!(plan.irreversible[0].reason, Irreversible::Network);
    assert!(
        plan.irreversible[0]
            .detail
            .as_deref()
            .unwrap()
            .starts_with("http listen 127.0.0.1:0")
    );

    let client = {
        let runner = Arc::clone(&runner);
        thread::spawn(move || {
            let address = {
                let mut address = runner.address.lock().unwrap();
                while address.is_none() {
                    address = runner.ready.wait(address).unwrap();
                }
                address.unwrap()
            };
            let mut stream = TcpStream::connect(address).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            stream
                .write_all(b"GET /ping HTTP/1.1\r\nHost: test\r\n\r\n")
                .unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).ok();
            answer
        })
    };
    let mut tx = context.log().begin(begin_request("http.serve"));
    let outcome = HttpServe
        .as_effect()
        .unwrap()
        .apply(&bound, plan, tx.as_mut(), &ctx)
        .unwrap();
    let answer = client.join().unwrap();
    assert!(answer.starts_with("HTTP/1.1 202 Accepted") || answer.starts_with("HTTP/1.1 202 "));
    assert!(answer.ends_with("pong"));
    assert_eq!(outcome.irreversible.len(), 1);
    let records: Vec<Record> = match outcome.output.data {
        nurt_contracts::stage::StageData::Records(stream) => {
            stream.collect::<Result<Vec<_>>>().unwrap()
        }
        other => panic!("unexpected output {other:?}"),
    };
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].get("stopped"), Some(&text("max_requests")));
    assert_eq!(records[0].get("handled"), Some(&Value::Int(1)));
    assert_eq!(records[0].get("requests"), Some(&Value::Int(1)));
}

/// Runner whose `on_listen` asks the server itself and returns the status of
/// the answer; the handler answers `pong` with the status 202.
struct SelfCall;

impl PipelineRunner for SelfCall {
    fn run<'a>(
        &'a self,
        _pipeline: &'a BoundPipeline,
        input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let record = input.into_records()?.next().transpose()?.unwrap();
        if let Some(address) = record.get("address").and_then(Value::as_str) {
            let mut stream = TcpStream::connect(address).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            stream
                .write_all(b"GET /ping HTTP/1.1\r\nHost: test\r\n\r\n")
                .unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).ok();
            let status = answer.split(' ').nth(1).unwrap_or_default().to_owned();
            let listened = Record::new(RecordKind::Map).with("status", Value::Text(status));
            return Ok(StageOutput::records(RecordStream::once(listened)));
        }
        let answer = Record::new(RecordKind::Map)
            .with("status", Value::Int(202))
            .with("body", Value::Text("pong".to_owned()));
        Ok(StageOutput::records(RecordStream::once(answer)))
    }
}

#[test]
fn on_listen_asks_the_server_itself_and_its_records_are_in_the_result() {
    let context = TestContext::new();
    let ctx = context.builder().pipelines(Arc::new(SelfCall)).build();
    let bound = BoundArgs::new("http.serve")
        .with("port", ArgValue::Value(Value::Int(0)), false)
        .with("handler", ArgValue::Pipeline(handler()), false)
        .with("on_listen", ArgValue::Pipeline(handler()), false)
        .with("max_requests", ArgValue::Value(Value::Int(1)), false)
        .with(
            "handler_timeout",
            ArgValue::Value(Value::Duration(ValueDuration::from_millis(5000))),
            false,
        );
    let stage = HttpServe;
    let effect = stage.as_effect().unwrap();
    let plan = effect.plan(&bound, StageInput::none(), &ctx).unwrap();
    let mut tx = context.log().begin(begin_request("http.serve"));
    let outcome = effect.apply(&bound, plan, tx.as_mut(), &ctx).unwrap();
    let records: Vec<Record> = match outcome.output.data {
        nurt_contracts::stage::StageData::Records(stream) => {
            stream.collect::<Result<Vec<_>>>().unwrap()
        }
        other => panic!("unexpected output {other:?}"),
    };
    assert_eq!(records[0].get("stopped"), Some(&text("max_requests")));
    let Some(Value::List(listened)) = records[0].get("on_listen") else {
        panic!("no on_listen in {:?}", records[0]);
    };
    let [Value::Record(first)] = listened.as_slice() else {
        panic!("one record expected in {listened:?}");
    };
    assert_eq!(first.get("status"), Some(&text("202")));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
