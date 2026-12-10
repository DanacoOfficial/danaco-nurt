// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::support
// Responsibility:   Shared building blocks of the administration cmdlets: declaration, parameters, Nurt programs and records.
// Dependencies:     nurt_ps_runtime, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Shared building blocks of the administration cmdlets.
//!
//! A cmdlet of this crate is a function of type [`Handler`] wrapped by
//! [`Def`]. The function reads its bound parameters with the helpers of this
//! module, builds a program of the Nurt command language with [`Prog`], runs
//! it with [`execute`] or [`change`] and turns the records of the result into
//! `PSObject` values with [`shape`].

use std::sync::Arc;

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::error::{E_NOT_IMPLEMENTED, ErrorCategory};
use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{
    CallContext, Cmdlet, CmdletContext, CmdletInfo, CmdletInstance, CommandRegistry,
    GatewayOptions, GatewayResult, ParameterSpec, Platform, Platforms, PsMember, PsObject,
    RuntimeError, SystemGateway, Value,
};

/// Function that runs one cmdlet for one pipeline object.
pub(crate) type Handler = fn(&mut dyn CmdletContext) -> Result<(), RuntimeError>;

/// A cmdlet whose behaviour is one [`Handler`].
struct FnCmdlet {
    info: CmdletInfo,
    handler: Handler,
}

/// The running command of a [`FnCmdlet`].
struct FnInstance {
    handler: Handler,
}

impl CmdletInstance for FnInstance {
    /// Runs the handler of the cmdlet.
    fn process(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        (self.handler)(cx)
    }
}

impl Cmdlet for FnCmdlet {
    /// Returns the description of the cmdlet.
    fn info(&self) -> &CmdletInfo {
        &self.info
    }

    /// Creates the instance of the cmdlet.
    fn create(&self) -> Box<dyn CmdletInstance> {
        Box::new(FnInstance {
            handler: self.handler,
        })
    }
}

/// Declaration of a cmdlet under construction.
pub(crate) struct Def {
    info: CmdletInfo,
    handler: Handler,
}

impl Def {
    /// A cmdlet available on every system, without parameters.
    pub(crate) fn new(
        name: &'static str,
        module: &'static str,
        synopsis: &'static str,
        handler: Handler,
    ) -> Def {
        Def {
            info: CmdletInfo {
                name,
                module,
                aliases: &[],
                parameters: Vec::new(),
                default_parameter_set: None,
                supports_should_process: false,
                confirm_impact: ConfirmImpact::Medium,
                output_types: &[],
                platforms: Platforms::ALL,
                synopsis,
            },
            handler,
        }
    }

    /// Sets the built-in aliases.
    pub(crate) fn aliases(mut self, aliases: &'static [&'static str]) -> Def {
        self.info.aliases = aliases;
        self
    }

    /// Sets the parameters.
    pub(crate) fn params(mut self, parameters: Vec<ParameterSpec>) -> Def {
        self.info.parameters = parameters;
        self
    }

    /// Restricts the cmdlet to Windows.
    pub(crate) fn windows(mut self) -> Def {
        self.info.platforms = Platforms::WINDOWS;
        self
    }

    /// Sets the systems on which the cmdlet exists.
    pub(crate) fn platforms(mut self, platforms: Platforms) -> Def {
        self.info.platforms = platforms;
        self
    }

    /// Marks the cmdlet as one that changes the system: it supports
    /// `-WhatIf` and `-Confirm` with the given impact.
    pub(crate) fn changes(mut self, impact: ConfirmImpact) -> Def {
        self.info.supports_should_process = true;
        self.info.confirm_impact = impact;
        self
    }

    /// Sets the `[OutputType()]` names.
    pub(crate) fn output(mut self, output_types: &'static [&'static str]) -> Def {
        self.info.output_types = output_types;
        self
    }

    /// Sets the default parameter set.
    pub(crate) fn default_set(mut self, name: &'static str) -> Def {
        self.info.default_parameter_set = Some(name);
        self
    }

    /// Completes the declaration.
    pub(crate) fn build(self) -> Arc<dyn Cmdlet> {
        Arc::new(FnCmdlet {
            info: self.info,
            handler: self.handler,
        })
    }
}

/// Registers every declaration of `defs` for `platform`.
pub(crate) fn add_all(registry: &mut CommandRegistry, platform: Platform, defs: Vec<Def>) {
    for def in defs {
        registry.register(def.build(), platform);
    }
}

/// An optional parameter of type `type_name`.
pub(crate) const fn p(name: &'static str, type_name: &'static str) -> ParameterSpec {
    ParameterSpec::new(name, type_name)
}

/// A switch parameter.
pub(crate) const fn sw(name: &'static str) -> ParameterSpec {
    ParameterSpec::switch(name)
}

/// The value of the bound parameter `name`, unless it is `$null`.
pub(crate) fn raw(cx: &dyn CmdletContext, name: &str) -> Option<Value> {
    cx.bound()
        .get(name)
        .filter(|value| !value.is_null())
        .cloned()
}

/// Text of a value.
pub(crate) fn value_text(cx: &mut dyn CmdletContext, value: &Value) -> String {
    match value {
        Value::String(text) => text.to_string(),
        other => cx.to_text(other),
    }
}

/// The bound parameter `name` as text.
pub(crate) fn text(cx: &mut dyn CmdletContext, name: &str) -> Option<String> {
    let value = raw(cx, name)?;
    Some(value_text(cx, &value))
}

/// The bound parameter `name` as a list of texts; a single value gives a
/// list of one element, an unbound parameter an empty list.
pub(crate) fn list(cx: &mut dyn CmdletContext, name: &str) -> Vec<String> {
    let Some(value) = raw(cx, name) else {
        return Vec::new();
    };
    match value {
        Value::Array(array) => {
            let items = array.to_vec();
            items
                .iter()
                .map(|item| value_text(cx, item))
                .collect::<Vec<String>>()
        }
        other => vec![value_text(cx, &other)],
    }
}

/// Whether the switch `name` is present and true.
pub(crate) fn flag(cx: &dyn CmdletContext, name: &str) -> bool {
    matches!(
        cx.bound().get(name),
        Some(Value::Switch(true) | Value::Bool(true))
    )
}

/// An integer of any numeric value, or of a text.
pub(crate) fn as_i64(value: &Value) -> Option<i64> {
    match value {
        Value::SByte(number) => Some(i64::from(*number)),
        Value::Byte(number) => Some(i64::from(*number)),
        Value::Int16(number) => Some(i64::from(*number)),
        Value::UInt16(number) => Some(i64::from(*number)),
        Value::Int32(number) => Some(i64::from(*number)),
        Value::UInt32(number) => Some(i64::from(*number)),
        Value::Int64(number) => Some(*number),
        Value::UInt64(number) => i64::try_from(*number).ok(),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    }
}

/// The bound parameter `name` as an integer.
pub(crate) fn int(cx: &dyn CmdletContext, name: &str) -> Option<i64> {
    raw(cx, name).and_then(|value| as_i64(&value))
}

/// The error of a cmdlet whose Nurt command is not available.
pub(crate) fn not_implemented(command: &str) -> RuntimeError {
    RuntimeError::new(
        "System.NotImplementedException",
        format!(
            "The Nurt command '{command}' that implements this cmdlet is not available in this build of Danaco Nurt."
        ),
    )
    .with_id("NurtCommandNotImplemented")
    .with_category(ErrorCategory::NotImplemented)
    .with_nurt_code(E_NOT_IMPLEMENTED)
}

/// The error of a feature that needs the PowerShell remoting protocol or
/// WSMan, which Nurt does not implement.
pub(crate) fn psrp_unsupported(feature: &str) -> RuntimeError {
    RuntimeError::new(
        "System.NotSupportedException",
        format!(
            "{feature} needs the PowerShell remoting protocol (WSMan or PSRP), which Danaco Nurt does not implement; use -HostName with an SSH host, or run the command on that computer."
        ),
    )
    .with_id("PsrpUnsupported")
    .with_category(ErrorCategory::NotImplemented)
    .with_nurt_code(nurt_ps_runtime::error::E_PSRP_UNSUPPORTED)
}

/// Whether a computer name names the local computer.
pub(crate) fn is_local_computer(cx: &dyn CmdletContext, name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if matches!(lower.as_str(), "." | "localhost" | "127.0.0.1" | "::1" | "") {
        return true;
    }
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .filter_map(|variable| cx.env_var(variable))
        .any(|own| own.eq_ignore_ascii_case(name.trim()))
}

/// A missing or invalid parameter combination.
pub(crate) fn invalid_parameters(message: impl Into<String>) -> RuntimeError {
    RuntimeError::argument(message).with_id("InvalidParameterCombination")
}

/// The gateway of the session, or the error of a session without one.
pub(crate) fn gateway<C: CallContext + ?Sized>(
    cx: &C,
    command: &str,
) -> Result<Arc<dyn SystemGateway>, RuntimeError> {
    cx.system().ok_or_else(|| not_implemented(command))
}

/// Replaces the error of an unknown Nurt command by the error of a cmdlet
/// without its command.
fn map_gateway_error(error: RuntimeError, command: &str) -> RuntimeError {
    if error.message.contains("E_UNKNOWN_COMMAND") {
        not_implemented(command)
    } else {
        error
    }
}

/// Runs `program` through the gateway of the session; `command` names the
/// Nurt command that implements the cmdlet, for the error of a session
/// without a gateway or without that command.
pub(crate) fn execute(
    cx: &dyn CmdletContext,
    command: &str,
    program: &str,
    preview: bool,
) -> Result<GatewayResult, RuntimeError> {
    run_on(cx, command, program, preview)
}

/// Runs `program` through the gateway of any call context; the function of
/// the COM objects, which have no cmdlet context.
pub(crate) fn run_on<C: CallContext + ?Sized>(
    cx: &C,
    command: &str,
    program: &str,
    preview: bool,
) -> Result<GatewayResult, RuntimeError> {
    let gateway = gateway(cx, command)?;
    let options = GatewayOptions {
        preview,
        base: Some(cx.location()),
        environment: cx.environment(),
    };
    gateway
        .run_program(program, &options)
        .map_err(|error| map_gateway_error(error, command))
}

/// Runs a program that changes the system: asks `ShouldProcess` first. Under
/// `-WhatIf` the program runs as a preview. `Ok(None)` when nothing was
/// changed.
pub(crate) fn change(
    cx: &mut dyn CmdletContext,
    target: &str,
    action: &str,
    command: &str,
    program: &str,
) -> Result<Option<GatewayResult>, RuntimeError> {
    let proceed = cx.should_process(target, action)?;
    if !proceed {
        if cx.what_if() {
            execute(cx, command, program, true)?;
        }
        return Ok(None);
    }
    execute(cx, command, program, false).map(Some)
}

/// Writes each of `values` to the success stream.
pub(crate) fn emit(cx: &mut dyn CmdletContext, values: Vec<Value>) -> Result<(), RuntimeError> {
    cx.write_enumerated(values)
}

/// A program of the Nurt command language under construction.
#[derive(Clone, Debug)]
pub(crate) struct Prog {
    text: String,
}

impl Prog {
    /// A program that starts with `command`.
    pub(crate) fn new(command: &str) -> Prog {
        Prog {
            text: command.to_owned(),
        }
    }

    /// A positional text argument.
    pub(crate) fn pos(mut self, value: &str) -> Prog {
        self.text.push(' ');
        self.text.push_str(&nurt_string(value));
        self
    }

    /// A positional argument that is already a literal.
    pub(crate) fn arg(mut self, literal: &str) -> Prog {
        self.text.push(' ');
        self.text.push_str(literal);
        self
    }

    /// `name: "value"`.
    pub(crate) fn str(mut self, name: &str, value: &str) -> Prog {
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push_str(": ");
        self.text.push_str(&nurt_string(value));
        self
    }

    /// `name: "value"` when `value` is present.
    pub(crate) fn opt(self, name: &str, value: Option<&str>) -> Prog {
        match value {
            Some(value) => self.str(name, value),
            None => self,
        }
    }

    /// `name: word`, for the values of an enumeration.
    pub(crate) fn word(mut self, name: &str, word: &str) -> Prog {
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push_str(": ");
        self.text.push_str(word);
        self
    }

    /// `name: 12`.
    pub(crate) fn int(mut self, name: &str, value: i64) -> Prog {
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push_str(": ");
        self.text.push_str(&value.to_string());
        self
    }

    /// `name: true` or `name: false`.
    pub(crate) fn bool(self, name: &str, value: bool) -> Prog {
        self.word(name, if value { "true" } else { "false" })
    }

    /// `name: ["a", "b"]`; nothing for an empty list.
    pub(crate) fn list(mut self, name: &str, items: &[String]) -> Prog {
        if items.is_empty() {
            return self;
        }
        let literals: Vec<String> = items.iter().map(|item| nurt_string(item)).collect();
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push_str(": [");
        self.text.push_str(&literals.join(", "));
        self.text.push(']');
        self
    }

    /// `name: {"key": value, …}` where each value is already a literal;
    /// nothing for an empty map.
    pub(crate) fn map(mut self, name: &str, entries: &[(String, String)]) -> Prog {
        if entries.is_empty() {
            return self;
        }
        let parts: Vec<String> = entries
            .iter()
            .map(|(key, literal)| format!("{}: {literal}", nurt_string(key)))
            .collect();
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push_str(": {");
        self.text.push_str(&parts.join(", "));
        self.text.push('}');
        self
    }

    /// A stage after `|>`.
    pub(crate) fn pipe(mut self, stage: &str) -> Prog {
        self.text.push_str(" |> ");
        self.text.push_str(stage);
        self
    }

    /// Appends `other` after a line break, as a second statement.
    pub(crate) fn then(mut self, other: &Prog) -> Prog {
        self.text.push('\n');
        self.text.push_str(&other.text);
        self
    }

    /// The program text.
    pub(crate) fn build(self) -> String {
        self.text
    }
}

/// How a field of a record becomes a property.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Text.
    Text,
    /// A 64-bit integer.
    Int,
    /// A boolean.
    Bool,
    /// The JSON value converted as it is.
    Raw,
    /// Text in `PascalCase` (`password_expired` becomes `PasswordExpired`).
    Title,
    /// Text looked up in a table of lower-case record values; a value that
    /// is not in the table becomes `PascalCase`.
    Map(&'static [(&'static str, &'static str)]),
    /// A constant text, whatever the record holds.
    Const(&'static str),
    /// A list of texts joined by a comma and a space.
    Join,
    /// A date written as text (`2026-12-03T10:30:00Z`); text that is not a
    /// date stays text.
    Date,
    /// Text looked up in a table of lower-case record values that gives a
    /// number; a value that is not in the table gives `$null`.
    MapInt(&'static [(&'static str, i64)]),
}

/// A property of an object built from a record.
#[derive(Clone, Copy)]
pub(crate) struct Field {
    /// Property name of the PowerShell object.
    pub(crate) name: &'static str,
    /// Names of the record fields tried in order.
    pub(crate) keys: &'static [&'static str],
    /// Conversion.
    pub(crate) kind: Kind,
}

/// A field declaration.
pub(crate) const fn f(name: &'static str, keys: &'static [&'static str], kind: Kind) -> Field {
    Field { name, keys, kind }
}

/// The record with the members of its `properties` object moved up: the
/// form in which `windows.cim` reports an instance becomes a flat record.
pub(crate) fn flat(record: &serde_json::Value) -> serde_json::Value {
    let Some(inner) = record
        .get("properties")
        .and_then(serde_json::Value::as_object)
    else {
        return record.clone();
    };
    let mut merged = inner.clone();
    if let Some(outer) = record.as_object() {
        for (key, value) in outer {
            if key != "properties" {
                merged.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
    }
    serde_json::Value::Object(merged)
}

/// The first non-null field of `record` among `keys`.
pub(crate) fn field_of<'a>(
    record: &'a serde_json::Value,
    keys: &[&str],
) -> Option<&'a serde_json::Value> {
    keys.iter()
        .find_map(|key| record.get(*key))
        .filter(|value| !value.is_null())
}

/// Text of a JSON value.
pub(crate) fn json_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::Bool(flag) => flag.to_string(),
        other => other.to_string(),
    }
}

/// `PascalCase` of a word written with `_`, `-` or spaces.
pub(crate) fn title_case(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for part in text.split(['_', '-', ' ']).filter(|part| !part.is_empty()) {
        let mut characters = part.chars();
        if let Some(first) = characters.next() {
            result.extend(first.to_uppercase());
            result.push_str(characters.as_str());
        }
    }
    result
}

/// A JSON value as a PowerShell value; an object becomes a custom object.
pub(crate) fn json_to_value(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(flag) => Value::Bool(*flag),
        serde_json::Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Value::Int64(integer)
            } else if let Some(unsigned) = number.as_u64() {
                Value::UInt64(unsigned)
            } else {
                Value::Double(number.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(text) => Value::from(text.as_str()),
        serde_json::Value::Array(items) => Value::array(items.iter().map(json_to_value).collect()),
        serde_json::Value::Object(map) => {
            let object = PsObject::with_properties(
                map.iter()
                    .map(|(name, item)| (name.clone(), json_to_value(item))),
            );
            Value::Object(Arc::new(object))
        }
    }
}

/// Converts the field of the record to a value.
fn convert_field(record: &serde_json::Value, field: &Field) -> Value {
    if let Kind::Const(constant) = field.kind {
        return Value::from(constant);
    }
    let Some(found) = field_of(record, field.keys) else {
        return Value::Null;
    };
    match field.kind {
        Kind::Text | Kind::Const(_) => Value::from(json_text(found)),
        Kind::Int => found
            .as_i64()
            .or_else(|| {
                found
                    .as_str()
                    .and_then(|text| text.trim().parse::<i64>().ok())
            })
            .map_or(Value::Null, Value::Int64),
        Kind::Bool => match found {
            serde_json::Value::Bool(flag) => Value::Bool(*flag),
            serde_json::Value::String(text) => Value::Bool(matches!(
                text.to_ascii_lowercase().as_str(),
                "true" | "yes" | "enabled" | "1"
            )),
            other => Value::Bool(other.as_i64().unwrap_or(0) != 0),
        },
        Kind::Raw => json_to_value(found),
        Kind::Title => Value::from(title_case(&json_text(found))),
        Kind::Map(table) => {
            let original = json_text(found);
            let lower = original.to_ascii_lowercase();
            match table.iter().find(|(key, _)| *key == lower) {
                Some((_, mapped)) => Value::from(*mapped),
                None => Value::from(title_case(&original)),
            }
        }
        Kind::Date => {
            let original = json_text(found);
            match parse_instant(&original) {
                Some(date) => Value::DateTime(date),
                None => Value::from(original),
            }
        }
        Kind::MapInt(table) => {
            let lower = json_text(found).to_ascii_lowercase();
            table
                .iter()
                .find(|(key, _)| *key == lower)
                .map_or(Value::Null, |(_, number)| Value::Int64(*number))
        }
        Kind::Join => match found {
            serde_json::Value::Array(items) => {
                let parts: Vec<String> = items.iter().map(json_text).collect();
                Value::from(parts.join(", "))
            }
            other => Value::from(json_text(other)),
        },
    }
}

/// Builds a custom object with the properties `fields` in order from
/// `record`; `type_names` are the `PSObject.TypeNames`, most derived first.
pub(crate) fn shape(record: &serde_json::Value, fields: &[Field], type_names: &[&str]) -> Value {
    let object = PsObject::custom();
    for field in fields {
        object.set_member(PsMember::NoteProperty {
            name: field.name.to_owned(),
            value: convert_field(record, field),
        });
    }
    for name in type_names.iter().rev() {
        object.insert_type_name(name);
    }
    Value::Object(Arc::new(object))
}

/// A custom object with the given note properties and type names.
pub(crate) fn object(properties: Vec<(&str, Value)>, type_names: &[&str]) -> Value {
    let object = PsObject::with_properties(
        properties
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value)),
    );
    for name in type_names.iter().rev() {
        object.insert_type_name(name);
    }
    Value::Object(Arc::new(object))
}

/// The value of the note property `name` of an object value.
pub(crate) fn property(value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::Object(object) => match object.member(name) {
            Some(PsMember::NoteProperty { value, .. }) => Some(value),
            _ => None,
        },
        Value::Hashtable(table) => table.get_str(name),
        _ => None,
    }
}

/// Whether `text` matches the wildcard `pattern` (`*` and `?`), without
/// regard to case.
pub(crate) fn wildcard(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while let Some(&current) = text.get(t) {
        let expected = pattern.get(p).copied();
        if expected.is_some_and(|wanted| wanted == '?' || wanted == current) {
            p += 1;
            t += 1;
        } else if expected == Some('*') {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(position) = star {
            p = position + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while pattern.get(p) == Some(&'*') {
        p += 1;
    }
    p == pattern.len()
}

/// Whether `text` matches one of `patterns`; no pattern matches everything.
pub(crate) fn matches_any(patterns: &[String], text: &str) -> bool {
    patterns.is_empty() || patterns.iter().any(|pattern| wildcard(pattern, text))
}

/// Whether a wildcard pattern contains `*` or `?`.
pub(crate) fn has_wildcard(pattern: &str) -> bool {
    pattern.contains('*') || pattern.contains('?')
}

/// Text of the property `name` of a record, empty when it is missing.
pub(crate) fn record_text(record: &serde_json::Value, keys: &[&str]) -> String {
    field_of(record, keys).map(json_text).unwrap_or_default()
}

/// Reads the records of a result as a slice.
pub(crate) fn records(result: &GatewayResult) -> &[serde_json::Value] {
    &result.records
}

/// An object built like the instances of CIM classes: the first type name is
/// `Microsoft.Management.Infrastructure.CimInstance#<namespace>/<class>`.
pub(crate) fn shape_cim(
    record: &serde_json::Value,
    fields: &[Field],
    namespace: &str,
    class: &str,
) -> Value {
    let long = format!("Microsoft.Management.Infrastructure.CimInstance#{namespace}/{class}");
    let short = format!("Microsoft.Management.Infrastructure.CimInstance#{class}");
    shape(
        record,
        fields,
        &[
            long.as_str(),
            short.as_str(),
            "Microsoft.Management.Infrastructure.CimInstance",
        ],
    )
}

/// Runs a program that reads, shapes every record as an instance of the CIM
/// class `class` and writes the instances whose `name_keys` field matches one
/// of `patterns`.
#[allow(
    clippy::too_many_arguments,
    reason = "each cmdlet passes the parameters of its query as they are"
)]
/// Queries the CIM class and writes the objects to the output.
pub(crate) fn query_cim(
    cx: &mut dyn CmdletContext,
    command: &str,
    program: &str,
    fields: &[Field],
    namespace: &str,
    class: &str,
    property_name: &str,
    name_keys: &[&str],
    patterns: &[String],
) -> Result<(), RuntimeError> {
    let result = execute(cx, command, program, false)?;
    let items: Vec<(String, Value)> = records(&result)
        .iter()
        .map(|record| {
            (
                record_text(record, name_keys),
                shape_cim(record, fields, namespace, class),
            )
        })
        .collect();
    emit_matching(cx, patterns, property_name, class, items)
}

/// A size as a literal of the Nurt command language: `10gib`, `512mib`,
/// `64kib` or a number of bytes.
pub(crate) fn size_literal(bytes: i64) -> String {
    const GIB: i64 = 1 << 30;
    const MIB: i64 = 1 << 20;
    const KIB: i64 = 1 << 10;
    if bytes > 0 && bytes % GIB == 0 {
        format!("{}gib", bytes / GIB)
    } else if bytes > 0 && bytes % MIB == 0 {
        format!("{}mib", bytes / MIB)
    } else if bytes > 0 && bytes % KIB == 0 {
        format!("{}kib", bytes / KIB)
    } else {
        format!("{bytes}b")
    }
}

/// A CIM-like object with explicit properties.
pub(crate) fn object_cim(properties: Vec<(&str, Value)>, namespace: &str, class: &str) -> Value {
    let long = format!("Microsoft.Management.Infrastructure.CimInstance#{namespace}/{class}");
    let short = format!("Microsoft.Management.Infrastructure.CimInstance#{class}");
    object(
        properties,
        &[
            long.as_str(),
            short.as_str(),
            "Microsoft.Management.Infrastructure.CimInstance",
        ],
    )
}

/// The error of a query by property that finds nothing, worded as the CIM
/// cmdlets word it.
pub(crate) fn not_found(class: &str, property: &str, value: &str) -> RuntimeError {
    RuntimeError::new(
        "Microsoft.PowerShell.Cmdletization.Cim.CimJobException",
        format!(
            "No {class} objects found with property '{property}' equal to '{value}'.  Verify the value of the property and retry."
        ),
    )
    .with_id("CmdletizationQuery_NotFound_ObjectNotFound")
    .with_category(ErrorCategory::ObjectNotFound)
    .with_target(Value::from(value))
}

/// Writes the items whose name matches one of `patterns`; a pattern without
/// wildcard that matches nothing is a non-terminating error.
pub(crate) fn emit_matching(
    cx: &mut dyn CmdletContext,
    patterns: &[String],
    property: &str,
    class: &str,
    items: Vec<(String, Value)>,
) -> Result<(), RuntimeError> {
    for pattern in patterns {
        let found = items.iter().any(|(name, _)| wildcard(pattern, name));
        if !found && !has_wildcard(pattern) {
            cx.write_error(not_found(class, property, pattern))?;
        }
    }
    let selected: Vec<Value> = items
        .into_iter()
        .filter(|(name, _)| matches_any(patterns, name))
        .map(|(_, value)| value)
        .collect();
    emit(cx, selected)
}

/// Splits a command line into arguments: blanks separate them, double quotes
/// group.
pub(crate) fn split_command_line(text: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut started = false;
    for character in text.chars() {
        if character == '"' {
            in_quotes = !in_quotes;
            started = true;
        } else if character.is_whitespace() && !in_quotes {
            if started {
                arguments.push(std::mem::take(&mut current));
                started = false;
            }
        } else {
            current.push(character);
            started = true;
        }
    }
    if started {
        arguments.push(current);
    }
    arguments
}

/// Year, month, day, hour, minute and second of ticks since 0001-01-01.
pub(crate) fn civil_from_ticks(ticks: i64) -> (i64, i64, i64, i64, i64, i64) {
    let seconds = (ticks - 621_355_968_000_000_000).div_euclid(10_000_000);
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (
        year,
        month,
        day,
        rest / 3_600,
        (rest % 3_600) / 60,
        rest % 60,
    )
}

/// `2026-12-03T10:30:00Z` for a UTC date, without the `Z` for another kind.
pub(crate) fn iso_time(date: nurt_ps_runtime::PsDateTime) -> String {
    let (year, month, day, hour, minute, second) = civil_from_ticks(date.ticks);
    let zone = if matches!(date.kind(), nurt_ps_runtime::value::DateTimeKind::Utc) {
        "Z"
    } else {
        ""
    };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{zone}")
}

/// Days since 1970-01-01 of a civil date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let year_of_era = shifted_year.rem_euclid(400);
    let month_part = (month + 9) % 12;
    let day_of_year = (153 * month_part + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Parses `2026-12-03T10:30:00Z`, `2026-12-03T10:30:00.123+01:00` and
/// `2026-12-03` into a UTC date.
pub(crate) fn parse_instant(text: &str) -> Option<nurt_ps_runtime::PsDateTime> {
    let trimmed = text.trim();
    let (date_part, time_part) = match trimmed.split_once(['T', ' ']) {
        Some((date, time)) => (date, time),
        None => (trimmed, ""),
    };
    let mut date = date_part.split('-');
    let year = date.next()?.parse::<i64>().ok()?;
    let month = date.next()?.parse::<i64>().ok()?;
    let day = date.next()?.parse::<i64>().ok()?;
    let mut offset_seconds = 0i64;
    let mut clock = time_part;
    if let Some(stripped) = clock.strip_suffix('Z') {
        clock = stripped;
    } else if let Some(position) = clock.rfind(['+', '-']) {
        let (before, offset) = clock.split_at(position);
        let sign = if offset.starts_with('-') { -1 } else { 1 };
        let mut parts = offset[1..].split(':');
        let hours = parts.next()?.parse::<i64>().ok()?;
        let minutes = parts
            .next()
            .map_or(Some(0), |part| part.parse::<i64>().ok())?;
        offset_seconds = sign * (hours * 3_600 + minutes * 60);
        clock = before;
    }
    let mut seconds_of_day = 0i64;
    let mut fraction_ticks = 0i64;
    if !clock.is_empty() {
        let (whole, fraction) = clock.split_once('.').unwrap_or((clock, ""));
        let mut parts = whole.split(':');
        let hour = parts.next()?.parse::<i64>().ok()?;
        let minute = parts
            .next()
            .map_or(Some(0), |part| part.parse::<i64>().ok())?;
        let second = parts
            .next()
            .map_or(Some(0), |part| part.parse::<i64>().ok())?;
        seconds_of_day = hour * 3_600 + minute * 60 + second;
        if !fraction.is_empty() {
            let digits: String = fraction.chars().take(7).collect();
            let padded = format!("{digits:0<7}");
            fraction_ticks = padded.parse::<i64>().ok()?;
        }
    }
    let unix_seconds = days_from_civil(year, month, day) * 86_400 + seconds_of_day - offset_seconds;
    let ticks = nurt_ps_runtime::value::UNIX_EPOCH_TICKS
        + unix_seconds * nurt_ps_runtime::value::TICKS_PER_SECOND
        + fraction_ticks;
    Some(nurt_ps_runtime::PsDateTime::new(
        ticks,
        nurt_ps_runtime::value::DateTimeKind::Utc,
    ))
}

/// Seconds of a duration written as `PT1H30M`, `P1DT2H` or `PT45S`.
pub(crate) fn parse_iso_duration(text: &str) -> Option<i64> {
    let body = text.trim().strip_prefix('P')?;
    let (date_part, time_part) = match body.split_once('T') {
        Some((date, time)) => (date, time),
        None => (body, ""),
    };
    let mut total: i64 = 0;
    let mut number = String::new();
    for character in date_part.chars() {
        if character.is_ascii_digit() {
            number.push(character);
        } else if character == 'D' {
            total += number.parse::<i64>().ok()? * 86_400;
            number.clear();
        } else if character == 'W' {
            total += number.parse::<i64>().ok()? * 604_800;
            number.clear();
        } else {
            return None;
        }
    }
    for character in time_part.chars() {
        if character.is_ascii_digit() {
            number.push(character);
        } else {
            let value = number.parse::<i64>().ok()?;
            number.clear();
            match character {
                'H' => total += value * 3_600,
                'M' => total += value * 60,
                'S' => total += value,
                _ => return None,
            }
        }
    }
    Some(total)
}

/// `PT1H30M` for a number of seconds.
pub(crate) fn iso_duration(seconds: i64) -> String {
    if seconds <= 0 {
        return "PT0S".to_owned();
    }
    let hours = seconds / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let rest = seconds % 60;
    let mut text = String::from("PT");
    if hours > 0 {
        text.push_str(&format!("{hours}H"));
    }
    if minutes > 0 {
        text.push_str(&format!("{minutes}M"));
    }
    if rest > 0 {
        text.push_str(&format!("{rest}S"));
    }
    text
}

/// Seconds of a `TimeSpan`, an ISO 8601 duration, a `[d.]hh:mm:ss` text or a
/// number of seconds.
pub(crate) fn duration_seconds(value: &Value) -> Option<i64> {
    match value {
        Value::TimeSpan(span) => Some(span.ticks / nurt_ps_runtime::value::TICKS_PER_SECOND),
        Value::String(text) => {
            if let Some(seconds) = parse_iso_duration(text) {
                return Some(seconds);
            }
            let trimmed = text.trim();
            let (days, clock) = match trimmed.split_once('.') {
                Some((days, clock)) if clock.contains(':') => (days.parse::<i64>().ok()?, clock),
                _ => (0, trimmed),
            };
            let parts: Vec<&str> = clock.split(':').collect();
            if let [hours, minutes, seconds] = parts.as_slice() {
                let hours = hours.parse::<i64>().ok()?;
                let minutes = minutes.parse::<i64>().ok()?;
                let seconds = seconds.parse::<i64>().ok()?;
                return Some(days * 86_400 + hours * 3_600 + minutes * 60 + seconds);
            }
            trimmed.parse::<i64>().ok()
        }
        other => as_i64(other),
    }
}

/// The type names of an object value, most derived first.
pub(crate) fn type_names_of(value: &Value) -> Vec<String> {
    match value {
        Value::Object(object) => object.type_names(),
        _ => Vec::new(),
    }
}

/// Elements of an array value, or the value itself as one element.
pub(crate) fn elements(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(array) => array.to_vec(),
        other => vec![other.clone()],
    }
}

/// A Nurt literal of a PowerShell value for the parameters of kind `map`:
/// text, integers and booleans only.
pub(crate) fn literal_of(cx: &mut dyn CmdletContext, value: &Value) -> String {
    match value {
        Value::Bool(flag) | Value::Switch(flag) => flag.to_string(),
        other => match as_i64(other) {
            Some(number) if !matches!(other, Value::String(_)) => number.to_string(),
            _ => nurt_string(&value_text(cx, other)),
        },
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
