// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bench/src/rpc_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (rpc_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;

use super::testing::{FakeLauncher, connect};
use super::*;

fn handler() -> Arc<testing::Handler> {
    Arc::new(|method: &str, params: &Value| match method {
        "describe" => {
            let text = match params["subject"].as_str() {
                Some(subject) => format!("group {subject}"),
                None => "core description".to_owned(),
            };
            Ok(json!({"description": {"text": text, "tokens": 2, "estimate": true}}))
        }
        "check" => Ok(json!({"program": params["program"]})),
        "slow" => {
            thread::sleep(Duration::from_millis(300));
            Ok(json!(null))
        }
        _ => Err((-32601, "method not found".to_owned())),
    })
}

#[test]
fn calls_methods_and_skips_notifications() {
    let mut client = FakeLauncher(handler()).launch(Path::new(".")).unwrap();
    assert_eq!(client.describe(None).unwrap(), "core description");
    assert_eq!(client.describe(Some("git")).unwrap(), "group git");
    let request = Request::program("find \".\"");
    let result = client.request("check", &request, CALL_TIMEOUT).unwrap();
    assert_eq!(result["program"], "find \".\"");
    client.shutdown();
}

#[test]
fn reports_errors_and_timeouts() {
    let mut client = connect(handler());
    let error = client.call("unknown", json!({}), CALL_TIMEOUT).unwrap_err();
    assert!(error.to_string().contains("-32601"));
    let error = client
        .call("slow", json!({}), Duration::from_millis(50))
        .unwrap_err();
    assert!(error.to_string().contains("no answer"));
}

#[test]
fn a_request_that_exceeds_its_limit_is_cancelled() {
    let cancelled = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = Arc::clone(&cancelled);
    let mut client = connect(Arc::new(move |method: &str, params: &Value| match method {
        "slow" => {
            thread::sleep(Duration::from_millis(200));
            Ok(json!("late"))
        }
        "cancel" => {
            seen.lock().unwrap().push(params["request_id"].clone());
            Ok(json!({"cancelled": true}))
        }
        "other" => Ok(json!("next")),
        _ => Err((-32601, "method not found".to_owned())),
    }));
    client.initialize().unwrap();
    let error = client
        .call("slow", json!({}), Duration::from_millis(20))
        .unwrap_err();
    assert!(error.to_string().contains("no answer"));
    // The next answer arrives after the server handled the cancellation
    // and skips the late answer of the slow request.
    let next = client.call("other", json!({}), CALL_TIMEOUT).unwrap();
    assert_eq!(next, json!("next"));
    assert_eq!(*cancelled.lock().unwrap(), [json!(2)]);
}

#[test]
fn rejects_another_protocol() {
    let (client_reader, mut server_writer) = std::io::pipe().unwrap();
    let (_server_reader, client_writer) = std::io::pipe().unwrap();
    writeln!(
        server_writer,
        r#"{{"jsonrpc":"2.0","id":1,"result":{{"protocol":"other/2"}}}}"#
    )
    .unwrap();
    let mut client = RpcClient::from_streams(
        Box::new(client_writer),
        Box::new(BufReader::new(client_reader)),
    );
    assert!(client.initialize().is_err());
    drop(server_writer);
    let error = client.call("next", json!({}), CALL_TIMEOUT).unwrap_err();
    assert!(error.to_string().contains("closed"));
}

#[cfg(unix)]
#[test]
fn the_server_runs_in_the_same_locale_and_time_zone_as_the_shells() {
    let scratch = tempfile::tempdir().unwrap();
    let script = r#"read -r line; printf '{"jsonrpc":"2.0","id":1,"result":{"protocol":"nurt-rpc/1","env":"%s %s %s"}}\n' "$LC_ALL" "$TZ" "$HOME"; read -r line; printf '{"jsonrpc":"2.0","id":2,"result":{}}\n'"#;
    std::fs::write(scratch.path().join("server.sh"), script).unwrap();
    let mut spec = ProcessSpec::new(
        "sh",
        vec!["server.sh".to_owned()],
        scratch.path().to_path_buf(),
        CALL_TIMEOUT,
    );
    spec.env = run_environment(&scratch.path().join("home"));
    let mut client = RpcClient::spawn(&spec).unwrap();
    let result = client.initialize().unwrap();
    let home = scratch.path().join("home");
    assert_eq!(
        result["env"],
        format!("C.UTF-8 UTC {}", home.display()).as_str()
    );
    client.shutdown();
}

#[cfg(unix)]
#[test]
fn launches_a_server_process_with_isolated_state() {
    let scratch = tempfile::tempdir().unwrap();
    let script = r#"read -r line; printf '{"jsonrpc":"2.0","id":1,"result":{"protocol":"nurt-rpc/1","state":"%s"}}\n' "$NURT_STATE_DIR"; read -r line; printf '{"jsonrpc":"2.0","id":2,"result":{}}\n'"#;
    std::fs::write(scratch.path().join("server.sh"), script).unwrap();
    let launcher = CommandLauncher::new("sh server.sh").unwrap();
    let client = launcher.launch(scratch.path()).unwrap();
    assert!(scratch.path().join("config/config.toml").is_file());
    assert!(scratch.path().join("home").is_dir());
    client.shutdown();
    assert!(CommandLauncher::new("").is_err());
    let missing = CommandLauncher::new("nurt-bench-no-such-server").unwrap();
    assert!(missing.launch(scratch.path()).is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
