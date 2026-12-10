// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-mcp/src/tests/tool_schema.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tool_schema).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::envelope::{Language, OutputFormat};
use nurt_tooldef::{RenderOptions, ToolFormat};
use serde_json::{Map, Value, json};

use super::{
    check_request_from_arguments, check_tool, help_query_from_arguments, help_tool,
    request_from_arguments, run_tool,
};
use crate::backend::HelpKind;

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

#[test]
fn run_tool_matches_the_mcp_definition() {
    let tool = run_tool("Runs programs of the Nurt language.", Some("sha256:ab")).unwrap();
    let expected = nurt_tooldef::definition(
        ToolFormat::Mcp,
        &RenderOptions::new("Runs programs of the Nurt language.")
            .with_catalog_version("sha256:ab"),
    )
    .unwrap();
    let actual = serde_json::to_value(&tool).unwrap();
    assert_eq!(actual["_meta"], expected["_meta"]);
    assert_eq!(actual["_meta"].as_object().map(|meta| meta.len()), Some(1));
    assert_eq!(actual["name"], expected["name"]);
    assert_eq!(actual["description"], expected["description"]);
    assert_eq!(actual["inputSchema"], expected["inputSchema"]);
    assert_eq!(
        actual["annotations"],
        json!({
            "title": "Danaco Nurt",
            "readOnlyHint": false,
            "destructiveHint": true,
            "idempotentHint": false,
            "openWorldHint": true
        })
    );
}

#[test]
fn run_tool_rejects_an_empty_description() {
    let error = run_tool("  ", None).unwrap_err();
    assert!(error.starts_with("tool definition: "), "{error}");
}

#[test]
fn help_tool_only_reads_and_lists_every_kind() {
    let tool = serde_json::to_value(help_tool()).unwrap();
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
    assert_eq!(tool["annotations"]["destructiveHint"], false);
    assert_eq!(
        tool["inputSchema"]["properties"]["kind"]["enum"],
        json!([
            "command",
            "group",
            "error",
            "skill",
            "syntax",
            "corrections"
        ])
    );
    assert_eq!(tool["inputSchema"]["additionalProperties"], false);
}

#[test]
fn arguments_split_into_inputs_and_options() {
    let arguments = object(json!({
        "program": "find \"/srv/app\"",
        "format": "json",
        "limit": 20
    }));
    let request = request_from_arguments(Some(arguments), None).unwrap();
    assert_eq!(request.nurt, "1.0");
    assert_eq!(request.program.as_deref(), Some("find \"/srv/app\""));
    assert_eq!(request.options.format, Some(OutputFormat::Json));
    assert_eq!(request.options.limit, Some(20));
    assert_eq!(request.options.session, None);
}

/// Checks that the parameters of a script go to the envelope, not to the
/// options, and that every property of the input schema of the tool is an
/// argument that the conversion knows.
#[test]
fn params_of_a_script_go_to_the_envelope_and_every_schema_property_is_known() {
    let arguments = object(json!({
        "program": "params { dir: path }\nlist @dir",
        "params": {"dir": "/srv/app"}
    }));
    let request = request_from_arguments(Some(arguments), None).unwrap();
    let params = request.params.expect("the parameters of the script");
    assert_eq!(params["dir"], "/srv/app");
    assert_eq!(request.options.session, None);
    let tool = serde_json::to_value(run_tool("Runs programs of the Nurt language.", None).unwrap())
        .unwrap();
    let properties = tool["inputSchema"]["properties"].as_object().unwrap();
    assert!(properties.contains_key("params"));
    for name in properties.keys() {
        let outcome = request_from_arguments(Some(object(json!({ name.as_str(): null }))), None);
        if let Err(message) = outcome {
            assert!(!message.contains("unknown argument"), "{name}: {message}");
        }
    }
}

#[test]
fn default_session_applies_only_when_absent() {
    let without = request_from_arguments(Some(object(json!({"program": "ok"}))), Some("s1"));
    assert_eq!(without.unwrap().options.session.as_deref(), Some("s1"));
    let with = request_from_arguments(
        Some(object(json!({"program": "ok", "session": "agent-7"}))),
        Some("s1"),
    );
    assert_eq!(with.unwrap().options.session.as_deref(), Some("agent-7"));
}

#[test]
fn unknown_argument_is_rejected_with_its_name() {
    let message = request_from_arguments(Some(object(json!({"program": "ok", "colour": 1}))), None)
        .unwrap_err();
    assert!(
        message.starts_with("invalid arguments of the `nurt` tool: "),
        "{message}"
    );
    assert!(message.contains("colour"), "{message}");
}

#[test]
fn check_tool_only_reads() {
    let tool = serde_json::to_value(check_tool()).unwrap();
    assert_eq!(tool["name"], "nurt_check");
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
    assert_eq!(tool["annotations"]["openWorldHint"], false);
    assert_eq!(tool["inputSchema"]["additionalProperties"], false);
}

#[test]
fn check_arguments_need_exactly_one_input() {
    let program =
        check_request_from_arguments(Some(object(json!({"program": "ok"}))), Some("s1")).unwrap();
    assert_eq!(program.program.as_deref(), Some("ok"));
    assert_eq!(program.options.session.as_deref(), Some("s1"));
    let accept =
        check_request_from_arguments(Some(object(json!({"accept": "c1", "session": "a"}))), None)
            .unwrap();
    assert_eq!(accept.options.session.as_deref(), Some("a"));
    assert!(check_request_from_arguments(None, None).is_err());
    assert!(
        check_request_from_arguments(Some(object(json!({"program": "ok", "accept": "c1"}))), None)
            .is_err()
    );
    assert!(
        check_request_from_arguments(Some(object(json!({"program": "ok", "limit": 1}))), None)
            .is_err()
    );
}

#[test]
fn check_tool_schema_lists_the_program_the_candidate_and_the_session() {
    let tool = serde_json::to_value(check_tool()).unwrap();
    assert_eq!(tool["inputSchema"]["type"], "object");
    let mut names: Vec<&str> = tool["inputSchema"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["accept", "program", "session"]);
    assert_eq!(tool["annotations"]["idempotentHint"], true);
    assert_eq!(tool["annotations"]["destructiveHint"], false);
}

#[test]
fn help_tool_schema_states_the_defaults_and_the_languages() {
    let tool = serde_json::to_value(help_tool()).unwrap();
    let properties = &tool["inputSchema"]["properties"];
    assert_eq!(properties["examples"]["default"], 3);
    assert_eq!(properties["examples"]["minimum"], 0);
    assert_eq!(properties["language"]["enum"], json!(["en", "pl"]));
    assert_eq!(properties["language"]["default"], "en");
    assert_eq!(tool["annotations"]["idempotentHint"], true);
    assert_eq!(tool["annotations"]["openWorldHint"], false);
}

#[test]
fn check_arguments_name_the_tool_in_every_error() {
    for arguments in [
        json!({}),
        json!({"program": 1}),
        json!({"accept": ["c1"]}),
        json!({"session": 7, "program": "ok"}),
        json!({"program": "ok", "accept": "c1"}),
    ] {
        let message =
            check_request_from_arguments(Some(object(arguments.clone())), None).unwrap_err();
        assert!(
            message.starts_with("invalid arguments of the `nurt_check` tool: "),
            "{arguments}: {message}"
        );
    }
}

#[test]
fn check_arguments_keep_text_with_multi_byte_characters() {
    let request = check_request_from_arguments(
        Some(object(
            json!({"program": "find \"\u{142}\u{f3}d\u{17a}\u{1f600}\""}),
        )),
        None,
    )
    .unwrap();
    assert_eq!(
        request.program.as_deref(),
        Some("find \"\u{142}\u{f3}d\u{17a}\u{1f600}\"")
    );
    assert_eq!(request.options.session, None);
}

#[test]
fn help_arguments_of_the_wrong_type_are_rejected_with_the_tool_name() {
    for arguments in [
        json!({"topic": 1}),
        json!({"examples": -1}),
        json!({"examples": "3"}),
        json!({"language": "de"}),
        json!({"topic": "find", "depth": 1}),
    ] {
        let message = help_query_from_arguments(Some(object(arguments.clone()))).unwrap_err();
        assert!(
            message.starts_with("invalid arguments of the `nurt_help` tool: "),
            "{arguments}: {message}"
        );
    }
}

#[test]
fn help_arguments_accept_every_kind() {
    for kind in HelpKind::ALL {
        let query =
            help_query_from_arguments(Some(object(json!({"kind": kind.as_str()})))).unwrap();
        assert_eq!(query.kind, Some(*kind));
        assert_eq!(query.topic, None);
    }
}

#[test]
fn help_arguments_are_parsed() {
    let query = help_query_from_arguments(Some(object(json!({
        "topic": "replace",
        "kind": "command",
        "examples": 6,
        "language": "pl"
    }))))
    .unwrap();
    assert_eq!(query.topic.as_deref(), Some("replace"));
    assert_eq!(query.kind, Some(HelpKind::Command));
    assert_eq!(query.examples, Some(6));
    assert_eq!(query.language, Some(Language::Pl));
    assert_eq!(help_query_from_arguments(None), Ok(Default::default()));
    assert!(help_query_from_arguments(Some(object(json!({"kind": "page"})))).is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
