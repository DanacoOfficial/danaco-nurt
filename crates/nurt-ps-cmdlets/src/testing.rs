// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::testing
// Responsibility:   Test doubles: a cmdlet context, a host and a gateway that records Nurt programs.
// Dependencies:     nurt_ps_runtime, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Test doubles for the cmdlets: [`FakeContext`] implements
//! [`CmdletContext`] without an interpreter, [`FakeGateway`] records the
//! programs of the Nurt language that a cmdlet builds and answers with
//! prepared records, and [`run`] drives a cmdlet through `begin`, `process`
//! and `end` the way the runtime does.

use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use nurt_ps_runtime::cmdlet::{
    BoundParameters, CommandKind, CommandSummary, DriveInfo, ProgressRecord, PsLocation,
    SessionAccess, VariableInfo, VariableOptions,
};
use nurt_ps_runtime::value::ScriptBlockRef;
use nurt_ps_runtime::{
    CallContext, CmdletContext, CommandRegistry, GatewayOptions, GatewayResult, HostStream,
    Platform, PsHost, RuntimeError, SystemGateway, TypeRef, TypeRegistry, Value,
};

use crate::clock;
use crate::values::double_text;

/// One call of the gateway.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// The program text.
    pub program: String,
    /// Whether the call was a preview.
    pub preview: bool,
    /// The base directory of the call.
    pub base: Option<PathBuf>,
}

/// A gateway that records programs and answers with prepared results.
#[derive(Default)]
pub struct FakeGateway {
    calls: Mutex<Vec<Call>>,
    answers: Mutex<Vec<(String, Result<GatewayResult, RuntimeError>)>>,
}

impl FakeGateway {
    /// A gateway without prepared answers: every program answers with an
    /// empty result.
    #[must_use]
    pub fn new() -> Arc<FakeGateway> {
        Arc::new(FakeGateway::default())
    }

    /// Answers programs that start with `prefix` with `records`.
    pub fn answer(&self, prefix: &str, records: Vec<serde_json::Value>) {
        let result = GatewayResult {
            records,
            ..GatewayResult::default()
        };
        if let Ok(mut answers) = self.answers.lock() {
            answers.push((prefix.to_owned(), Ok(result)));
        }
    }

    /// Answers programs that start with `prefix` with a complete result.
    pub fn answer_result(&self, prefix: &str, result: GatewayResult) {
        if let Ok(mut answers) = self.answers.lock() {
            answers.push((prefix.to_owned(), Ok(result)));
        }
    }

    /// Answers programs that start with `prefix` with the number of
    /// targets they changed.
    pub fn answer_changed(&self, prefix: &str, changed: u64) {
        self.answer_result(
            prefix,
            GatewayResult {
                changed,
                ..GatewayResult::default()
            },
        );
    }

    /// Answers programs that start with `prefix` with the output of a
    /// program that was run.
    pub fn answer_exec(&self, prefix: &str, exit_code: i32, stdout: &str, stderr: &str) {
        self.answer_result(
            prefix,
            GatewayResult {
                records: vec![serde_json::json!({"pid": 4242, "exit_code": exit_code})],
                exit_code: Some(exit_code),
                stdout: Some(stdout.to_owned()),
                stderr: Some(stderr.to_owned()),
                ..GatewayResult::default()
            },
        );
    }

    /// Answers programs that start with `prefix` with an error.
    pub fn fail(&self, prefix: &str, error: RuntimeError) {
        if let Ok(mut answers) = self.answers.lock() {
            answers.push((prefix.to_owned(), Err(error)));
        }
    }

    /// The recorded calls.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        self.calls
            .lock()
            .map(|calls| calls.clone())
            .unwrap_or_default()
    }

    /// The texts of the recorded programs.
    #[must_use]
    pub fn programs(&self) -> Vec<String> {
        self.calls().into_iter().map(|call| call.program).collect()
    }
}

impl SystemGateway for FakeGateway {
    /// Runs the program with the options and returns the prepared result.
    fn run_program(
        &self,
        program: &str,
        options: &GatewayOptions,
    ) -> Result<GatewayResult, RuntimeError> {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push(Call {
                program: program.to_owned(),
                preview: options.preview,
                base: options.base.clone(),
            });
        }
        if let Ok(answers) = self.answers.lock() {
            for (prefix, answer) in answers.iter() {
                if program.starts_with(prefix.as_str()) {
                    return answer.clone();
                }
            }
        }
        Ok(GatewayResult::default())
    }
}

/// A host that keeps what is written to it.
#[derive(Default)]
pub struct FakeHost {
    /// Text written to the streams.
    pub written: Vec<(HostStream, String)>,
    /// Lines `read_line` returns, first line first.
    pub lines: Vec<String>,
}

impl PsHost for FakeHost {
    /// Returns the name of the test host.
    fn name(&self) -> &str {
        "ConsoleHost"
    }

    /// Records the text written to the stream.
    fn write(&mut self, stream: HostStream, text: &str) {
        self.written.push((stream, text.to_owned()));
    }

    /// Returns the next prepared input line.
    fn read_line(&mut self, _prompt: Option<&str>) -> Option<String> {
        if self.lines.is_empty() {
            None
        } else {
            Some(self.lines.remove(0))
        }
    }

    /// Returns the next prepared input line as a secure line.
    fn read_line_secure(&mut self, prompt: Option<&str>) -> Option<String> {
        self.read_line(prompt)
    }

    /// Returns the width of the test host.
    fn width(&self) -> usize {
        120
    }

    /// Returns false because the test host is not interactive.
    fn is_interactive(&self) -> bool {
        false
    }

    /// Returns false because the test host does not support ANSI sequences.
    fn supports_ansi(&self) -> bool {
        false
    }
}

/// The context a cmdlet runs in during a test.
pub struct FakeContext {
    types: TypeRegistry,
    /// The bound parameters.
    pub parameters: BoundParameters,
    /// The current pipeline object.
    pub current: Option<Value>,
    /// Whether the command has pipeline input.
    pub expecting: bool,
    /// Objects written to the success stream.
    pub output: Vec<Value>,
    /// Non-terminating errors.
    pub errors: Vec<RuntimeError>,
    /// Warnings.
    pub warnings: Vec<String>,
    /// Verbose messages.
    pub verbose: Vec<String>,
    /// Questions asked by `ShouldProcess`: target and action.
    pub asked: Vec<(String, String)>,
    /// `-WhatIf`.
    pub whatif: bool,
    /// Answer of `ShouldProcess` when not under `-WhatIf`.
    pub confirm: bool,
    /// Whether the upstream commands were stopped.
    pub upstream_stopped: bool,
    /// Location of the session.
    pub directory: PathBuf,
    /// Platform of the session.
    pub os: Platform,
    /// Environment of the session.
    pub env: Vec<(String, String)>,
    /// Variables of the session.
    pub variables: Vec<VariableInfo>,
    /// Aliases of the session.
    pub alias_table: Vec<(String, String)>,
    /// Drives of the session.
    pub drive_table: Vec<DriveInfo>,
    /// The gateway; `None` simulates a session without an engine.
    pub gateway: Option<Arc<FakeGateway>>,
    /// The host.
    pub host_ui: FakeHost,
    stack: Vec<PsLocation>,
}

impl FakeContext {
    /// A context on Linux with the location `/work` and a gateway.
    #[must_use]
    pub fn new() -> FakeContext {
        FakeContext {
            types: TypeRegistry::new(),
            parameters: BoundParameters::new(),
            current: None,
            expecting: false,
            output: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            verbose: Vec::new(),
            asked: Vec::new(),
            whatif: false,
            confirm: true,
            upstream_stopped: false,
            directory: PathBuf::from("/work"),
            os: Platform::Linux,
            env: vec![("HOME".to_owned(), "/home/user".to_owned())],
            variables: Vec::new(),
            alias_table: Vec::new(),
            drive_table: Vec::new(),
            gateway: Some(FakeGateway::new()),
            host_ui: FakeHost::default(),
            stack: Vec::new(),
        }
    }
}

impl Default for FakeContext {
    /// Returns the default fake context.
    fn default() -> Self {
        FakeContext::new()
    }
}

/// The text of a value as `[string]$value` gives it, for the common cases.
fn text_of(value: &Value) -> String {
    match value {
        Value::Null | Value::AutomationNull => String::new(),
        Value::Bool(v) | Value::Switch(v) => (if *v { "True" } else { "False" }).to_owned(),
        Value::String(text) => text.to_string(),
        Value::Int32(v) => v.to_string(),
        Value::Int64(v) => v.to_string(),
        Value::Int16(v) => v.to_string(),
        Value::UInt32(v) => v.to_string(),
        Value::UInt64(v) => v.to_string(),
        Value::Byte(v) => v.to_string(),
        Value::SByte(v) => v.to_string(),
        Value::UInt16(v) => v.to_string(),
        Value::Double(v) => double_text(*v),
        Value::Single(v) => double_text(f64::from(*v)),
        Value::Decimal(v) => v.to_string(),
        Value::BigInt(v) => v.to_string(),
        Value::Char(v) => char::from_u32(u32::from(*v))
            .map(String::from)
            .unwrap_or_default(),
        Value::DateTime(date) => clock::format_net(*date, "G"),
        Value::Array(array) => array
            .to_vec()
            .iter()
            .map(text_of)
            .collect::<Vec<_>>()
            .join(" "),
        Value::Object(object) => match object.base_value() {
            Some(base) => text_of(&base),
            None => String::new(),
        },
        other => other.type_name().unwrap_or_default(),
    }
}

/// Returns the numeric value of the value.
fn number_of(value: &Value) -> Option<f64> {
    crate::values::num_f64(value).filter(|_| !matches!(value, Value::String(_)))
}

impl CallContext for FakeContext {
    /// Returns the type registry of the context.
    fn types(&self) -> &TypeRegistry {
        &self.types
    }

    /// Returns the value without any conversion.
    fn convert(&mut self, value: &Value, _target: &TypeRef) -> Result<Value, RuntimeError> {
        Ok(value.clone())
    }

    /// Converts the value to the named type.
    fn convert_to(&mut self, value: &Value, type_name: &str) -> Result<Value, RuntimeError> {
        match type_name.to_ascii_lowercase().as_str() {
            "string" => Ok(Value::from(text_of(value))),
            "int" | "int32" => match crate::values::num_i64(value) {
                Some(number) => Ok(Value::Int32(num_traits::AsPrimitive::<i32>::as_(number))),
                None => Err(RuntimeError::invalid_cast(
                    &text_of(value),
                    "System.String",
                    "System.Int32",
                )),
            },
            _ => Ok(value.clone()),
        }
    }

    /// Returns the text of the value.
    fn to_text(&mut self, value: &Value) -> String {
        text_of(value)
    }

    /// Returns whether the value is true.
    fn to_bool(&mut self, value: &Value) -> bool {
        match value {
            Value::Null | Value::AutomationNull => false,
            Value::Bool(v) | Value::Switch(v) => *v,
            Value::String(text) => !text.is_empty(),
            Value::Array(array) => !array.is_empty(),
            other => number_of(other) != Some(0.0),
        }
    }

    /// Compares the two values.
    fn compare(
        &mut self,
        left: &Value,
        right: &Value,
        case_sensitive: bool,
    ) -> Result<Ordering, RuntimeError> {
        if let (Some(a), Some(b)) = (number_of(left), number_of(right)) {
            return Ok(a.partial_cmp(&b).unwrap_or(Ordering::Equal));
        }
        if let (Value::DateTime(a), Value::DateTime(b)) = (left, right) {
            return Ok(a.cmp(b));
        }
        let a = text_of(left);
        let b = text_of(right);
        if case_sensitive {
            Ok(a.cmp(&b))
        } else {
            Ok(a.to_lowercase().cmp(&b.to_lowercase()))
        }
    }

    /// Returns whether the two values are equal.
    fn equals(&mut self, left: &Value, right: &Value, case_sensitive: bool) -> bool {
        self.compare(left, right, case_sensitive)
            .map(|order| order == Ordering::Equal)
            .unwrap_or(false)
    }

    /// Reports that script blocks cannot be invoked in the test context.
    fn invoke_script_block(
        &mut self,
        _block: &ScriptBlockRef,
        _this: Option<Value>,
        _input: Option<Value>,
        _args: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        Err(RuntimeError::runtime(
            "Script blocks are not available in the test context.",
        ))
    }

    /// Returns the value of the variable.
    fn get_variable(&self, name: &str) -> Option<Value> {
        self.variables
            .iter()
            .find(|variable| variable.name.eq_ignore_ascii_case(name))
            .map(|variable| variable.value.clone())
    }

    /// Returns the strict mode of the context.
    fn strict_mode(&self) -> u32 {
        0
    }

    /// Returns the current location.
    fn location(&self) -> PathBuf {
        self.directory.clone()
    }

    /// Returns the directory of the process.
    fn process_directory(&self) -> PathBuf {
        self.directory.clone()
    }

    /// Resolves the path against the current location.
    fn resolve_path(&self, path: &str) -> PathBuf {
        if let Some(rest) = path.strip_prefix('~') {
            let home = self
                .env
                .iter()
                .find(|(name, _)| name == "HOME")
                .map(|(_, value)| value.clone())
                .unwrap_or_else(|| "/home/user".to_owned());
            return PathBuf::from(format!("{home}{rest}"));
        }
        if path.starts_with('/') || path.chars().nth(1) == Some(':') {
            return PathBuf::from(path);
        }
        if path == "." {
            return self.directory.clone();
        }
        let trimmed = path.trim_start_matches("./");
        let directory = self.directory.to_string_lossy();
        if directory.starts_with('/') {
            // A POSIX location of the tests keeps its separator on every
            // system; `join` would put `\` in it on Windows.
            return PathBuf::from(format!("{}/{trimmed}", directory.trim_end_matches('/')));
        }
        self.directory.join(trimmed)
    }

    /// Returns the value of the environment variable.
    fn env_var(&self, name: &str) -> Option<String> {
        self.env
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    }

    /// Sets or removes the environment variable.
    fn set_env_var(&mut self, name: &str, value: Option<String>) {
        self.env.retain(|(key, _)| !key.eq_ignore_ascii_case(name));
        if let Some(value) = value {
            self.env.push((name.to_owned(), value));
        }
    }

    /// Returns all environment variables.
    fn environment(&self) -> Vec<(String, String)> {
        self.env.clone()
    }

    /// Returns the platform of the context.
    fn platform(&self) -> Platform {
        self.os
    }

    /// Returns the system gateway of the context.
    fn system(&self) -> Option<Arc<dyn SystemGateway>> {
        self.gateway
            .as_ref()
            .map(|gateway| gateway.clone() as Arc<dyn SystemGateway>)
    }

    /// Returns the host of the context.
    fn host(&mut self) -> &mut dyn PsHost {
        &mut self.host_ui
    }

    /// Returns false because the test context is never stopping.
    fn stopping(&self) -> bool {
        false
    }
}

impl SessionAccess for FakeContext {
    /// Returns the value of the variable.
    fn get_variable(&self, name: &str) -> Option<Value> {
        CallContext::get_variable(self, name)
    }

    /// Sets the value of the variable.
    fn set_variable(
        &mut self,
        name: &str,
        value: Value,
        options: &VariableOptions,
    ) -> Result<(), RuntimeError> {
        self.variables
            .retain(|variable| !variable.name.eq_ignore_ascii_case(name));
        self.variables.push(VariableInfo {
            name: name.to_owned(),
            value,
            options: options.clone(),
        });
        Ok(())
    }

    /// Removes the variable and returns whether it existed.
    fn remove_variable(&mut self, name: &str, _scope: Option<&str>) -> Result<bool, RuntimeError> {
        let before = self.variables.len();
        self.variables
            .retain(|variable| !variable.name.eq_ignore_ascii_case(name));
        Ok(self.variables.len() != before)
    }

    /// Returns the variables of the context.
    fn variables(&self, _scope: Option<&str>) -> Vec<VariableInfo> {
        self.variables.clone()
    }

    /// Returns the current location of the context.
    fn location(&self) -> PsLocation {
        PsLocation {
            drive: "/".to_owned(),
            provider: "FileSystem".to_owned(),
            path: self.directory.to_string_lossy().into_owned(),
        }
    }

    /// Sets the current location of the context.
    fn set_location(&mut self, location: PsLocation) {
        self.directory = PathBuf::from(location.path);
    }

    /// Returns the location stack.
    fn location_stack(&mut self, _name: Option<&str>) -> &mut Vec<PsLocation> {
        &mut self.stack
    }

    /// Returns the drives of the context.
    fn drives(&self) -> Vec<DriveInfo> {
        self.drive_table.clone()
    }

    /// Adds the drive to the context.
    fn add_drive(&mut self, drive: DriveInfo) -> Result<(), RuntimeError> {
        self.drive_table.push(drive);
        Ok(())
    }

    /// Removes the drive and returns whether it existed.
    fn remove_drive(&mut self, name: &str) -> bool {
        let before = self.drive_table.len();
        self.drive_table
            .retain(|drive| !drive.name.eq_ignore_ascii_case(name));
        self.drive_table.len() != before
    }

    /// Returns the target of the alias.
    fn get_alias(&self, name: &str) -> Option<String> {
        self.alias_table
            .iter()
            .find(|(alias, _)| alias.eq_ignore_ascii_case(name))
            .map(|(_, target)| target.clone())
    }

    /// Sets the alias to the target.
    fn set_alias(
        &mut self,
        name: &str,
        target: &str,
        _options: &VariableOptions,
    ) -> Result<(), RuntimeError> {
        self.alias_table
            .retain(|(alias, _)| !alias.eq_ignore_ascii_case(name));
        self.alias_table.push((name.to_owned(), target.to_owned()));
        Ok(())
    }

    /// Removes the alias and returns whether it existed.
    fn remove_alias(&mut self, name: &str) -> bool {
        let before = self.alias_table.len();
        self.alias_table
            .retain(|(alias, _)| !alias.eq_ignore_ascii_case(name));
        self.alias_table.len() != before
    }

    /// Returns the aliases of the context.
    fn aliases(&self) -> Vec<(String, String)> {
        self.alias_table.clone()
    }

    /// Returns none because the test context has no functions.
    fn get_function(&self, _name: &str) -> Option<ScriptBlockRef> {
        None
    }

    fn set_function(&mut self, _name: &str, _body: ScriptBlockRef) {}

    /// Returns false because the test context has no functions.
    fn remove_function(&mut self, _name: &str) -> bool {
        false
    }

    /// Returns no commands because the test context has none.
    fn find_commands(&self, _pattern: &str, _kinds: &[CommandKind]) -> Vec<CommandSummary> {
        Vec::new()
    }

    /// Returns no values because the test context does not run scripts.
    fn invoke_text(&mut self, _script: &str) -> Result<Vec<Value>, RuntimeError> {
        Ok(Vec::new())
    }

    /// Reports that commands cannot be invoked in the test context.
    fn invoke_command(
        &mut self,
        _name: &str,
        _args: Vec<Value>,
        _input: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        Err(RuntimeError::runtime(
            "Commands are not available in the test context.",
        ))
    }
}

impl CmdletContext for FakeContext {
    /// Returns the name of the command.
    fn command_name(&self) -> &str {
        "test"
    }

    /// Returns the bound parameters.
    fn bound(&self) -> &BoundParameters {
        &self.parameters
    }

    /// Returns the name of the parameter set.
    fn parameter_set(&self) -> &str {
        "__AllParameterSets"
    }

    /// Returns the current input object.
    fn input(&self) -> Option<&Value> {
        self.current.as_ref()
    }

    /// Returns whether the cmdlet expects input.
    fn expecting_input(&self) -> bool {
        self.expecting
    }

    /// Writes the value to the output.
    fn write_object(&mut self, value: Value) -> Result<(), RuntimeError> {
        self.output.push(value);
        Ok(())
    }

    /// Records the error written by the cmdlet.
    fn write_error(&mut self, error: RuntimeError) -> Result<(), RuntimeError> {
        self.errors.push(error);
        Ok(())
    }

    /// Records the warning written by the cmdlet.
    fn write_warning(&mut self, message: &str) {
        self.warnings.push(message.to_owned());
    }

    /// Records the verbose message written by the cmdlet.
    fn write_verbose(&mut self, message: &str) {
        self.verbose.push(message.to_owned());
    }

    fn write_debug(&mut self, _message: &str) {}

    fn write_information(&mut self, _data: Value, _tags: &[String]) {}

    fn write_progress(&mut self, _record: ProgressRecord) {}

    /// Returns whether the action on the target should be processed.
    fn should_process(&mut self, target: &str, action: &str) -> Result<bool, RuntimeError> {
        self.asked.push((target.to_owned(), action.to_owned()));
        if self.whatif {
            return Ok(false);
        }
        Ok(self.confirm)
    }

    /// Returns whether the what-if mode is set.
    fn what_if(&self) -> bool {
        self.whatif
    }

    /// Returns whether the operation should continue.
    fn should_continue(&mut self, _query: &str, _caption: &str) -> Result<bool, RuntimeError> {
        Ok(true)
    }

    /// Marks the upstream commands as stopped.
    fn stop_upstream(&mut self) {
        self.upstream_stopped = true;
    }

    /// Returns the session access of the context.
    fn session(&mut self) -> &mut dyn SessionAccess {
        self
    }
}

/// What a cmdlet produced in a test.
pub struct Outcome {
    /// Objects of the success stream.
    pub output: Vec<Value>,
    /// Non-terminating errors.
    pub errors: Vec<RuntimeError>,
    /// The terminating error, when the cmdlet failed.
    pub failure: Option<RuntimeError>,
    /// Warnings.
    pub warnings: Vec<String>,
    /// The context after the run.
    pub context: FakeContext,
}

impl Outcome {
    /// The programs the cmdlet ran through the gateway.
    #[must_use]
    pub fn programs(&self) -> Vec<String> {
        match &self.context.gateway {
            Some(gateway) => gateway.programs(),
            None => Vec::new(),
        }
    }

    /// The calls the cmdlet made through the gateway.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        match &self.context.gateway {
            Some(gateway) => gateway.calls(),
            None => Vec::new(),
        }
    }

    /// The output as texts, converted the way the context converts values.
    #[must_use]
    pub fn texts(&mut self) -> Vec<String> {
        let output = self.output.clone();
        output
            .iter()
            .map(|value| self.context.to_text(value))
            .collect()
    }
}

/// Runs the cmdlet `name` of `registry` the way the runtime does.
///
/// `parameters` are bound for every call; each element of `input` is one
/// `process` call. A command without input is processed once.
#[must_use]
pub fn run_in(
    mut context: FakeContext,
    registry: &CommandRegistry,
    name: &str,
    parameters: Vec<(&str, Value)>,
    input: Vec<Value>,
) -> Outcome {
    let mut bound = BoundParameters::new();
    for (parameter, value) in parameters {
        bound.insert(parameter.to_owned(), value);
    }
    context.parameters = bound;
    context.expecting = !input.is_empty();
    let mut failure: Option<RuntimeError> = None;
    match registry.get(name) {
        None => {
            failure = Some(RuntimeError::runtime(format!(
                "The cmdlet {name} is not registered."
            )));
        }
        Some(cmdlet) => {
            let mut instance = cmdlet.create();
            let mut result = instance.begin(&mut context);
            if result.is_ok() {
                if input.is_empty() {
                    context.current = None;
                    result = instance.process(&mut context);
                } else {
                    for item in input {
                        context.current = Some(item);
                        result = instance.process(&mut context);
                        if result.is_err() || context.upstream_stopped {
                            break;
                        }
                    }
                }
            }
            context.current = None;
            if result.is_ok() {
                result = instance.end(&mut context);
            }
            if let Err(error) = result {
                failure = Some(error);
            }
        }
    }
    Outcome {
        output: std::mem::take(&mut context.output),
        errors: std::mem::take(&mut context.errors),
        failure,
        warnings: std::mem::take(&mut context.warnings),
        context,
    }
}

/// A registry with every cmdlet of the crate on Linux.
#[must_use]
pub fn registry() -> CommandRegistry {
    let mut registry = CommandRegistry::new();
    crate::register(&mut registry, Platform::Linux);
    registry
}

/// Runs a cmdlet with a fresh context.
#[must_use]
pub fn run(name: &str, parameters: Vec<(&str, Value)>, input: Vec<Value>) -> Outcome {
    run_in(FakeContext::new(), &registry(), name, parameters, input)
}

/// A custom object from property names and values.
#[must_use]
pub fn object(properties: Vec<(&str, Value)>) -> Value {
    crate::values::custom(properties)
}

/// A switch parameter set on.
#[must_use]
pub fn on() -> Value {
    Value::Switch(true)
}

/// A string value.
#[must_use]
pub fn text(value: &str) -> Value {
    Value::from(value)
}

/// An `object[]` of strings.
#[must_use]
pub fn texts(values: &[&str]) -> Value {
    Value::array(values.iter().map(|value| Value::from(*value)).collect())
}

/// The value of a property of an output object, as text.
#[must_use]
pub fn property(context: &mut FakeContext, value: &Value, name: &str) -> String {
    match crate::values::get_member(context, value, name) {
        Ok(Some(found)) => context.to_text(&found),
        _ => String::from("<missing>"),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
