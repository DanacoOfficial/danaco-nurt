// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-tooldef/src/rules_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (rules_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;

fn adapted(schema: Value, format: ToolFormat) -> Result<Value, ToolDefError> {
    let Value::Object(root) = schema else {
        panic!("test schema is not an object");
    };
    adapt(root, profile(format)).map(Value::Object)
}

fn sample() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "oneOf": [{"required": ["program"]}, {"required": ["ast"]}, {"required": ["cursor"]}],
        "properties": {
            "program": {"type": "string", "description": "Program text."},
            "ast": {"type": "object", "required": ["nurt"], "description": "Tree."},
            "cursor": {"type": "string", "minLength": 1},
            "limit": {"type": "integer", "minimum": 1, "default": 50},
            "format": {"enum": ["text", "json"], "default": "text"},
            "fields": {"type": "array", "items": {"type": "string", "minLength": 1}}
        }
    })
}

#[test]
fn plain_formats_keep_the_schema_and_describe_the_root_one_of() {
    for format in [
        ToolFormat::Anthropic,
        ToolFormat::OpenAiChat,
        ToolFormat::OpenAiResponses,
        ToolFormat::Mcp,
        ToolFormat::JsonSchema,
    ] {
        let schema = adapted(sample(), format).unwrap();
        let mut expected = sample();
        let expected = expected.as_object_mut().unwrap();
        expected.shift_remove("oneOf");
        assert_eq!(
            schema["description"],
            "Give exactly one of `program`, `ast` or `cursor`."
        );
        assert_eq!(schema["properties"], expected["properties"], "{format}");
        assert_eq!(schema["additionalProperties"], false);
        assert!(schema.get("oneOf").is_none());
    }
}

#[test]
fn root_keywords_come_in_a_fixed_order() {
    let schema = adapted(sample(), ToolFormat::Anthropic).unwrap();
    let keys: Vec<&String> = schema.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        ["type", "description", "properties", "additionalProperties"]
    );
}

#[test]
fn strict_requires_every_property_and_allows_null() {
    let schema = adapted(sample(), ToolFormat::OpenAiChatStrict).unwrap();
    assert_eq!(
        schema["required"],
        json!(["program", "ast", "cursor", "limit", "format", "fields"])
    );
    assert_eq!(schema["additionalProperties"], false);
    let properties = &schema["properties"];
    assert_eq!(
        properties["limit"],
        json!({"type": ["integer", "null"], "minimum": 1, "description": "Default: `50`."})
    );
    assert_eq!(
        properties["format"],
        json!({
            "enum": ["text", "json", null],
            "type": ["string", "null"],
            "description": "Default: `text`."
        })
    );
    assert_eq!(
        properties["cursor"],
        json!({"type": ["string", "null"], "description": "Minimum length: `1`."})
    );
    assert_eq!(
        properties["fields"]["items"],
        json!({"type": "string", "description": "Minimum length: `1`."})
    );
    assert_eq!(
        properties["ast"],
        json!({
            "type": ["string", "null"],
            "description": "Tree. Pass the object as JSON text."
        })
    );
}

#[test]
fn gemini_uses_openapi_types_without_additional_properties() {
    let schema = adapted(sample(), ToolFormat::Gemini).unwrap();
    assert_eq!(schema["type"], "OBJECT");
    assert!(schema.get("additionalProperties").is_none());
    assert!(schema.get("required").is_none());
    let properties = &schema["properties"];
    assert_eq!(
        properties["format"],
        json!({
            "enum": ["text", "json"],
            "type": "STRING",
            "description": "Default: `text`.",
            "format": "enum"
        })
    );
    assert_eq!(
        properties["cursor"],
        json!({"type": "STRING", "minLength": 1})
    );
    assert_eq!(properties["fields"]["items"]["type"], "STRING");
    assert_eq!(properties["ast"]["type"], "STRING");
}

#[test]
fn nested_combinators_additional_properties_and_prefix_items_are_adapted() {
    let source = json!({
        "type": "object",
        "properties": {
            "choice": {"anyOf": [
                {"type": "string"},
                {"type": "object", "properties": {"a": {"type": "integer"}}}
            ]},
            "all": {"allOf": [{"type": "object", "properties": {"b": {"type": "string"}}}]},
            "one": {"oneOf": [{"type": "boolean"}]},
            "map": {"type": "object", "additionalProperties": {"type": "number"}},
            "pair": {"type": "array", "prefixItems": [{"type": "string"}, {"type": "integer"}]}
        }
    });
    let gemini = adapted(source.clone(), ToolFormat::Gemini).unwrap();
    let properties = &gemini["properties"];
    assert_eq!(properties["choice"]["anyOf"][0]["type"], "STRING");
    assert_eq!(properties["choice"]["anyOf"][1]["type"], "OBJECT");
    assert_eq!(
        properties["choice"]["anyOf"][1]["properties"]["a"]["type"],
        "INTEGER"
    );
    assert_eq!(
        properties["all"]["allOf"][0]["properties"]["b"]["type"],
        "STRING"
    );
    assert_eq!(properties["one"]["oneOf"][0]["type"], "BOOLEAN");
    assert_eq!(properties["pair"]["prefixItems"][1]["type"], "INTEGER");

    let strict = adapted(source, ToolFormat::OpenAiChatStrict).unwrap();
    let object = &strict["properties"]["choice"]["anyOf"][1];
    assert_eq!(object["additionalProperties"], false);
    assert_eq!(object["required"], json!(["a"]));
    assert_eq!(
        object["properties"]["a"]["type"],
        json!(["integer", "null"])
    );
    let all = &strict["properties"]["all"]["allOf"][0];
    assert_eq!(all["required"], json!(["b"]));
}

#[test]
fn describes_root_any_of() {
    let schema = adapted(
        json!({"anyOf": [{"required": ["a"]}], "properties": {}}),
        ToolFormat::Mcp,
    )
    .unwrap();
    assert_eq!(schema["description"], "Give at least one of `a`.");
}

#[test]
fn appends_the_root_description_to_an_existing_one() {
    let schema = adapted(
        json!({"description": "Arguments.", "oneOf": [{"required": ["a"]}, {"required": ["b"]}]}),
        ToolFormat::Mcp,
    )
    .unwrap();
    assert_eq!(
        schema["description"],
        "Arguments. Give exactly one of `a` or `b`."
    );
}

#[test]
fn rejects_root_combinators_that_are_not_single_required_names() {
    for schema in [
        json!({"allOf": []}),
        json!({"oneOf": []}),
        json!({"oneOf": [{"required": ["a", "b"]}]}),
        json!({"oneOf": [{"required": ["a"], "type": "object"}]}),
        json!({"oneOf": [{"required": [1]}]}),
    ] {
        assert!(matches!(
            adapted(schema, ToolFormat::Anthropic),
            Err(ToolDefError::SourceSchema { .. })
        ));
    }
}

#[test]
fn rejects_untyped_enumeration_with_non_string_values() {
    let schema = json!({"properties": {"level": {"enum": [1, 2]}}});
    assert!(matches!(
        adapted(schema, ToolFormat::Gemini),
        Err(ToolDefError::SourceSchema { .. })
    ));
}

#[test]
fn rejects_type_lists_for_openapi_types() {
    let schema = json!({"properties": {"a": {"type": ["string", "null"]}}});
    assert!(matches!(
        adapted(schema, ToolFormat::Gemini),
        Err(ToolDefError::SourceSchema { .. })
    ));
}

#[test]
fn strict_extends_type_lists_and_keeps_untyped_schemas() {
    let schema = json!({"properties": {
        "a": {"type": ["string", "integer"]},
        "b": {"type": ["string", "null"]},
        "c": {"description": "Any value."},
        "d": true
    }});
    let schema = adapted(schema, ToolFormat::OpenAiResponsesStrict).unwrap();
    let properties = &schema["properties"];
    assert_eq!(
        properties["a"]["type"],
        json!(["string", "integer", "null"])
    );
    assert_eq!(properties["b"]["type"], json!(["string", "null"]));
    assert_eq!(properties["c"], json!({"description": "Any value."}));
    assert_eq!(properties["d"], true);
}

#[test]
fn free_object_without_description_gets_the_json_text_note() {
    let schema = json!({"properties": {"tree": {"type": "object"}}});
    let schema = adapted(schema, ToolFormat::Gemini).unwrap();
    assert_eq!(
        schema["properties"]["tree"],
        json!({"type": "STRING", "description": "Pass the object as JSON text."})
    );
}

#[test]
fn describes_non_string_defaults_as_json() {
    let schema = json!({"properties": {"preview": {"type": "boolean", "default": false}}});
    let schema = adapted(schema, ToolFormat::Gemini).unwrap();
    assert_eq!(
        schema["properties"]["preview"]["description"],
        "Default: `false`."
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
