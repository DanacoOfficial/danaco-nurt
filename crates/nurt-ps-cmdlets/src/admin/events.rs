// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::events
// Responsibility:   Get-WinEvent and Get-EventLog on the logs command.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Get-WinEvent` and `Get-EventLog` on the command `logs`.
//!
//! `-LogName` becomes `unit`, `-ProviderName` becomes `source`, `-StartTime`
//! and `-EndTime` become `since` and `until`, `-MaxEvents` and `-Newest`
//! become `limit`. `level` of the command is the lowest level returned, so
//! the least severe of the levels asked for is passed and the others are
//! filtered on the records. Event identifiers are filtered on the records.

use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Field, Kind, Prog, add_all, as_i64, elements, emit, execute, f, int, iso_time, list, p,
    raw, record_text, records, shape, sw, text, value_text,
};

const LEVEL_NAMES: &[(&str, &str)] = &[
    ("critical", "Critical"),
    ("error", "Error"),
    ("warning", "Warning"),
    ("info", "Information"),
    ("debug", "Verbose"),
];

const LEVEL_NUMBERS: &[(&str, i64)] = &[
    ("critical", 1),
    ("error", 2),
    ("warning", 3),
    ("info", 4),
    ("debug", 5),
];

const ENTRY_TYPES: &[(&str, &str)] = &[
    ("critical", "Error"),
    ("error", "Error"),
    ("warning", "Warning"),
    ("info", "Information"),
    ("debug", "Information"),
];

const EVENT_FIELDS: &[Field] = &[
    f("Id", &["id", "event_id"], Kind::Int),
    f("ProviderName", &["source", "provider"], Kind::Text),
    f("LogName", &["unit", "channel"], Kind::Text),
    f("LevelDisplayName", &["level"], Kind::Map(LEVEL_NAMES)),
    f("Level", &["level"], Kind::MapInt(LEVEL_NUMBERS)),
    f("TimeCreated", &["time", "timestamp"], Kind::Date),
    f("Message", &["message"], Kind::Text),
    f("RecordId", &["record_id", "cursor"], Kind::Int),
];

const ENTRY_FIELDS: &[Field] = &[
    f("Index", &["record_id", "cursor"], Kind::Int),
    f("Time", &["time", "timestamp"], Kind::Date),
    f("EntryType", &["level"], Kind::Map(ENTRY_TYPES)),
    f("Source", &["source", "provider"], Kind::Text),
    f("InstanceID", &["id", "event_id"], Kind::Int),
    f("Message", &["message"], Kind::Text),
];

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    let defs = vec![
        Def::new("Get-WinEvent", "Microsoft.PowerShell.Diagnostics", "Gets events from event logs and event tracing log files on local and remote computers.", get_win_event)
            .params(vec![
                p("LogName", "string[]").position(0).from_property(),
                p("ProviderName", "string[]").from_property(),
                p("Id", "int[]"),
                p("Level", "int[]"),
                p("StartTime", "datetime"),
                p("EndTime", "datetime"),
                p("MaxEvents", "long"),
                p("FilterHashtable", "hashtable[]").position(0),
                p("ComputerName", "string"),
                sw("Oldest"),
            ]),
        Def::new("Get-EventLog", "Microsoft.PowerShell.Management", "Gets the events in an event log, or a list of the event logs, on the local or remote computers.", get_event_log)
            .params(vec![
                p("LogName", "string").position(0).mandatory(),
                p("Newest", "int"),
                p("EntryType", "string[]").one_of(&["Error", "Information", "FailureAudit", "SuccessAudit", "Warning"]),
                p("Source", "string[]"),
                p("After", "datetime"),
                p("Before", "datetime"),
                p("InstanceId", "long[]"),
                p("Message", "string"),
            ]),
    ];
    add_all(registry, platform, defs);
}

/// Returns the word of the event level number.
fn level_word(number: i64) -> &'static str {
    match number {
        1 => "critical",
        2 => "error",
        3 => "warning",
        5 => "debug",
        _ => "info",
    }
}

/// Returns the text of the instant value.
fn instant_text(cx: &mut dyn CmdletContext, value: &Value) -> String {
    match value {
        Value::DateTime(date) => iso_time(*date),
        other => value_text(cx, other),
    }
}

/// The selection of one query of `logs`.
#[derive(Default, Clone)]
struct Selection {
    log_names: Vec<String>,
    providers: Vec<String>,
    ids: Vec<String>,
    levels: Vec<i64>,
    since: Option<String>,
    until: Option<String>,
    limit: Option<i64>,
}

/// Returns the values of the key in the hashtable.
fn table_values(table: &Value, key: &str) -> Vec<Value> {
    match table {
        Value::Hashtable(map) => map
            .get_str(key)
            .map(|value| elements(&value))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Builds the selection of events from the parameters of the cmdlet.
fn win_event_selection(cx: &mut dyn CmdletContext) -> Selection {
    let mut selection = Selection {
        log_names: list(cx, "LogName"),
        providers: list(cx, "ProviderName"),
        ids: list(cx, "Id"),
        levels: list(cx, "Level")
            .iter()
            .filter_map(|text| text.trim().parse::<i64>().ok())
            .collect(),
        limit: int(cx, "MaxEvents"),
        ..Selection::default()
    };
    if let Some(value) = raw(cx, "StartTime") {
        selection.since = Some(instant_text(cx, &value));
    }
    if let Some(value) = raw(cx, "EndTime") {
        selection.until = Some(instant_text(cx, &value));
    }
    if let Some(tables) = raw(cx, "FilterHashtable") {
        for table in elements(&tables) {
            for value in table_values(&table, "LogName") {
                selection.log_names.push(value_text(cx, &value));
            }
            for value in table_values(&table, "ProviderName") {
                selection.providers.push(value_text(cx, &value));
            }
            for value in table_values(&table, "Id") {
                selection.ids.push(value_text(cx, &value));
            }
            for value in table_values(&table, "Level") {
                if let Some(number) = as_i64(&value) {
                    selection.levels.push(number);
                }
            }
            if let Some(value) = table_values(&table, "StartTime").first() {
                selection.since = Some(instant_text(cx, value));
            }
            if let Some(value) = table_values(&table, "EndTime").first() {
                selection.until = Some(instant_text(cx, value));
            }
        }
    }
    selection
}

/// Runs `logs` for every log and provider of the selection and returns the
/// records that match the identifiers and levels.
fn read_events(
    cx: &mut dyn CmdletContext,
    selection: &Selection,
) -> Result<Vec<serde_json::Value>, RuntimeError> {
    let logs: Vec<Option<&String>> = if selection.log_names.is_empty() {
        vec![None]
    } else {
        selection.log_names.iter().map(Some).collect()
    };
    let providers: Vec<Option<&String>> = if selection.providers.is_empty() {
        vec![None]
    } else {
        selection.providers.iter().map(Some).collect()
    };
    let lowest = selection.levels.iter().copied().max().map(level_word);
    let mut out = Vec::new();
    for log in &logs {
        for provider in &providers {
            let mut program = Prog::new("logs")
                .opt("unit", log.map(String::as_str))
                .opt("source", provider.map(String::as_str));
            if let Some(level) = lowest {
                program = program.word("level", level);
            }
            program = program
                .opt("since", selection.since.as_deref())
                .opt("until", selection.until.as_deref());
            if let Some(limit) = selection.limit {
                program = program.int("limit", limit);
            }
            let result = execute(cx, "logs", &program.build(), false)?;
            for record in records(&result) {
                if !selection.ids.is_empty()
                    && !selection
                        .ids
                        .contains(&record_text(record, &["id", "event_id"]))
                {
                    continue;
                }
                if !selection.levels.is_empty() {
                    let level = record_text(record, &["level"]).to_ascii_lowercase();
                    let number = LEVEL_NUMBERS
                        .iter()
                        .find(|(name, _)| *name == level)
                        .map_or(4, |(_, number)| *number);
                    if !selection.levels.contains(&number) {
                        continue;
                    }
                }
                out.push(record.clone());
            }
        }
    }
    Ok(out)
}

/// Implements the Get-WinEvent cmdlet.
fn get_win_event(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let selection = win_event_selection(cx);
    let events = read_events(cx, &selection)?;
    let objects: Vec<Value> = events
        .iter()
        .map(|record| {
            shape(
                record,
                EVENT_FIELDS,
                &["System.Diagnostics.Eventing.Reader.EventLogRecord"],
            )
        })
        .collect();
    emit(cx, objects)
}

/// Implements the Get-EventLog cmdlet.
fn get_event_log(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let entry_types = list(cx, "EntryType");
    let mut selection = Selection {
        log_names: list(cx, "LogName"),
        providers: list(cx, "Source"),
        ids: list(cx, "InstanceId"),
        limit: int(cx, "Newest"),
        ..Selection::default()
    };
    if let Some(value) = raw(cx, "After") {
        selection.since = Some(instant_text(cx, &value));
    }
    if let Some(value) = raw(cx, "Before") {
        selection.until = Some(instant_text(cx, &value));
    }
    let message_filter = text(cx, "Message");
    let events = read_events(cx, &selection)?;
    let mut out = Vec::new();
    for record in &events {
        let level = record_text(record, &["level"]).to_ascii_lowercase();
        let entry_type = ENTRY_TYPES
            .iter()
            .find(|(name, _)| *name == level)
            .map_or("Information", |(_, mapped)| *mapped);
        if !entry_types.is_empty()
            && !entry_types
                .iter()
                .any(|wanted| wanted.eq_ignore_ascii_case(entry_type))
        {
            continue;
        }
        if let Some(pattern) = &message_filter
            && !super::support::wildcard(pattern, &record_text(record, &["message"]))
        {
            continue;
        }
        out.push(shape(
            record,
            ENTRY_FIELDS,
            &["System.Diagnostics.EventLogEntry"],
        ));
    }
    emit(cx, out)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
