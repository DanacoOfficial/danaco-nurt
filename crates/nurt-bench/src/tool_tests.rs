// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bench/src/tool_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tool_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;

use super::*;
use crate::rpc::testing::connect;

#[cfg(unix)]
#[test]
fn shell_tool_runs_commands_in_the_task_root() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let mut tool: Box<dyn ToolExecutor> = Box::new(ShellTool::new(
        Shell::Bash,
        root.path().to_path_buf(),
        run_environment(home.path()),
        "command".into(),
    ));
    let outcome = tool
        .call(
            &json!({"command": "printf x > a.txt; printf \"$TZ\"; echo oops >&2; exit 2"}),
            Duration::from_secs(10),
        )
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.path().join("a.txt")).unwrap(),
        "x"
    );
    assert_eq!(outcome.output, "UTC\n[stderr]\noops\n[exit code 2]");
    assert!(outcome.is_error);
    assert_eq!(outcome.exit, Some(2));
    let missing = tool
        .call(&json!({"cmd": "ls"}), Duration::from_secs(1))
        .unwrap();
    assert!(missing.is_error);
    let slow = tool
        .call(&json!({"command": "sleep 3"}), Duration::from_millis(100))
        .unwrap();
    assert!(slow.timed_out);
    assert!(slow.output.contains("time limit"));
    tool.finish();
}

#[test]
fn formats_shell_output() {
    let output = process::ProcessOutput {
        code: Some(0),
        stdout: b"a\n".to_vec(),
        stderr: Vec::new(),
        timed_out: false,
        duration: Duration::ZERO,
    };
    assert_eq!(shell_output(&output, Duration::from_secs(1)), "a\n");
    let signal = process::ProcessOutput {
        code: None,
        stdout: Vec::new(),
        ..output
    };
    assert_eq!(
        shell_output(&signal, Duration::from_secs(1)),
        "[terminated by a signal]"
    );
}

#[test]
fn shells_use_profiles_free_invocations() {
    let spec = Shell::Pwsh.spec("Get-Date", Path::new("/tmp"), &[], Duration::from_secs(1));
    assert_eq!(spec.program, "pwsh");
    assert_eq!(
        spec.args,
        ["-NoProfile", "-NonInteractive", "-Command", "Get-Date"]
    );
    assert_eq!(Shell::of_host(HostOs::Macos), Shell::Bash);
    assert_eq!(Shell::of_host(HostOs::Windows), Shell::Pwsh);
}

fn server() -> RpcClient {
    connect(Arc::new(|method: &str, params: &Value| match method {
        "check" => Ok(
            json!({"bound": {"statements": [{"head": {"t": "stage", "name": "find"},
                "stages": [{"t": "stage", "name": "git.status"}]}]}}),
        ),
        "describe" => Ok(json!({"description": {
            "text": format!("about {}", params["subject"].as_str().unwrap())
        }})),
        "run" if params["program"] == "hang" => {
            std::thread::sleep(Duration::from_millis(1500));
            Ok(json!(null))
        }
        "run" if params["program"] == "bad" => Ok(json!({
            "nurt": "1.0",
            "report": {"nurt": "1.0", "status": "failed", "kind": "remove",
                       "error": {"code": "E_AMBIGUOUS", "message": "two candidates"}}
        })),
        "run" => Ok(json!({
            "nurt": "1.0",
            "report": {
                "nurt": "1.0", "status": "ok", "kind": "move",
                "corrections": [{"rule": "B03"}],
                "changes": [{"action": "rename", "path": "b.txt", "from": "a.txt"}],
                "base": params["options"]["base"]
            },
            "rendered": {"format": "text", "text": format!("moved in {}", params["options"]["base"].as_str().unwrap())}
        })),
        _ => Err((-32601, "unknown".to_owned())),
    }))
}

#[test]
fn nurt_tool_sets_base_and_reads_the_report() {
    let root = Path::new("/home/user/task");
    let mut tool: Box<dyn ToolExecutor> = Box::new(NurtTool::new(server(), root, false));
    let outcome = tool
        .call(
            &json!({"program": "mv a.txt b.txt"}),
            Duration::from_secs(5),
        )
        .unwrap();
    assert_eq!(outcome.output, "moved in /home/user/task");
    assert!(!outcome.is_error);
    let call = outcome.nurt.unwrap();
    assert_eq!(call.status.as_deref(), Some("ok"));
    assert_eq!(call.corrections, ["B03"]);
    assert_eq!(call.changes, ["b.txt", "a.txt"]);
    assert!(outcome.loaded_groups.is_empty());
    let failed = tool
        .call(&json!({"program": "bad"}), Duration::from_secs(5))
        .unwrap();
    assert!(failed.is_error);
    assert_eq!(
        failed.nurt.unwrap().error_code.as_deref(),
        Some("E_AMBIGUOUS")
    );
    assert!(failed.output.contains("E_AMBIGUOUS"));
    tool.finish();
}

#[test]
fn nurt_tool_rejects_invalid_arguments() {
    let mut tool = NurtTool::new(server(), Path::new("/r"), false);
    let outcome = tool.call(&json!("find"), Duration::from_secs(5)).unwrap();
    assert!(outcome.is_error && outcome.output.contains("object"));
    let unknown = tool
        .call(
            &json!({"program": "x", "colour": 1}),
            Duration::from_secs(5),
        )
        .unwrap();
    assert!(unknown.is_error && unknown.output.contains("invalid arguments"));
}

#[test]
fn nurt_tool_loads_each_group_once() {
    let mut tool = NurtTool::new(server(), Path::new("/r"), true);
    let first = tool
        .call(&json!({"program": "git.status"}), Duration::from_secs(5))
        .unwrap();
    assert_eq!(
        first.loaded_groups,
        [("git".to_owned(), "about git".to_owned())]
    );
    let second = tool
        .call(&json!({"program": "git.log"}), Duration::from_secs(5))
        .unwrap();
    assert!(second.loaded_groups.is_empty());
}

#[test]
fn nurt_tool_reports_a_run_beyond_the_time_limit() {
    let mut tool = NurtTool::new(server(), Path::new("/r"), false);
    let outcome = tool
        .call(&json!({"program": "hang"}), Duration::from_secs(1))
        .unwrap();
    assert!(outcome.timed_out && outcome.is_error);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
