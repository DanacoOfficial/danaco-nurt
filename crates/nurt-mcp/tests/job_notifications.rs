// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-mcp/tests/job_notifications.rs
// Responsibility:   Notifications about jobs that outlive the call, over a byte stream.
// Dependencies:     common, serde_json, tokio
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Notifications about jobs that outlive the call, over a byte stream.
//!
//! The setting `mcp.notify_jobs` of the engine turns the notifications on;
//! the mock engine reports it and starts jobs that finish when the test
//! releases them, after the call that started them has returned.

// Helpers abort the test on a broken expectation, as test code does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(
    clippy::indexing_slicing,
    reason = "tests index data whose shape they build or check; an index out of range fails the test"
)]
mod common;

use std::time::Duration;

use common::{Client, MockBackend};
use serde_json::{Value, json};

/// Time given to a notification that must not arrive before the test
/// concludes that it will not.
const QUIET: Duration = Duration::from_millis(300);

const VERDICT: &str = "j1 failed · exit 101 · cargo 3 errors, 1 warnings";

/// Whether the message is a notification about a job.
fn is_job_notice(message: &Value) -> bool {
    message["method"] == "notifications/message" && message["params"]["logger"] == "nurt.job"
}

/// Text of the notification: the data itself for a start, the field `text`
/// of the object for an end.
fn text_of(message: &Value) -> String {
    let data = &message["params"]["data"];
    data.as_str()
        .or_else(|| data["text"].as_str())
        .unwrap()
        .to_owned()
}

/// Texts of the notifications about jobs among the messages.
fn texts(messages: &[Value]) -> Vec<String> {
    messages
        .iter()
        .filter(|message| is_job_notice(message))
        .map(text_of)
        .collect()
}

/// Reads messages until `count` notifications about jobs have arrived,
/// counting those already in `seen`; returns their texts.
async fn notices(client: &mut Client, seen: &[Value], count: usize) -> Vec<String> {
    let mut found = texts(seen);
    while found.len() < count {
        let message = client.recv().await;
        found.extend(texts(&[message]));
    }
    found
}

/// Notifications about jobs that arrive within [`QUIET`], the answer to a
/// `ping` that follows them included.
async fn quiet_notices(client: &mut Client, id: u64) -> Vec<String> {
    tokio::time::sleep(QUIET).await;
    let (response, messages) = client.call(id, "ping", json!({})).await;
    assert_eq!(response["result"], json!({}));
    texts(&messages)
}

async fn started(backend: &std::sync::Arc<MockBackend>) -> Client {
    let mut client = Client::start(backend.clone());
    client.initialize().await;
    client
}

#[tokio::test]
async fn jobs_are_not_announced_by_default() {
    let backend = MockBackend::new();
    let mut client = started(&backend).await;
    let (response, messages) = client.tool(1, "nurt", json!({"program": "job:j1"})).await;
    assert_eq!(response["result"]["content"][0]["text"], "ok");
    assert!(texts(&messages).is_empty());

    backend.release_jobs();
    assert!(backend.wait_jobs_finished(1).await);
    assert!(quiet_notices(&mut client, 2).await.is_empty());
}

#[tokio::test]
async fn a_job_that_outlives_the_call_is_announced_when_it_starts_and_when_it_finishes() {
    let backend = MockBackend::notifying_jobs();
    let mut client = started(&backend).await;
    let (response, messages) = client.tool(1, "nurt", json!({"program": "job:j1"})).await;
    assert_eq!(response["result"]["content"][0]["text"], "ok");
    let first = notices(&mut client, &messages, 1).await;
    assert_eq!(first, ["j1 started"]);

    backend.release_jobs();
    let message = loop {
        let message = client.recv().await;
        if is_job_notice(&message) {
            break message;
        }
    };
    assert_eq!(message["params"]["level"], "notice");
    assert_eq!(message["params"]["logger"], "nurt.job");
    let text = text_of(&message);
    assert_eq!(text, VERDICT);
    assert!(!text.contains('\n'));
    assert!(!text.contains("SECRET"), "{text}");
    assert!(quiet_notices(&mut client, 2).await.is_empty());
}

/// The next notification about a job among the messages already read and the
/// ones that follow.
async fn next_notice(client: &mut Client, seen: &[Value]) -> Value {
    if let Some(message) = seen.iter().find(|message| is_job_notice(message)) {
        return message.clone();
    }
    loop {
        let message = client.recv().await;
        if is_job_notice(&message) {
            return message;
        }
    }
}

#[tokio::test]
async fn the_start_and_the_end_notifications_are_objects_of_one_shape() {
    let backend = MockBackend::notifying_jobs();
    let mut client = started(&backend).await;
    let (_, messages) = client.tool(1, "nurt", json!({"program": "job:j1"})).await;
    let start = next_notice(&mut client, &messages).await;
    let begun = &start["params"]["data"];
    assert_eq!(begun["job"], "j1");
    assert_eq!(begun["state"], "running");
    assert_eq!(begun["program"], "cargo");
    assert!(begun["started"].is_string());

    backend.release_jobs();
    let end = next_notice(&mut client, &[]).await;
    let ended = &end["params"]["data"];
    for field in ["job", "program", "label", "started"] {
        assert_eq!(begun[field], ended[field], "{field}");
    }
    assert_eq!(ended["state"], "failed");
    assert_eq!(ended["exit_code"], 101);
    assert_eq!(ended["elapsed_ms"], 1500);
}

#[tokio::test]
async fn the_notification_of_the_end_carries_the_result_of_the_job() {
    let backend = MockBackend::notifying_jobs();
    let mut client = started(&backend).await;
    let (_, messages) = client.tool(1, "nurt", json!({"program": "job:j1"})).await;
    assert_eq!(notices(&mut client, &messages, 1).await, ["j1 started"]);

    backend.release_jobs();
    let message = loop {
        let message = client.recv().await;
        if is_job_notice(&message) {
            break message;
        }
    };
    let data = &message["params"]["data"];
    assert_eq!(data["job"], "j1");
    assert_eq!(data["state"], "failed");
    assert_eq!(data["exit_code"], 101);
    assert_eq!(data["stdout_tail"], json!(["build finished"]));
    assert_eq!(
        data["stderr_tail"],
        json!(["error[E0432]: unresolved import"])
    );
    assert_eq!(data["changes"], 2);
    assert_eq!(data["op"], 7);
}

#[tokio::test]
async fn without_a_verdict_the_line_names_the_job_the_state_and_the_exit_code() {
    let backend = MockBackend::notifying_jobs();
    let mut client = started(&backend).await;
    let (_, messages) = client
        .tool(1, "nurt", json!({"program": "job-plain:j2"}))
        .await;
    assert_eq!(notices(&mut client, &messages, 1).await, ["j2 started"]);

    backend.release_jobs();
    assert_eq!(notices(&mut client, &[], 1).await, ["j2 failed · exit 3"]);
}

#[tokio::test]
async fn a_job_that_ends_within_the_call_is_not_announced() {
    let backend = MockBackend::notifying_jobs();
    let mut client = started(&backend).await;
    let (response, messages) = client
        .tool(1, "nurt", json!({"program": "job-foreground:j3"}))
        .await;
    assert_eq!(response["result"]["content"][0]["text"], "ok");
    assert!(texts(&messages).is_empty());
    assert!(quiet_notices(&mut client, 2).await.is_empty());
}

#[tokio::test]
async fn a_connection_receives_only_the_jobs_it_started() {
    let backend = MockBackend::notifying_jobs();
    let mut first = started(&backend).await;
    let mut second = started(&backend).await;
    let (_, from_first) = first.tool(1, "nurt", json!({"program": "job:a"})).await;
    let (_, from_second) = second.tool(1, "nurt", json!({"program": "job:b"})).await;
    assert_eq!(notices(&mut first, &from_first, 1).await, ["a started"]);
    assert_eq!(notices(&mut second, &from_second, 1).await, ["b started"]);

    backend.release_jobs();
    assert_eq!(
        notices(&mut first, &[], 1).await,
        ["a failed · exit 101 · cargo 3 errors, 1 warnings"]
    );
    assert_eq!(
        notices(&mut second, &[], 1).await,
        ["b failed · exit 101 · cargo 3 errors, 1 warnings"]
    );
    assert!(backend.wait_jobs_finished(2).await);
    assert!(quiet_notices(&mut first, 2).await.is_empty());
    assert!(quiet_notices(&mut second, 2).await.is_empty());
}

#[tokio::test]
async fn a_level_chosen_by_the_client_is_respected() {
    let backend = MockBackend::notifying_jobs();
    let mut client = started(&backend).await;
    let (response, _) = client
        .call(1, "logging/setLevel", json!({"level": "error"}))
        .await;
    assert_eq!(response["result"], json!({}));
    let (_, messages) = client.tool(2, "nurt", json!({"program": "job:j1"})).await;
    assert!(texts(&messages).is_empty());

    backend.release_jobs();
    assert!(backend.wait_jobs_finished(1).await);
    assert!(quiet_notices(&mut client, 3).await.is_empty());
}

#[tokio::test]
async fn a_client_that_disconnected_does_not_make_the_job_fail_or_wait() {
    let backend = MockBackend::notifying_jobs();
    let mut client = started(&backend).await;
    let (_, messages) = client.tool(1, "nurt", json!({"program": "job:j1"})).await;
    assert_eq!(notices(&mut client, &messages, 1).await, ["j1 started"]);

    let (result, _) = client.close().await;
    assert!(result.is_ok(), "{result:?}");

    backend.release_jobs();
    assert!(backend.wait_jobs_finished(1).await);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
