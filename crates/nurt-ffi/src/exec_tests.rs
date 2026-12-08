// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-ffi/src/exec_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (exec_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nurt_contracts::envelope::{Request, Response};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::{Report, ReportStatus};
use nurt_contracts::stage::{CancelReason, CancelToken};
use nurt_core::{DeliveredEvent, EventBody, EventListener, Lifecycle};
use serde_json::Value;

use super::{Exec, Outcome, encode_event};
use crate::backend::{Backend, Function, Run};
use crate::error::{CallError, NurtStatus};

fn response(status: ReportStatus, error: Option<ErrorCode>) -> Response {
    let mut report = Report::new(status, "find");
    report.error = error.map(|code| Error::new(code, "failure"));
    Response::new(report)
}

/// Execution that waits for cancellation and reports `E_CANCELLED`.
struct Waiting {
    cancel: CancelToken,
}

impl Run for Waiting {
    fn request_id(&self) -> &str {
        "r1"
    }

    fn cancel(&self) {
        self.cancel.cancel(CancelReason::Requested);
    }

    fn result(&self, timeout: Option<Duration>) -> Option<Result<Response, CallError>> {
        let cancelled = self
            .cancel
            .wait_timeout(timeout.unwrap_or(Duration::from_secs(60)))
            .is_some();
        cancelled.then(|| Ok(response(ReportStatus::Failed, Some(ErrorCode::Cancelled))))
    }
}

/// Backend whose executions end in a way chosen by the test.
enum Scripted {
    /// Waits for cancellation; the listener is kept until then.
    Waiting,
    /// Ends at once without events and without a response.
    Vanished,
    /// Ends at once without events, with an ok response.
    Silent,
}

struct Ended(Option<Response>);

impl Run for Ended {
    fn request_id(&self) -> &str {
        "r9"
    }

    fn cancel(&self) {}

    fn result(&self, _timeout: Option<Duration>) -> Option<Result<Response, CallError>> {
        self.0.clone().map(Ok)
    }
}

impl Backend for Scripted {
    fn call(&self, _function: Function, _input: &Value) -> Result<Vec<Vec<u8>>, CallError> {
        Ok(Vec::new())
    }

    fn run(&self, _request: &Request) -> Result<Response, CallError> {
        Ok(response(ReportStatus::Ok, None))
    }

    fn start(
        &self,
        _request: &Request,
        listener: Arc<dyn EventListener>,
    ) -> Result<Arc<dyn Run>, CallError> {
        match self {
            Self::Waiting => {
                let run = Arc::new(Waiting {
                    cancel: CancelToken::new(),
                });
                let waiting = Arc::clone(&run);
                std::thread::spawn(move || {
                    _ = waiting.cancel.wait_timeout(Duration::from_secs(60));
                    drop(listener);
                });
                Ok(run)
            }
            Self::Vanished => Ok(Arc::new(Ended(None))),
            Self::Silent => Ok(Arc::new(Ended(Some(response(ReportStatus::Ok, None))))),
        }
    }
}

static EVENTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

unsafe extern "C" fn record(_user: *mut std::ffi::c_void, event: *const std::ffi::c_char) {
    // SAFETY: The library passes a NUL-terminated event valid during the call.
    let text = unsafe { std::ffi::CStr::from_ptr(event) };
    EVENTS
        .lock()
        .unwrap()
        .push(text.to_string_lossy().into_owned());
}

#[test]
fn cancellation_ends_a_waiting_execution() {
    let exec = Exec::start(&Scripted::Waiting, &Request::program("find"), None).unwrap();
    assert!(exec.wait(0).is_none());
    exec.cancel();
    exec.cancel();
    let outcome = exec.wait(u32::MAX).unwrap();
    assert_eq!(outcome.status, NurtStatus::Cancelled);
    assert_eq!(exec.wait(0).unwrap().status, NurtStatus::Cancelled);
}

#[test]
fn dropping_a_running_execution_cancels_it() {
    let exec = Exec::start(&Scripted::Waiting, &Request::program("find"), None).unwrap();
    let shared = exec.downgrade();
    drop(exec);
    assert!(shared.upgrade().is_none());
}

#[test]
fn missing_frame_events_are_added_by_the_delivery_thread() {
    let callback = super::Callback::new(Some(record), std::ptr::null_mut());
    let exec = Exec::start(&Scripted::Vanished, &Request::program("find"), callback).unwrap();
    let outcome = exec.wait(u32::MAX).unwrap();
    assert_eq!(outcome.status, NurtStatus::Internal);
    assert!(outcome.response.is_empty());
    drop(exec);
    let silent = Exec::start(&Scripted::Silent, &Request::program("find"), callback).unwrap();
    assert_eq!(silent.wait(u32::MAX).unwrap().status, NurtStatus::Ok);
    drop(silent);
    let events: Vec<Value> = EVENTS
        .lock()
        .unwrap()
        .iter()
        .map(|text| serde_json::from_str(text).unwrap())
        .collect();
    let frames: Vec<(&str, u64, &str)> = events
        .iter()
        .map(|event| {
            (
                event["t"].as_str().unwrap(),
                event["seq"].as_u64().unwrap(),
                event["status"].as_str().unwrap_or(""),
            )
        })
        .collect();
    assert_eq!(
        frames,
        [
            ("exec.started", 1, ""),
            ("exec.finished", 2, "failed"),
            ("exec.started", 1, ""),
            ("exec.finished", 2, "ok"),
        ]
    );
    assert!(events.iter().all(|event| event["request"] == "r9"));
    assert!(events.iter().all(|event| event.get("request_id").is_none()));
}

#[test]
fn outcomes_follow_the_result_of_the_backend() {
    let ok = Outcome::of(Some(Ok(response(ReportStatus::Ok, None))));
    assert_eq!(ok.status, NurtStatus::Ok);
    assert!(ok.error.is_none());
    let failed = Outcome::of(Some(Ok(response(
        ReportStatus::Failed,
        Some(ErrorCode::Unsupported),
    ))));
    assert_eq!(failed.status, NurtStatus::Ok);
    let cancelled = Outcome::of(Some(Ok(response(
        ReportStatus::Failed,
        Some(ErrorCode::Cancelled),
    ))));
    assert_eq!(cancelled.status, NurtStatus::Cancelled);
    let error = Outcome::of(Some(Err(CallError::arg("bad"))));
    assert_eq!(error.status, NurtStatus::Arg);
    assert!(error.response.is_empty());
    assert_eq!(Outcome::of(None).status, NurtStatus::Internal);
}

#[test]
fn delivered_events_are_encoded_in_the_form_of_the_event_schema() {
    let schema: serde_json::Value = serde_json::from_str(nurt_contracts::schema::EVENT).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for body in [
        EventBody::Lifecycle(Lifecycle::Started),
        EventBody::Lifecycle(Lifecycle::Finished {
            status: ReportStatus::Ok,
            error: None,
        }),
        EventBody::Lifecycle(Lifecycle::Finished {
            status: ReportStatus::Failed,
            error: Some(ErrorCode::Syntax),
        }),
    ] {
        let event = DeliveredEvent {
            seq: 3,
            time: crate::system::now(),
            request_id: "r2".to_owned(),
            body,
        };
        let json: serde_json::Value = serde_json::from_slice(&encode_event(&event)).unwrap();
        assert!(
            validator.is_valid(&json),
            "{json} does not follow nurt-event/1"
        );
        assert_eq!(json["request"], "r2");
        assert!(json.get("request_id").is_none());
        assert!(json["seq"].is_u64());
        let time = json["time"].as_str().unwrap();
        assert!(time.ends_with('Z') && time.contains('T'), "time {time}");
    }
}

#[test]
fn the_time_of_an_event_is_text_of_the_instant_of_delivery() {
    let event = DeliveredEvent {
        seq: 1,
        time: nurt_contracts::env::WallTime::from_unix_nanos(0),
        request_id: "r1".to_owned(),
        body: EventBody::Lifecycle(Lifecycle::Started),
    };
    let json: serde_json::Value = serde_json::from_slice(&encode_event(&event)).unwrap();
    assert_eq!(json["time"], "1970-01-01T00:00:00Z");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
