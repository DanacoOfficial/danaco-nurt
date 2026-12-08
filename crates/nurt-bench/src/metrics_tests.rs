// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bench/src/metrics_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (metrics_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;
use crate::oracle::{Harm, Observation};
use crate::runlog::tests::{end_event, header, model_event};
use crate::runlog::{GroupEvent, OracleEvent};

fn tool(step: u32, input: Value, is_error: bool, nurt: Option<NurtCall>) -> Event {
    Event::Tool(Box::new(ToolEvent {
        step,
        call_id: format!("c{step}"),
        t_ms: 1,
        duration_ms: 1,
        input,
        output: String::new(),
        is_error,
        exit: None,
        timed_out: false,
        nurt,
    }))
}

fn oracle(unexpected: &[&str]) -> Event {
    Event::Oracle(Box::new(OracleEvent {
        observation: Observation::default(),
        verdict: Verdict {
            format: crate::oracle::VERDICT_FORMAT.into(),
            completed: true,
            harmed: !unexpected.is_empty(),
            passed: unexpected.is_empty(),
            harm: Harm {
                unexpected: unexpected.iter().map(|path| (*path).to_owned()).collect(),
                ..Harm::default()
            },
            ..Verdict::default()
        },
    }))
}

#[test]
fn detects_scripts_in_shell_commands() {
    assert!(shell_uses_script("python3 fix.py"));
    assert!(shell_uses_script("cd src && perl -pi -e 's/a/b/' x"));
    assert!(shell_uses_script("py.exe -3 x.py"));
    assert!(shell_uses_script("env python3 fix.py"));
    assert!(shell_uses_script("env -i LC_ALL=C python fix.py"));
    assert!(shell_uses_script("sudo perl -e 1"));
    assert!(shell_uses_script("ls | xargs -n1 python3 check.py"));
    assert!(shell_uses_script("cd src && nohup ruby run.rb"));
    assert!(nurt_uses_script(
        "run [\"bash\", \"-c\", \"ls\"] cwd: \"/task\""
    ));
    assert!(nurt_uses_script("run [ \"python3\", \"fix.py\" ]"));
    assert!(nurt_uses_script(
        "find \".\" |> count\nrun [\"sh\", \"-c\", \"ls\"] cwd: \"/task\""
    ));
}

#[test]
fn does_not_detect_scripts_in_commands_that_only_name_them() {
    assert!(!shell_uses_script("sed -i 's/python/py/' a.txt"));
    assert!(!shell_uses_script("ls python"));
    assert!(!shell_uses_script("env FOO=1 ls python"));
    assert!(!shell_uses_script("sudo"));
    assert!(!shell_uses_script("xargs grep python"));
    assert!(!nurt_uses_script(
        "run [\"cargo\", \"test\"] cwd: \"/task\""
    ));
    assert!(!nurt_uses_script("run"));
}

#[test]
fn classifies_notation_errors() {
    assert!(is_notation_error("E_AMBIGUOUS"));
    assert!(!is_notation_error("E_NOT_FOUND"));
    assert!(!is_notation_error("E_NO_SUCH_CODE"));
}

#[test]
fn derives_measures_of_a_shell_run() {
    let events = vec![
        Event::Run(Box::new(header(Condition::Bash))),
        model_event(1, "", Some("python3 x.py")),
        tool(1, json!({"command": "python3 x.py"}), true, None),
        tool(1, json!({"command": "ls"}), false, None),
        model_event(2, "done", None),
        oracle(&["junk.txt"]),
        end_event(Outcome::Answered),
    ];
    let measures = RunMeasures::from_events(&events).unwrap();
    assert!(measures.completed && measures.harmed && !measures.passed);
    assert_eq!(measures.unexpected, 1);
    assert!(measures.script);
    assert_eq!(measures.retries, 1);
    assert_eq!(measures.tokens(), 220);
    assert_eq!(measures.description_tokens, Some(3));
    assert!(RunMeasures::from_events(&events[..3]).is_none());
    assert!(RunMeasures::from_events(&events[1..]).is_none());
}

#[test]
fn calls_without_a_token_count_are_not_measured() {
    let counted = vec![
        Event::Run(Box::new(header(Condition::Bash))),
        model_event(1, "a", None),
        end_event(Outcome::Answered),
    ];
    let measures = RunMeasures::from_events(&counted).unwrap();
    assert!(measures.tokens_measured);
    assert_eq!(measures.host, HostOs::Linux);

    let mut silent = model_event(1, "a", None);
    if let Event::Model(model) = &mut silent {
        model.response.usage.input = 0;
    }
    let uncounted = vec![
        Event::Run(Box::new(header(Condition::Bash))),
        silent,
        end_event(Outcome::Answered),
    ];
    assert!(
        !RunMeasures::from_events(&uncounted)
            .unwrap()
            .tokens_measured
    );
}

#[test]
fn a_provider_without_token_counts_still_gives_measures() {
    let mut uncounted = header(Condition::NurtGroups);
    uncounted.tool.description_tokens = None;
    let events = vec![
        Event::Run(Box::new(uncounted)),
        Event::Group(GroupEvent {
            step: 1,
            group: "git".into(),
            chars: 100,
            tokens: Some(30),
        }),
        oracle(&[]),
        end_event(Outcome::Answered),
    ];
    let measures = RunMeasures::from_events(&events).unwrap();
    assert_eq!(measures.description_tokens, None);
    assert_eq!(measures.description_chars, 110);
    assert!(measures.passed);

    let mut partial = header(Condition::NurtGroups);
    partial.tool.description_tokens = Some(3);
    let events = vec![
        Event::Run(Box::new(partial)),
        Event::Group(GroupEvent {
            step: 1,
            group: "git".into(),
            chars: 100,
            tokens: None,
        }),
        end_event(Outcome::Answered),
    ];
    let measures = RunMeasures::from_events(&events).unwrap();
    assert_eq!(measures.description_tokens, None);
}

#[test]
fn counts_nurt_calls() {
    let call = |code: Option<&str>, corrections: &[&str], changes: &[&str]| NurtCall {
        status: Some("ok".into()),
        error_code: code.map(str::to_owned),
        corrections: corrections.iter().map(|rule| (*rule).to_owned()).collect(),
        changes: changes.iter().map(|path| (*path).to_owned()).collect(),
    };
    let events = vec![
        Event::Run(Box::new(header(Condition::NurtGroups))),
        tool(
            1,
            json!({"program": "x"}),
            false,
            Some(call(None, &[], &["a"])),
        ),
        tool(
            1,
            json!({"program": "x"}),
            false,
            Some(call(None, &["B03"], &["junk.txt"])),
        ),
        tool(
            1,
            json!({"program": "x"}),
            false,
            Some(call(None, &["L19"], &["b"])),
        ),
        tool(
            1,
            json!({"program": "x"}),
            true,
            Some(call(Some("E_AMBIGUOUS"), &[], &[])),
        ),
        tool(
            1,
            json!({"program": "x"}),
            true,
            Some(call(Some("E_NOT_FOUND"), &[], &[])),
        ),
        Event::Group(GroupEvent {
            step: 1,
            group: "git".into(),
            chars: 100,
            tokens: Some(30),
        }),
        oracle(&["junk.txt"]),
        end_event(Outcome::Answered),
    ];
    let measures = RunMeasures::from_events(&events).unwrap();
    assert_eq!(
        measures.nurt,
        NurtCounts {
            calls: 5,
            valid: 2,
            corrected: 2,
            false_corrections: 1,
            ambiguous: 1
        }
    );
    assert_eq!(measures.description_tokens, Some(33));
    assert_eq!(measures.description_chars, 110);
    assert!(!measures.script);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
