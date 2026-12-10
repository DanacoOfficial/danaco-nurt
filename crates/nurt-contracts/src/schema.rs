// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::schema
// Responsibility:   Published JSON schemas of the Danaco Nurt formats.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Published JSON schemas of the Danaco Nurt formats.
//!
//! The schemas are JSON Schema 2020-12 documents kept in `spec/schemas/` and
//! embedded in the library, so that `nurt schema <name>` and `nurt_schema`
//! return exactly the files that the conformance suite validates against.
//! The schema named `<name>` is the file `nurt-<name>-1.schema.json`, and its
//! `$id` is that file name below [`ID_BASE`].

/// Common prefix of the `$id` of every published schema.
pub const ID_BASE: &str = "https://nurt.danaco-group.pl/schema/";

/// Schema of the surface syntax tree `nurt-ast/1`.
pub const AST: &str = include_str!("../../../spec/schemas/nurt-ast-1.schema.json");

/// Schema of the bound syntax tree `nurt-bound/1`.
pub const BOUND: &str = include_str!("../../../spec/schemas/nurt-bound-1.schema.json");

/// Schema of the effect report `nurt-report/1`.
pub const REPORT: &str = include_str!("../../../spec/schemas/nurt-report-1.schema.json");

/// Schema of the request envelope `nurt-request/1`.
pub const REQUEST: &str = include_str!("../../../spec/schemas/nurt-request-1.schema.json");

/// Schema of the response envelope `nurt-response/1`, returned by
/// `nurt_run_json` and by the methods `run` and `page` of `nurt serve`.
///
/// The content equals the definition `$defs/response` of [`REQUEST`].
pub const RESPONSE: &str = include_str!("../../../spec/schemas/nurt-response-1.schema.json");

/// Schema of the result of the check without effect `nurt-check/1`,
/// returned by `nurt_check`.
pub const CHECK: &str = include_str!("../../../spec/schemas/nurt-check-1.schema.json");

/// Schema of the messages of the `nurt serve` protocol `nurt-rpc/1`.
pub const RPC: &str = include_str!("../../../spec/schemas/nurt-rpc-1.schema.json");

/// Schema of a delivered execution event `nurt-event/1`: the parameters of
/// the notification `nurt/event` and the JSON passed to `nurt_event_cb`.
pub const EVENT: &str = include_str!("../../../spec/schemas/nurt-event-1.schema.json");

/// Schema of the configuration file `nurt-config/1`.
pub const CONFIG: &str = include_str!("../../../spec/schemas/nurt-config-1.schema.json");

/// Schema of the command catalog files `nurt-catalog/1`.
pub const CATALOG: &str = include_str!("../../../spec/schemas/nurt-catalog-1.schema.json");

/// Schema of the catalog query result `nurt-catalog-result/1`, returned by
/// `nurt_catalog`.
///
/// The result is a summary of the command groups, the commands of one group,
/// or the specification of one command; a command specification refers to
/// the schema [`CATALOG`].
pub const CATALOG_RESULT: &str =
    include_str!("../../../spec/schemas/nurt-catalog-result-1.schema.json");

/// Schema of values and records `nurt-value/1`.
pub const VALUE: &str = include_str!("../../../spec/schemas/nurt-value-1.schema.json");

/// Schema of the neutral tool definition `nurt-tool/1` for AI agents.
pub const TOOL: &str = include_str!("../../../spec/schemas/nurt-tool-1.schema.json");

/// Schema of the file tree snapshot `nurt-fs-snapshot/1`, used for the
/// initial and the expected final state of conformance and golden tests.
pub const FS_SNAPSHOT: &str = include_str!("../../../spec/schemas/nurt-fs-snapshot-1.schema.json");

/// Name and content of every published schema, in a stable order.
pub const ALL: &[(&str, &str)] = &[
    ("ast", AST),
    ("bound", BOUND),
    ("report", REPORT),
    ("request", REQUEST),
    ("response", RESPONSE),
    ("config", CONFIG),
    ("catalog", CATALOG),
    ("catalog-result", CATALOG_RESULT),
    ("value", VALUE),
    ("tool", TOOL),
    ("fs-snapshot", FS_SNAPSHOT),
    ("check", CHECK),
    ("rpc", RPC),
    ("event", EVENT),
];

/// Returns the schema with the given name.
///
/// Known names: `ast`, `bound`, `report`, `request`, `response`, `config`,
/// `catalog`, `catalog-result`, `value`, `tool`, `fs-snapshot`, `check`,
/// `rpc` and `event`.
///
/// # Examples
///
/// ```
/// let schema = nurt_contracts::schema::by_name("ast");
/// assert!(schema.is_some());
/// assert!(nurt_contracts::schema::by_name("fs-snapshot").is_some());
/// assert!(nurt_contracts::schema::by_name("unknown").is_none());
/// ```
/// The example shows the use of `by_name`.
#[must_use]
pub fn by_name(name: &str) -> Option<&'static str> {
    ALL.iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, content)| *content)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
