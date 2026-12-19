// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-remote/src/tests/stages.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (stages).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::stage::ArgValue;

use super::*;

fn args(command: &str, values: &[(&str, Value)]) -> BoundArgs {
    values
        .iter()
        .fold(BoundArgs::new(command), |args, (name, value)| {
            args.with(*name, ArgValue::Value(value.clone()), false)
        })
}

fn word(text: &str) -> Value {
    Value::Text(text.to_owned())
}

fn no_env(_: &str) -> Option<String> {
    None
}

#[test]
fn the_two_commands_are_effect_stages_in_catalog_order() {
    let found = stages();
    let names: Vec<String> = found
        .iter()
        .map(|stage| stage.descriptor().command)
        .collect();
    assert_eq!(names, [RUN, EXEC]);
    assert!(found.iter().all(|stage| stage.as_effect().is_some()));
}

#[test]
fn a_run_needs_a_program_and_an_exec_a_command() {
    let run = args(RUN, &[("host", word("h")), ("program", word("list \"/\""))]);
    let asked = request(RUN, &run, &no_env).unwrap();
    assert_eq!(asked.text, "list \"/\"");
    assert!(!asked.dry);
    let exec = args(EXEC, &[("host", word("h")), ("command", word("uname -a"))]);
    assert_eq!(request(EXEC, &exec, &no_env).unwrap().text, "uname -a");
    let wrong = args(EXEC, &[("host", word("h")), ("program", word("x"))]);
    assert!(request(EXEC, &wrong, &no_env).is_err());
}

#[test]
fn dry_is_read_for_a_run_only() {
    let run = args(
        RUN,
        &[
            ("host", word("h")),
            ("program", word("p")),
            ("dry", Value::Bool(true)),
        ],
    );
    assert!(request(RUN, &run, &no_env).unwrap().dry);
}

#[test]
fn the_static_check_names_ssh_or_the_network_target() {
    let ssh = request(
        RUN,
        &args(RUN, &[("host", word("h")), ("program", word("p"))]),
        &no_env,
    )
    .unwrap();
    assert_eq!(static_info(&ssh.target).programs[0].program, "ssh");
    let winrm = request(
        RUN,
        &args(
            RUN,
            &[
                ("host", word("win")),
                ("program", word("p")),
                ("via", word("winrm")),
                ("user", word("u")),
                ("password", word("p")),
            ],
        ),
        &no_env,
    )
    .unwrap();
    let info = static_info(&winrm.target);
    assert_eq!(info.network[0].host, "win");
    assert_eq!(info.network[0].port, Some(5986));
}

#[test]
fn the_marker_names_the_host_and_keeps_the_password_out() {
    let target = args::target(
        &args(
            RUN,
            &[
                ("host", word("win")),
                ("via", word("winrm")),
                ("user", word("u")),
                ("password", word("hunter2")),
            ],
        ),
        &no_env,
    )
    .unwrap();
    let entry = marker(&target, RUN);
    assert_eq!(entry.path.as_deref(), Some("remote:win"));
    assert!(!format!("{entry:?}").contains("hunter2"));
}

#[test]
fn an_exec_record_has_the_streams_and_the_code() {
    let target = args::target(
        &args(EXEC, &[("host", word("h")), ("command", word("c"))]),
        &no_env,
    )
    .unwrap();
    let record = exec_record(
        &target,
        &Outcome {
            code: Some(2),
            stdout: b"out".to_vec(),
            stderr: b"err".to_vec(),
        },
    );
    assert_eq!(record.get("exit_code"), Some(&Value::Int(2)));
    assert_eq!(record.get("stdout"), Some(&Value::Text("out".to_owned())));
}

#[test]
fn the_remote_engine_is_started_on_its_standard_streams() {
    let asked = request(
        RUN,
        &args(RUN, &[("host", word("h")), ("program", word("p"))]),
        &no_env,
    )
    .unwrap();
    // `serve` refuses to start without `--stdio` or `--socket`.
    assert_eq!(
        remote_words(&asked.target),
        ["nurt", "serve", "--stdio", "--framing", "ndjson"]
    );
}

#[test]
fn an_unanswered_conversation_names_its_code_once_on_one_line() {
    let error = protocol::answer("").unwrap_err();
    let usage = "nurt: `serve` needs `--stdio` or `--socket <path>`\nusage: nurt serve\n";
    let failed = unanswered(error.clone(), "", usage);
    assert_eq!(failed.code(), ErrorCode::ExternalFailed);
    assert!(!failed.message.contains('\n'), "{}", failed.message);
    assert!(
        !failed.message.contains("E_EXTERNAL_FAILED"),
        "{}",
        failed.message
    );
    assert!(
        failed
            .message
            .ends_with(": nurt: `serve` needs `--stdio` or `--socket <path>`"),
        "{}",
        failed.message
    );
    assert_eq!(
        failed.details["stderr"],
        serde_json::json!([
            "nurt: `serve` needs `--stdio` or `--socket <path>`",
            "usage: nurt serve"
        ])
    );
    // No message of the engine in the output: nothing ran on the remote side.
    assert_eq!(failed.details[STARTED_DETAIL], serde_json::json!(false));
    let answered = unanswered(error, "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n", "");
    assert!(!answered.details.contains_key(STARTED_DETAIL));
    assert!(!answered.details.contains_key("stderr"));
}

/// Covers the case: the mode comes from the call, then from the configuration, and WinRM keeps the installed engine.
#[test]
fn the_mode_comes_from_the_call_then_from_the_configuration() {
    let config = RemoteConfig::default();
    let plain = request(
        RUN,
        &args(RUN, &[("host", word("h")), ("program", word("p"))]),
        &no_env,
    )
    .unwrap();
    assert_eq!(
        engine_options(&plain, &config).unwrap().mode,
        EngineMode::Auto
    );
    let upload = request(
        RUN,
        &args(
            RUN,
            &[
                ("host", word("h")),
                ("program", word("p")),
                ("engine", Value::Enum("upload".to_owned())),
            ],
        ),
        &no_env,
    )
    .unwrap();
    assert_eq!(
        engine_options(&upload, &config).unwrap().mode,
        EngineMode::Upload
    );
    let winrm = |extra: &[(&str, Value)]| {
        let mut values = vec![
            ("host", word("win")),
            ("program", word("p")),
            ("via", word("winrm")),
            ("user", word("u")),
            ("password", word("p")),
        ];
        values.extend(extra.iter().cloned());
        request(RUN, &args(RUN, &values), &no_env)
    };
    let auto = winrm(&[]).unwrap();
    assert_eq!(
        engine_options(&auto, &config).unwrap().mode,
        EngineMode::Installed
    );
    let Err(refused) = winrm(&[("engine", Value::Enum("upload".to_owned()))]) else {
        panic!("WinRM uploads no engine");
    };
    assert_eq!(refused.code(), ErrorCode::Unsupported);
    assert_eq!(refused.problem.as_deref(), Some("engine_via_winrm"));
}

/// Covers the case: the preview names the engine of the mode.
#[test]
fn the_preview_names_the_engine_of_the_mode() {
    let asked = request(
        RUN,
        &args(RUN, &[("host", word("h")), ("program", word("disks"))]),
        &no_env,
    )
    .unwrap();
    assert_eq!(
        action(RUN, &asked, EngineMode::Installed),
        "run `disks` on h"
    );
    assert!(
        action(RUN, &asked, EngineMode::Auto)
            .ends_with("or with a temporary engine when `nurt` is missing")
    );
    assert!(action(RUN, &asked, EngineMode::Upload).ends_with("with a temporary engine"));
    assert_eq!(action(EXEC, &asked, EngineMode::Upload), "run `disks` on h");
}

/// Covers the case: the marker of a temporary engine has its own path and the call that undoes the operation.
#[test]
fn the_marker_of_an_engine_names_the_undo_on_the_host() {
    let asked = request(
        RUN,
        &args(RUN, &[("host", word("web01")), ("program", word("p"))]),
        &no_env,
    )
    .unwrap();
    let uploaded = Uploaded {
        triple: "x86_64-unknown-linux-musl",
        version: Some("0.1.14".to_owned()),
        sha256: "ab".repeat(32),
        bytes: 42,
        origin: crate::engine::source::Origin::Own,
        dir: "/tmp/nurt-rpc.x".to_owned(),
        state: Some("/home/deploy/.local/state/nurt".to_owned()),
    };
    let entry = engine_marker(&asked.target, &uploaded, Some(12));
    assert_eq!(entry.path.as_deref(), Some("remote:web01#engine"));
    let detail = entry.detail.unwrap();
    assert!(
        detail.starts_with(
            "engine uploaded: target=x86_64-unknown-linux-musl version=0.1.14 source=self"
        ),
        "{detail}"
    );
    assert!(
        detail.contains("state=/home/deploy/.local/state/nurt"),
        "{detail}"
    );
    assert!(
        detail.ends_with("remote.run \"web01\" \"undo 12\" engine: auto via: ssh"),
        "{detail}"
    );
    let unknown = engine_marker(&asked.target, &uploaded, None)
        .detail
        .unwrap();
    assert!(unknown.contains("\"history\""), "{unknown}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
