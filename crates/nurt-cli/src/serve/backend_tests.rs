// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/serve/backend_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (backend_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::mpsc;

use nurt_contracts::env::WallTime;
use nurt_contracts::stage::{LogEvent, LogLevel};
use serde_json::json;

use super::*;

fn delivered(seq: u64, body: EventBody) -> nurt_core::DeliveredEvent {
    nurt_core::DeliveredEvent {
        seq,
        time: WallTime::from_unix_nanos(1_000_000_000),
        request_id: "r1".to_owned(),
        body,
    }
}

#[test]
fn engine_events_are_sent_in_the_contract_form() {
    let (sender, receiver) = mpsc::channel();
    let events = Events::new(Some(sender), Some(&json!(7)));
    assert_eq!(events.request().as_deref(), Some("7"));
    events.deliver(delivered(1, EventBody::Lifecycle(Lifecycle::Started)));
    events.deliver(delivered(
        2,
        EventBody::Stage(Event::Log(LogEvent {
            level: LogLevel::Info,
            message: "scan".to_owned(),
            source: None,
        })),
    ));
    events.deliver(delivered(
        3,
        EventBody::Lifecycle(Lifecycle::Finished {
            status: ReportStatus::Ok,
            error: None,
        }),
    ));
    let messages: Vec<Value> = receiver.try_iter().collect();
    assert!(
        messages
            .iter()
            .all(|message| message["method"] == EVENT_METHOD)
    );
    let started = &messages[0]["params"];
    assert_eq!(started["t"], "exec.started");
    assert_eq!(started["seq"], 1);
    assert_eq!(started["time"], "1970-01-01T00:00:01Z");
    assert_eq!(started["request"], "7");
    let log: DeliveredEvent = serde_json::from_value(messages[1]["params"].clone()).unwrap();
    assert_eq!(log.seq, 2);
    assert_eq!(
        messages[2]["params"],
        json!({"seq": 3, "time": "1970-01-01T00:00:01Z", "request": "7", "t": "exec.finished", "status": "ok", "error": null})
    );
}

#[test]
fn a_cancelled_request_finishes_with_the_cancelled_error_code() {
    let finished = |cancelled: bool, status: ReportStatus| {
        let (sender, receiver) = mpsc::channel();
        let events = Events::new(Some(sender), Some(&json!(7)));
        if cancelled {
            events.mark_cancelled();
        }
        events.deliver(delivered(
            1,
            EventBody::Lifecycle(Lifecycle::Finished {
                status,
                error: None,
            }),
        ));
        receiver.try_iter().next().unwrap()["params"]["error"].clone()
    };
    assert_eq!(finished(true, ReportStatus::Failed), json!("E_CANCELLED"));
    assert_eq!(finished(false, ReportStatus::Failed), Value::Null);
    assert_eq!(finished(true, ReportStatus::Ok), Value::Null);
}

#[test]
fn the_request_of_an_event_is_null_for_a_notification() {
    let (sender, receiver) = mpsc::channel();
    let events = Events::new(Some(sender), None);
    events.deliver(delivered(4, EventBody::Lifecycle(Lifecycle::Started)));
    let message = receiver.try_recv().unwrap();
    assert!(message["params"]["request"].is_null());
    assert_eq!(message["params"]["t"], "exec.started");
    assert_eq!(message["params"]["seq"], 4);
    assert_eq!(message["jsonrpc"], "2.0");
}

#[test]
fn identifiers_that_are_not_text_or_numbers_name_no_request() {
    assert_eq!(Events::new(None, Some(&json!(true))).request(), None);
    assert_eq!(Events::new(None, Some(&json!([1]))).request(), None);
    assert_eq!(
        Events::new(None, Some(&json!(2.5))).request().as_deref(),
        Some("2.5")
    );
    assert_eq!(
        Events::new(None, Some(&json!("\u{142}\u{f3}d\u{17a}")))
            .request()
            .as_deref(),
        Some("\u{142}\u{f3}d\u{17a}")
    );
}

#[test]
fn events_for_a_client_that_is_gone_are_dropped() {
    let (sender, receiver) = mpsc::channel();
    let events = Events::new(Some(sender), Some(&json!(1)));
    drop(receiver);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        events.deliver(delivered(1, EventBody::Lifecycle(Lifecycle::Started)));
        events.deliver(delivered(
            2,
            EventBody::Lifecycle(Lifecycle::Finished {
                status: ReportStatus::Failed,
                error: None,
            }),
        ));
    }));
    assert!(
        outcome.is_ok(),
        "delivery to a client that is gone panicked"
    );
}

#[test]
fn the_end_of_an_execution_names_its_status() {
    let (sender, receiver) = mpsc::channel();
    let events = Events::new(Some(sender), Some(&json!("r")));
    events.deliver(delivered(
        2,
        EventBody::Lifecycle(Lifecycle::Finished {
            status: ReportStatus::Failed,
            error: Some(ErrorCode::Syntax),
        }),
    ));
    let message = receiver.try_recv().unwrap();
    let params = &message["params"];
    assert_eq!(params["t"], "exec.finished");
    assert_eq!(params["status"], "failed");
    assert_eq!(params["error"], "E_SYNTAX");
    assert_eq!(params["request"], "r");
}

#[test]
fn events_are_dropped_when_disabled() {
    let events = Events::new(None, Some(&json!("a")));
    assert_eq!(events.request().as_deref(), Some("a"));
    events.deliver(delivered(1, EventBody::Lifecycle(Lifecycle::Started)));
    assert_eq!(Events::new(None, Some(&Value::Null)).request(), None);
    assert_eq!(Events::new(None, None).request(), None);
}

#[test]
fn the_session_of_the_connection_fills_requests_without_one() {
    let filled = with_session(Request::program("count"), Some("s1"));
    assert_eq!(filled.options.session.as_deref(), Some("s1"));
    let mut own = Request::program("count");
    own.options.session = Some("own".to_owned());
    let kept = with_session(own, Some("s1"));
    assert_eq!(kept.options.session.as_deref(), Some("own"));
    assert_eq!(
        with_session(Request::program("count"), None)
            .options
            .session,
        None
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
