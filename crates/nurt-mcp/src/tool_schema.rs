// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-mcp::tool_schema
// Responsibility:   Definitions of the tools and conversion of tool arguments.
// Dependencies:     nurt_contracts, nurt_tooldef, rmcp, serde, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Definitions of the tools and conversion of tool arguments.
//!
//! The `nurt` tool is defined by `nurt-tooldef` in its `mcp` format, the same
//! definition that `nurt schema tool --format mcp` prints; its arguments are
//! turned into a request envelope by the same crate. The `nurt_help` tool
//! exists only in this server.

use nurt_contracts::envelope::Request;
use nurt_tooldef::{RenderOptions, ToolFormat};
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::backend::{HelpKind, HelpQuery};

/// Name of the tool that runs programs.
pub(crate) const RUN_TOOL: &str = nurt_tooldef::TOOL_NAME;

/// Name of the tool that returns built-in help.
pub(crate) const HELP_TOOL: &str = "nurt_help";

/// Name of the tool that checks a program without running it.
pub(crate) const CHECK_TOOL: &str = "nurt_check";

/// Title of the `nurt_check` tool.
const CHECK_TITLE: &str = "Danaco Nurt check";

/// Description of the `nurt_check` tool.
const CHECK_DESCRIPTION: &str = "Checks a program of the Nurt language without running it. The \
result (`nurt-check/1`) states the strongest effect, the weakest reversibility, the paths, network \
endpoints and external programs the program would touch, and the corrections applied to its text. \
Nothing is read from or written to the world.";

/// Title of the `nurt` tool.
const RUN_TITLE: &str = "Danaco Nurt";

/// Title of the `nurt_help` tool.
const HELP_TITLE: &str = "Danaco Nurt help";

/// Description of the `nurt_help` tool.
const HELP_DESCRIPTION: &str = "Returns built-in help of Danaco Nurt as plain text: a command, \
a group of commands, an error code, a domain guide, the syntax or the corrections. Reading help \
is optional; the `nurt` tool accepts programs without it.";

/// Builds the `nurt` tool with the core description layer of the engine.
///
/// The program of a call may change files and run external programs, so
/// the tool is annotated as destructive, not idempotent and open-world. A
/// definition that cannot be built, for example for an empty core
/// description, is reported as text.
pub(crate) fn run_tool(
    core_description: &str,
    catalog_version: Option<&str>,
) -> Result<Tool, String> {
    let mut options = RenderOptions::new(core_description);
    if let Some(version) = catalog_version {
        options = options.with_catalog_version(version);
    }
    let definition = nurt_tooldef::definition(ToolFormat::Mcp, &options)
        .map_err(|error| format!("tool definition: {error}"))?;
    let tool: Tool = serde_json::from_value(definition)
        .map_err(|error| format!("tool definition does not match the protocol: {error}"))?;
    let annotations = ToolAnnotations::with_title(RUN_TITLE)
        .read_only(false)
        .destructive(true)
        .idempotent(false)
        .open_world(true);
    Ok(tool.with_title(RUN_TITLE).with_annotations(annotations))
}

/// Builds the `nurt_help` tool, which only reads.
pub(crate) fn help_tool() -> Tool {
    let annotations = ToolAnnotations::with_title(HELP_TITLE)
        .read_only(true)
        .destructive(false)
        .idempotent(true)
        .open_world(false);
    Tool::new(HELP_TOOL, HELP_DESCRIPTION, help_input_schema())
        .with_title(HELP_TITLE)
        .with_annotations(annotations)
}

/// Builds the `nurt_check` tool, which only reads.
pub(crate) fn check_tool() -> Tool {
    let annotations = ToolAnnotations::with_title(CHECK_TITLE)
        .read_only(true)
        .destructive(false)
        .idempotent(true)
        .open_world(false);
    Tool::new(CHECK_TOOL, CHECK_DESCRIPTION, check_input_schema())
        .with_title(CHECK_TITLE)
        .with_annotations(annotations)
}

/// Builds the input schema of the `nurt_check` tool.
fn check_input_schema() -> JsonObject {
    let mut properties = Map::new();
    properties.insert(
        "program".to_owned(),
        json!({"type": "string", "description": "Program text to check."}),
    );
    properties.insert(
        "accept".to_owned(),
        json!({
            "type": "string",
            "description": "Correction candidate to check instead of a program text."
        }),
    );
    properties.insert(
        "session".to_owned(),
        json!({"type": "string", "description": "Engine session of the check."}),
    );

    let mut input = Map::new();
    input.insert("type".to_owned(), json!("object"));
    input.insert("properties".to_owned(), Value::Object(properties));
    input.insert("additionalProperties".to_owned(), Value::Bool(false));
    input
}

/// Converts the arguments of the `nurt_check` tool into a request envelope. One
/// of `program` and `accept` is required. The default session applies when
/// the arguments do not name a session.
pub(crate) fn check_request_from_arguments(
    arguments: Option<JsonObject>,
    session: Option<&str>,
) -> Result<Request, String> {
    let arguments: CheckArguments =
        serde_json::from_value(Value::Object(arguments.unwrap_or_default()))
            .map_err(|error| format!("invalid arguments of the `{CHECK_TOOL}` tool: {error}"))?;
    let mut request = match (arguments.program, arguments.accept) {
        (Some(program), None) => Request::program(program),
        (None, Some(candidate)) => Request::accept(candidate),
        _ => {
            return Err(format!(
                "invalid arguments of the `{CHECK_TOOL}` tool: exactly one of `program` and `accept` is required"
            ));
        }
    };
    request.options.session = arguments.session.or_else(|| session.map(str::to_owned));
    Ok(request)
}

/// Arguments of the `nurt_check` tool.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckArguments {
    program: Option<String>,
    accept: Option<String>,
    session: Option<String>,
}

/// Builds the input schema of the `nurt_help` tool.
fn help_input_schema() -> JsonObject {
    let kinds: Vec<&str> = HelpKind::ALL.iter().map(|kind| kind.as_str()).collect();
    let mut properties = Map::new();
    properties.insert(
        "topic".to_owned(),
        json!({
            "type": "string",
            "description": "Command, group, error code, `syntax` or `corrections`; omit for the index of topics."
        }),
    );
    properties.insert(
        "kind".to_owned(),
        json!({
            "enum": kinds,
            "description": "Kind of the topic, when the name alone is ambiguous."
        }),
    );
    properties.insert(
        "examples".to_owned(),
        json!({
            "type": "integer",
            "minimum": 0,
            "default": 3,
            "description": "Number of examples to include."
        }),
    );
    properties.insert(
        "language".to_owned(),
        json!({
            "enum": ["en", "pl"],
            "default": "en",
            "description": "Language of the text."
        }),
    );

    let mut input = Map::new();
    input.insert("type".to_owned(), json!("object"));
    input.insert("properties".to_owned(), Value::Object(properties));
    input.insert("additionalProperties".to_owned(), Value::Bool(false));
    input
}

/// Converts the arguments of the `nurt` tool into a request envelope. The
/// default session applies when the arguments do not name a session. An
/// argument that does not match the tool definition is reported as text.
pub(crate) fn request_from_arguments(
    arguments: Option<JsonObject>,
    session: Option<&str>,
) -> Result<Request, String> {
    let arguments = Value::Object(arguments.unwrap_or_default());
    let mut request = nurt_tooldef::request_from_arguments(ToolFormat::Mcp, &arguments)
        .map_err(|error| format!("invalid arguments of the `{RUN_TOOL}` tool: {error}"))?;
    if request.options.session.is_none() {
        request.options.session = session.map(str::to_owned);
    }
    Ok(request)
}

/// Converts the arguments of the `nurt_help` tool into a help query. An
/// argument that does not match the input schema is reported as text.
pub(crate) fn help_query_from_arguments(
    arguments: Option<JsonObject>,
) -> Result<HelpQuery, String> {
    serde_json::from_value(Value::Object(arguments.unwrap_or_default()))
        .map_err(|error| format!("invalid arguments of the `{HELP_TOOL}` tool: {error}"))
}

#[cfg(test)]
#[path = "tests/tool_schema.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
