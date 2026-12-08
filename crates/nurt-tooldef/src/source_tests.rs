// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-tooldef/src/source_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (source_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;

fn source(schema: &Value) -> Result<Source, ToolDefError> {
    Source::from_request_schema(&schema.to_string())
}

fn reason(result: Result<Source, ToolDefError>) -> String {
    match result {
        Err(ToolDefError::SourceSchema { reason }) => reason,
        other => panic!("expected a source schema error, got {other:?}"),
    }
}

#[test]
fn published_schema_gives_inputs_then_options() {
    let source = Source::published().unwrap();
    assert_eq!(
        source.inputs,
        ["program", "ast", "cursor", "accept", "params"]
    );
    assert!(source.options.contains(&"preview".to_owned()));
    assert!(!source.options.contains(&"nurt".to_owned()));
    let properties = source.schema["properties"].as_object().unwrap();
    assert!(properties.contains_key("params"));
    assert!(!properties.contains_key("variant"));
    assert!(!properties.contains_key("options"));
    assert_eq!(properties["format"]["default"], "text");
    assert_eq!(source.schema["additionalProperties"], false);
    assert_eq!(source.schema["oneOf"].as_array().unwrap().len(), 4);
}

#[test]
fn sibling_keywords_override_referenced_ones() {
    let schema = json!({
        "type": "object",
        "properties": {
            "program": {"type": "string"},
            "options": {"$ref": "#/$defs/options"}
        },
        "$defs": {
            "options": {"type": "object", "properties": {
                "format": {"$ref": "#/$defs/format", "description": "Format."}
            }},
            "format": {"enum": ["text"], "description": "Replaced."}
        }
    });
    let source = source(&schema).unwrap();
    assert_eq!(
        source.schema["properties"]["format"],
        json!({"enum": ["text"], "description": "Format."})
    );
}

#[test]
fn rejects_text_that_is_not_json() {
    let error = Source::from_request_schema("{").unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with("unsupported request schema: not valid JSON")
    );
}

#[test]
fn rejects_root_that_is_not_an_object() {
    assert_eq!(reason(source(&json!([]))), "the root is not an object");
}

#[test]
fn rejects_unknown_root_keyword() {
    assert_eq!(
        reason(source(&json!({"type": "object", "anyOf": []}))),
        "root keyword `anyOf` is not translated"
    );
    assert_eq!(
        reason(source(&json!({"type": "array"}))),
        "root keyword `type` is not translated"
    );
}

#[test]
fn rejects_required_arguments_at_the_root() {
    assert_eq!(
        reason(source(&json!({"required": ["nurt", "program"]}))),
        "`required` names fields that are arguments of the tool"
    );
    assert_eq!(
        reason(source(&json!({"dependentRequired": 1}))),
        "`dependentRequired` names fields that are arguments of the tool"
    );
}

#[test]
fn rejects_malformed_properties() {
    assert_eq!(
        reason(source(&json!({"properties": []}))),
        "`properties` is not an object"
    );
    assert_eq!(
        reason(source(
            &json!({"properties": {"options": {"type": "object"}}})
        )),
        "`options` has no properties"
    );
    assert_eq!(
        reason(source(&json!({"properties": {
            "limit": {"type": "integer"},
            "options": {"properties": {"limit": {}}}
        }}))),
        "option `limit` has the name of an input"
    );
}

#[test]
fn rejects_unresolvable_references() {
    assert_eq!(
        reason(source(
            &json!({"properties": {"a": {"$ref": "other.json"}}})
        )),
        "reference \"other.json\" is not local"
    );
    assert_eq!(
        reason(source(&json!({"properties": {"a": {"$ref": "#/$defs/b"}}}))),
        "reference \"#/$defs/b\" has no definition"
    );
    assert_eq!(
        reason(source(&json!({
            "properties": {"a": {"$ref": "#/$defs/b"}},
            "$defs": {"b": true}
        }))),
        "reference \"#/$defs/b\" is not a schema object"
    );
    assert_eq!(
        reason(source(&json!({
            "properties": {"a": {"$ref": "#/$defs/b"}},
            "$defs": {"b": {"$ref": "#/$defs/b"}}
        }))),
        "references nest too deeply"
    );
}

#[test]
fn leaves_out_metadata_and_fields_filled_by_the_host() {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "urn:test",
        "title": "Request",
        "description": "Text.",
        "type": "object",
        "required": ["nurt"],
        "dependentRequired": {"variant": ["nurt"]},
        "properties": {
            "nurt": {"type": "string"},
            "variant": {"type": "string"},
            "program": {"type": "string"}
        },
        "additionalProperties": false,
        "oneOf": [{"required": ["program"]}]
    });
    let source = source(&schema).unwrap();
    assert_eq!(source.inputs, ["program"]);
    assert!(source.options.is_empty());
    assert_eq!(
        Value::Object(source.schema),
        json!({
            "type": "object",
            "properties": {"program": {"type": "string"}},
            "additionalProperties": false,
            "oneOf": [{"required": ["program"]}]
        })
    );
}

#[test]
fn rejects_host_only_keywords_that_name_other_fields_or_are_malformed() {
    assert_eq!(
        reason(source(&json!({"dependentRequired": {"program": ["nurt"]}}))),
        "`dependentRequired` names fields that are arguments of the tool"
    );
    assert_eq!(
        reason(source(&json!({"required": "program"}))),
        "`required` names fields that are arguments of the tool"
    );
}

#[test]
fn resolves_references_inside_arrays() {
    let schema = json!({
        "properties": {"a": {"anyOf": [{"$ref": "#/$defs/b"}]}},
        "$defs": {"b": {"type": "string"}}
    });
    assert_eq!(
        source(&schema).unwrap().schema["properties"]["a"],
        json!({"anyOf": [{"type": "string"}]})
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
