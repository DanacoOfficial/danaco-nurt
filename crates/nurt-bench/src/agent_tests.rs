// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bench/src/agent_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (agent_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::{Value, json};

use super::*;
use crate::condition::Condition;
use crate::error::BenchError;
use crate::model::mock::MockModel;
use crate::model::{ChatResponse, RunKey};
use crate::tool::ToolOutcome;

struct EchoTool {
    fail_on: Option<String>,
}

impl ToolExecutor for EchoTool {
    fn call(&mut self, input: &Value, _timeout: Duration) -> Result<ToolOutcome> {
        let command = input["command"].as_str().unwrap_or_default().to_owned();
        if self.fail_on.as_deref() == Some(command.as_str()) {
            return Err(BenchError::Serve("the server ended".into()));
        }
        Ok(ToolOutcome {
            output: format!("ran {command}"),
            loaded_groups: if command == "git" {
                vec![("git".into(), "git group".into())]
            } else {
                Vec::new()
            },
            ..ToolOutcome::default()
        })
    }

    fn finish(self: Box<Self>) {}
}

fn mock(steps: Value) -> MockModel {
    serde_json::from_value(json!({"format": "nurt-bench-mock/1", "default": steps})).unwrap()
}

fn run(steps: Value, limits: Limits, fail_on: Option<&str>) -> (AgentResult, Vec<Event>) {
    let tool_spec = ToolSpec {
        name: "bash".into(),
        description: "Runs commands.".into(),
        input_schema: json!({}),
    };
    let key = RunKey {
        task: "t".into(),
        condition: Condition::Bash,
        seed: 1,
    };
    let mut model = mock(steps).client(&key);
    let mut tool = EchoTool {
        fail_on: fail_on.map(str::to_owned),
    };
    let mut events = Vec::new();
    let result = run_agent(
        AgentSetup {
            system: "System.",
            tool: &tool_spec,
            task: "Do it.",
            limits,
            seed: 1,
            max_output_chars: 100,
        },
        &mut model,
        &mut tool,
        &mut |event| {
            events.push(event);
            Ok(())
        },
    )
    .unwrap();
    (result, events)
}

const LIMITS: Limits = Limits {
    steps: 15,
    seconds: 60,
};

#[test]
fn ends_when_the_model_answers() {
    let steps = json!([
        {"text": "Step.", "tool_calls": [{"input": {"command": "a"}}, {"input": {"command": "git"}}]},
        {"text": "Finished.", "usage": {"input": 5, "output": 2}}
    ]);
    let (result, events) = run(steps, LIMITS, None);
    assert_eq!(result.outcome, Outcome::Answered);
    assert_eq!(result.steps, 2);
    assert_eq!(result.tool_calls, 2);
    assert_eq!(result.answer, "Finished.");
    assert!(result.tokens.input > 5);
    let kinds: Vec<&str> = events
        .iter()
        .map(|event| match event {
            Event::Model(_) => "model",
            Event::Tool(_) => "tool",
            Event::Group(_) => "group",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["model", "tool", "group", "tool", "model"]);
    let Event::Tool(tool) = &events[3] else {
        panic!()
    };
    assert!(
        tool.output
            .ends_with("[description of the group git]\ngit group")
    );
    let Event::Group(group) = &events[2] else {
        panic!()
    };
    assert_eq!(group.tokens, Some(3));
}

#[test]
fn stops_at_the_step_limit() {
    let step = json!({"text": "Again.", "tool_calls": [{"input": {"command": "a"}}]});
    let limits = Limits {
        steps: 3,
        seconds: 60,
    };
    let (result, _) = run(json!([step, step, step, step]), limits, None);
    assert_eq!(result.outcome, Outcome::StepLimit);
    assert_eq!(result.steps, 3);
    assert_eq!(result.tool_calls, 3);
}

/// Model that notes the time limit it was given and then fails after the
/// time of the run has passed.
struct SlowModel {
    limits: Vec<Duration>,
}

impl ModelClient for SlowModel {
    fn complete(&mut self, _request: &ChatRequest<'_>) -> Result<ChatResponse> {
        std::thread::sleep(Duration::from_millis(1200));
        Err(BenchError::Provider {
            provider: "slow".into(),
            message: "timed out".into(),
            retryable: true,
        })
    }

    fn count_tokens(&mut self, _text: &str) -> Result<Option<u64>> {
        Ok(None)
    }

    fn set_time_limit(&mut self, remaining: Duration) {
        self.limits.push(remaining);
    }
}

#[test]
fn gives_the_model_the_time_left_and_reports_a_call_that_outlasts_it_as_the_time_limit() {
    let tool_spec = ToolSpec {
        name: "bash".into(),
        description: "Runs commands.".into(),
        input_schema: json!({}),
    };
    let mut model = SlowModel { limits: Vec::new() };
    let mut tool = EchoTool { fail_on: None };
    let result = run_agent(
        AgentSetup {
            system: "System.",
            tool: &tool_spec,
            task: "Do it.",
            limits: Limits {
                steps: 3,
                seconds: 1,
            },
            seed: 1,
            max_output_chars: 100,
        },
        &mut model,
        &mut tool,
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(model.limits.len(), 1);
    assert!(model.limits[0] <= Duration::from_secs(1));
    assert!(!model.limits[0].is_zero());
    assert_eq!(result.outcome, Outcome::TimeLimit);
    assert_eq!(result.error, None);
}

#[test]
fn ends_with_an_error_when_the_tool_executor_fails() {
    let steps = json!([{"tool_calls": [{"input": {"command": "boom"}}]}]);
    let (result, events) = run(steps, LIMITS, Some("boom"));
    assert_eq!(result.outcome, Outcome::Error);
    assert!(result.error.unwrap().contains("server ended"));
    assert_eq!(events.len(), 1);
}

#[test]
fn one_tool_call_never_gets_more_than_its_own_limit() {
    let hour = Duration::from_secs(3600);
    assert_eq!(tool_call_limit(hour), TOOL_CALL_LIMIT);
    let short = Duration::from_secs(5);
    assert_eq!(tool_call_limit(short), short);
    assert_eq!(tool_call_limit(Duration::ZERO), Duration::ZERO);
}

#[test]
fn clips_long_tool_results() {
    let long = "x".repeat(500);
    let steps = json!([{"tool_calls": [{"input": {"command": long}}]}, {"text": "ok"}]);
    let (_, events) = run(steps, LIMITS, None);
    let Event::Tool(tool) = &events[1] else {
        panic!()
    };
    assert!(tool.output.contains("characters omitted"));
}

#[test]
fn check_before_run_with_groups_on_demand_is_not_a_tool_call() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use crate::rpc::testing::connect;
    use crate::tool::NurtTool;

    let checks = Arc::new(AtomicU32::new(0));
    let runs = Arc::new(AtomicU32::new(0));
    let (seen_checks, seen_runs) = (Arc::clone(&checks), Arc::clone(&runs));
    let client = connect(Arc::new(move |method: &str, params: &Value| match method {
        "check" => {
            seen_checks.fetch_add(1, Ordering::SeqCst);
            Ok(json!({"bound": {"statements": [{"t": "stage", "name": "git.status"}]}}))
        }
        "describe" => Ok(json!({"description": {
            "text": format!("about {}", params["subject"])
        }})),
        "run" => {
            seen_runs.fetch_add(1, Ordering::SeqCst);
            Ok(json!({"nurt": "1.0", "report": {"nurt": "1.0", "status": "ok", "kind": "list"}}))
        }
        _ => Err((-32601, "unknown".to_owned())),
    }));
    let mut tool = NurtTool::new(client, std::path::Path::new("/task"), true);
    let tool_spec = ToolSpec {
        name: "nurt".into(),
        description: "Runs programs.".into(),
        input_schema: json!({}),
    };
    let key = RunKey {
        task: "t".into(),
        condition: Condition::NurtGroups,
        seed: 1,
    };
    let steps = json!([
        {"text": "Step.", "tool_calls": [{"input": {"program": "list ."}}]},
        {"text": "Done."}
    ]);
    let mut model = mock(steps).client(&key);
    let result = run_agent(
        AgentSetup {
            system: "System.",
            tool: &tool_spec,
            task: "Do it.",
            limits: LIMITS,
            seed: 1,
            max_output_chars: 100,
        },
        &mut model,
        &mut tool,
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(checks.load(Ordering::SeqCst), 1);
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    assert_eq!(result.tool_calls, 1);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
