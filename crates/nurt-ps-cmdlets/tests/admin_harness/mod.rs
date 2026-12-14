// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_harness
// Responsibility:   Test double of the cmdlet context and of the system gateway, with records read from files.
// Dependencies:     nurt_ps_runtime, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Test double of the cmdlet context and of the system gateway.
//!
//! [`MockGateway`] records every Nurt program that a cmdlet runs and answers
//! with the records of a JSON file of `tests/admin_fixtures`, chosen by the
//! first word of the program. [`Harness`] runs one cmdlet with bound
//! parameters and collects its output, its errors and the calls of
//! `ShouldProcess`.

#![allow(
    clippy::indexing_slicing,
    dead_code,
    clippy::panic,
    reason = "each test file uses a part of the harness, and a fixture that cannot be read ends the test"
)]

use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::Arc;

use nurt_ps_runtime::cmdlet::{
    CommandKind, CommandSummary, DriveInfo, ProgressRecord, PsLocation, SessionAccess,
    VariableInfo, VariableOptions,
};
use nurt_ps_runtime::value::ScriptBlockRef;
use nurt_ps_runtime::{
    BoundParameters, CallContext, CmdletContext, CommandRegistry, GatewayOptions, GatewayResult,
    HostStream, Platform, PsHost, RuntimeError, SystemGateway, TypeRef, TypeRegistry, Value,
};
use std::sync::{Mutex, MutexGuard};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Reads the records of a fixture file: a JSON array of objects.
pub(crate) fn fixture(name: &str) -> Vec<serde_json::Value> {
    let path = format!("{}/tests/admin_fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("fixture {path}: {error}"),
    };
    match serde_json::from_str(&text) {
        Ok(records) => records,
        Err(error) => panic!("fixture {path}: {error}"),
    }
}

/// What the double answers for a program.
enum Answer {
    Records(Vec<serde_json::Value>),
    Failure(RuntimeError),
}

/// Gateway that records programs and answers from fixtures.
#[derive(Default)]
pub(crate) struct MockGateway {
    calls: Mutex<Vec<(String, bool)>>,
    answers: Mutex<Vec<(String, Answer)>>,
}

impl MockGateway {
    /// Answers the programs that start with `prefix` with the records of
    /// the fixture file `file`.
    pub(crate) fn respond(&self, prefix: &str, file: &str) {
        lock(&self.answers).push((prefix.to_owned(), Answer::Records(fixture(file))));
    }

    /// Answers the programs that start with `prefix` with these records.
    pub(crate) fn respond_with(&self, prefix: &str, records: Vec<serde_json::Value>) {
        lock(&self.answers).push((prefix.to_owned(), Answer::Records(records)));
    }

    /// Answers the programs that start with `prefix` with an error.
    pub(crate) fn fail(&self, prefix: &str, error: RuntimeError) {
        lock(&self.answers).push((prefix.to_owned(), Answer::Failure(error)));
    }

    /// The programs run so far with their `preview` flag.
    pub(crate) fn calls(&self) -> Vec<(String, bool)> {
        lock(&self.calls).clone()
    }
}

impl SystemGateway for MockGateway {
    fn run_program(
        &self,
        program: &str,
        options: &GatewayOptions,
    ) -> Result<GatewayResult, RuntimeError> {
        lock(&self.calls).push((program.to_owned(), options.preview));
        let answers = lock(&self.answers);
        for (prefix, answer) in answers.iter() {
            if program.starts_with(prefix.as_str()) {
                return match answer {
                    Answer::Records(records) => Ok(GatewayResult {
                        records: records.clone(),
                        changed: 1,
                        ..GatewayResult::default()
                    }),
                    Answer::Failure(error) => Err(error.clone()),
                };
            }
        }
        Ok(GatewayResult {
            changed: 1,
            ..GatewayResult::default()
        })
    }
}

/// The error of the engine for a command it does not know.
pub(crate) fn unknown_command(name: &str) -> RuntimeError {
    RuntimeError::new(
        "System.IO.IOException",
        format!("E_UNKNOWN_COMMAND: `{name}` is not a command"),
    )
}

struct Buffer {
    text: String,
}

impl PsHost for Buffer {
    fn name(&self) -> &str {
        "TestHost"
    }
    fn write(&mut self, _stream: HostStream, text: &str) {
        self.text.push_str(text);
    }
    fn read_line(&mut self, _prompt: Option<&str>) -> Option<String> {
        None
    }
    fn read_line_secure(&mut self, _prompt: Option<&str>) -> Option<String> {
        None
    }
    fn width(&self) -> usize {
        120
    }
    fn is_interactive(&self) -> bool {
        false
    }
    fn supports_ansi(&self) -> bool {
        false
    }
}

struct Session {
    stack: Vec<PsLocation>,
}

impl SessionAccess for Session {
    fn get_variable(&self, _name: &str) -> Option<Value> {
        None
    }
    fn set_variable(
        &mut self,
        _name: &str,
        _value: Value,
        _options: &VariableOptions,
    ) -> Result<(), RuntimeError> {
        Ok(())
    }
    fn remove_variable(&mut self, _name: &str, _scope: Option<&str>) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    fn variables(&self, _scope: Option<&str>) -> Vec<VariableInfo> {
        Vec::new()
    }
    fn location(&self) -> PsLocation {
        PsLocation {
            drive: "/".to_owned(),
            provider: "FileSystem".to_owned(),
            path: "/work".to_owned(),
        }
    }
    fn set_location(&mut self, _location: PsLocation) {}
    fn location_stack(&mut self, _name: Option<&str>) -> &mut Vec<PsLocation> {
        &mut self.stack
    }
    fn drives(&self) -> Vec<DriveInfo> {
        Vec::new()
    }
    fn add_drive(&mut self, _drive: DriveInfo) -> Result<(), RuntimeError> {
        Ok(())
    }
    fn remove_drive(&mut self, _name: &str) -> bool {
        false
    }
    fn get_alias(&self, _name: &str) -> Option<String> {
        None
    }
    fn set_alias(
        &mut self,
        _name: &str,
        _target: &str,
        _options: &VariableOptions,
    ) -> Result<(), RuntimeError> {
        Ok(())
    }
    fn remove_alias(&mut self, _name: &str) -> bool {
        false
    }
    fn aliases(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    fn get_function(&self, _name: &str) -> Option<ScriptBlockRef> {
        None
    }
    fn set_function(&mut self, _name: &str, _body: ScriptBlockRef) {}
    fn remove_function(&mut self, _name: &str) -> bool {
        false
    }
    fn find_commands(&self, _pattern: &str, _kinds: &[CommandKind]) -> Vec<CommandSummary> {
        Vec::new()
    }
    fn invoke_text(&mut self, _script: &str) -> Result<Vec<Value>, RuntimeError> {
        Ok(Vec::new())
    }
    fn invoke_command(
        &mut self,
        _name: &str,
        _args: Vec<Value>,
        _input: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        Ok(Vec::new())
    }
}

/// The context of one running cmdlet.
pub(crate) struct Context {
    registry: TypeRegistry,
    bound: BoundParameters,
    gateway: Option<Arc<MockGateway>>,
    platform: Platform,
    host: Buffer,
    session: Session,
    what_if: bool,
    variables: Vec<(String, Value)>,
    environment: Vec<(String, String)>,
    input: Option<Value>,
    pub outputs: Vec<Value>,
    pub errors: Vec<RuntimeError>,
    pub asked: Vec<(String, String)>,
}

impl CallContext for Context {
    fn types(&self) -> &TypeRegistry {
        &self.registry
    }
    fn convert(&mut self, value: &Value, _target: &TypeRef) -> Result<Value, RuntimeError> {
        Ok(value.clone())
    }
    fn convert_to(&mut self, value: &Value, _type_name: &str) -> Result<Value, RuntimeError> {
        Ok(value.clone())
    }
    fn to_text(&mut self, value: &Value) -> String {
        match value {
            Value::String(text) => text.to_string(),
            Value::Bool(flag) | Value::Switch(flag) => {
                if *flag {
                    "True".to_owned()
                } else {
                    "False".to_owned()
                }
            }
            Value::Int32(number) => number.to_string(),
            Value::Int64(number) => number.to_string(),
            Value::UInt64(number) => number.to_string(),
            Value::Double(number) => number.to_string(),
            Value::Null | Value::AutomationNull => String::new(),
            other => other.type_name().unwrap_or_default(),
        }
    }
    fn to_bool(&mut self, value: &Value) -> bool {
        !value.is_null()
    }
    fn compare(&mut self, _l: &Value, _r: &Value, _cs: bool) -> Result<Ordering, RuntimeError> {
        Ok(Ordering::Equal)
    }
    fn equals(&mut self, left: &Value, right: &Value, _cs: bool) -> bool {
        left == right
    }
    fn invoke_script_block(
        &mut self,
        _block: &ScriptBlockRef,
        _this: Option<Value>,
        _input: Option<Value>,
        _args: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        Ok(Vec::new())
    }
    fn get_variable(&self, name: &str) -> Option<Value> {
        self.variables
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    }
    fn strict_mode(&self) -> u32 {
        0
    }
    fn location(&self) -> PathBuf {
        PathBuf::from("/work")
    }
    fn process_directory(&self) -> PathBuf {
        PathBuf::from("/work")
    }
    fn resolve_path(&self, path: &str) -> PathBuf {
        let candidate = PathBuf::from(path);
        if candidate.is_absolute() || path.starts_with('/') || path.contains(':') {
            candidate
        } else {
            // The location keeps its POSIX separator on every system; `join`
            // would put `\` in it on Windows.
            PathBuf::from(format!("/work/{path}"))
        }
    }
    fn env_var(&self, name: &str) -> Option<String> {
        self.environment
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    }
    fn set_env_var(&mut self, name: &str, value: Option<String>) {
        self.environment.retain(|(key, _)| key != name);
        if let Some(value) = value {
            self.environment.push((name.to_owned(), value));
        }
    }
    fn environment(&self) -> Vec<(String, String)> {
        self.environment.clone()
    }
    fn platform(&self) -> Platform {
        self.platform
    }
    fn system(&self) -> Option<Arc<dyn SystemGateway>> {
        self.gateway
            .as_ref()
            .map(|gateway| -> Arc<dyn SystemGateway> { gateway.clone() })
    }
    fn host(&mut self) -> &mut dyn PsHost {
        &mut self.host
    }
    fn stopping(&self) -> bool {
        false
    }
}

impl CmdletContext for Context {
    fn command_name(&self) -> &str {
        "test"
    }
    fn bound(&self) -> &BoundParameters {
        &self.bound
    }
    fn parameter_set(&self) -> &str {
        "__AllParameterSets"
    }
    fn input(&self) -> Option<&Value> {
        self.input.as_ref()
    }
    fn expecting_input(&self) -> bool {
        self.input.is_some()
    }
    fn write_object(&mut self, value: Value) -> Result<(), RuntimeError> {
        self.outputs.push(value);
        Ok(())
    }
    fn write_error(&mut self, error: RuntimeError) -> Result<(), RuntimeError> {
        self.errors.push(error);
        Ok(())
    }
    fn write_warning(&mut self, _message: &str) {}
    fn write_verbose(&mut self, _message: &str) {}
    fn write_debug(&mut self, _message: &str) {}
    fn write_information(&mut self, _data: Value, _tags: &[String]) {}
    fn write_progress(&mut self, _record: ProgressRecord) {}
    fn should_process(&mut self, target: &str, action: &str) -> Result<bool, RuntimeError> {
        self.asked.push((target.to_owned(), action.to_owned()));
        Ok(!self.what_if)
    }
    fn what_if(&self) -> bool {
        self.what_if
    }
    fn should_continue(&mut self, _query: &str, _caption: &str) -> Result<bool, RuntimeError> {
        Ok(true)
    }
    fn stop_upstream(&mut self) {}
    fn session(&mut self) -> &mut dyn SessionAccess {
        &mut self.session
    }
}

/// What one run of a cmdlet produced.
pub(crate) struct Outcome {
    /// The objects written to the success stream.
    pub outputs: Vec<Value>,
    /// The non-terminating errors.
    pub errors: Vec<RuntimeError>,
    /// The terminating error, if any.
    pub result: Result<(), RuntimeError>,
    /// The programs run through the gateway, with `preview`.
    pub programs: Vec<(String, bool)>,
    /// The `ShouldProcess` calls as target and action.
    pub asked: Vec<(String, String)>,
}

impl Outcome {
    /// The text of the programs run, one per entry.
    pub(crate) fn texts(&self) -> Vec<String> {
        self.programs.iter().map(|(text, _)| text.clone()).collect()
    }

    /// The Nurt code of the terminating error, if there is one.
    pub(crate) fn code(&self) -> Option<&'static str> {
        self.result.as_ref().err().and_then(|error| error.nurt_code)
    }

    /// The message of the terminating error, empty when there is none.
    pub(crate) fn message(&self) -> String {
        self.result
            .as_ref()
            .err()
            .map(|error| error.message.clone())
            .unwrap_or_default()
    }

    /// The single program run.
    pub(crate) fn program(&self) -> String {
        assert_eq!(self.programs.len(), 1, "programs: {:?}", self.programs);
        self.programs[0].0.clone()
    }
}

/// A cmdlet run under construction.
pub(crate) struct Harness {
    platform: Platform,
    gateway: Option<Arc<MockGateway>>,
    bound: Vec<(String, Value)>,
    what_if: bool,
    variables: Vec<(String, Value)>,
    environment: Vec<(String, String)>,
    input: Option<Value>,
}

impl Harness {
    /// A run on Windows with a gateway that answers with no records.
    pub(crate) fn new() -> Self {
        Harness {
            platform: Platform::Windows,
            gateway: Some(Arc::new(MockGateway::default())),
            bound: Vec::new(),
            what_if: false,
            variables: Vec::new(),
            environment: vec![("COMPUTERNAME".to_owned(), "WS01".to_owned())],
            input: None,
        }
    }

    /// Sets the system.
    pub(crate) fn platform(mut self, platform: Platform) -> Self {
        self.platform = platform;
        self
    }

    /// Runs without a gateway.
    pub(crate) fn no_gateway(mut self) -> Self {
        self.gateway = None;
        self
    }

    /// Binds a parameter.
    pub(crate) fn arg(mut self, name: &str, value: Value) -> Self {
        self.bound.push((name.to_owned(), value));
        self
    }

    /// Binds a text parameter.
    pub(crate) fn text(self, name: &str, value: &str) -> Self {
        self.arg(name, Value::from(value))
    }

    /// Binds a switch.
    pub(crate) fn switch(self, name: &str) -> Self {
        self.arg(name, Value::Switch(true))
    }

    /// Binds a text array.
    pub(crate) fn texts(self, name: &str, values: &[&str]) -> Self {
        self.arg(
            name,
            Value::array(values.iter().map(|v| Value::from(*v)).collect()),
        )
    }

    /// Runs under `-WhatIf`.
    pub(crate) fn what_if(mut self) -> Self {
        self.what_if = true;
        self
    }

    /// Defines a variable of the session.
    pub(crate) fn variable(mut self, name: &str, value: Value) -> Self {
        self.variables.push((name.to_owned(), value));
        self
    }

    /// Sets the pipeline object.
    pub(crate) fn input(mut self, value: Value) -> Self {
        self.input = Some(value);
        self
    }

    /// Answers the programs that start with `prefix` from a fixture file.
    pub(crate) fn respond(self, prefix: &str, file: &str) -> Self {
        if let Some(gateway) = &self.gateway {
            gateway.respond(prefix, file);
        }
        self
    }

    /// Answers the programs that start with `prefix` with these records.
    pub(crate) fn respond_with(self, prefix: &str, records: Vec<serde_json::Value>) -> Self {
        if let Some(gateway) = &self.gateway {
            gateway.respond_with(prefix, records);
        }
        self
    }

    /// Answers the programs that start with `prefix` with an error.
    pub(crate) fn fail(self, prefix: &str, error: RuntimeError) -> Self {
        if let Some(gateway) = &self.gateway {
            gateway.fail(prefix, error);
        }
        self
    }

    /// Calls `function` with the context of a cmdlet that has the bound
    /// parameters of the harness; for the functions that the cmdlets
    /// publish, such as the helpers of the `IIS:` provider. Returns the
    /// result and the programs run through the gateway.
    pub(crate) fn call<R>(
        self,
        function: impl FnOnce(&mut dyn CmdletContext) -> R,
    ) -> (R, Vec<(String, bool)>) {
        let mut bound = BoundParameters::new();
        for (key, value) in self.bound {
            bound.insert(key, value);
        }
        let mut context = Context {
            registry: TypeRegistry::new(),
            bound,
            gateway: self.gateway.clone(),
            platform: self.platform,
            host: Buffer {
                text: String::new(),
            },
            session: Session { stack: Vec::new() },
            what_if: self.what_if,
            variables: self.variables,
            environment: self.environment,
            input: self.input,
            outputs: Vec::new(),
            errors: Vec::new(),
            asked: Vec::new(),
        };
        let result = function(&mut context);
        let programs = self
            .gateway
            .map(|gateway| gateway.calls())
            .unwrap_or_default();
        (result, programs)
    }

    /// Runs the cmdlet `name` from the administration modules.
    pub(crate) fn run(self, name: &str) -> Outcome {
        let mut registry = CommandRegistry::new();
        nurt_ps_cmdlets::register_admin(&mut registry, self.platform);
        let Some(cmdlet) = registry.get(name) else {
            return Outcome {
                outputs: Vec::new(),
                errors: Vec::new(),
                result: Err(RuntimeError::runtime(format!("{name} is not registered"))),
                programs: Vec::new(),
                asked: Vec::new(),
            };
        };
        let mut bound = BoundParameters::new();
        for (key, value) in self.bound {
            bound.insert(key, value);
        }
        let mut context = Context {
            registry: TypeRegistry::new(),
            bound,
            gateway: self.gateway.clone(),
            platform: self.platform,
            host: Buffer {
                text: String::new(),
            },
            session: Session { stack: Vec::new() },
            what_if: self.what_if,
            variables: self.variables,
            environment: self.environment,
            input: self.input,
            outputs: Vec::new(),
            errors: Vec::new(),
            asked: Vec::new(),
        };
        let mut instance = cmdlet.create();
        let result = instance.process(&mut context);
        Outcome {
            outputs: context.outputs,
            errors: context.errors,
            result,
            programs: self
                .gateway
                .map(|gateway| gateway.calls())
                .unwrap_or_default(),
            asked: context.asked,
        }
    }
}

/// The value of the property `name` of an object value, as text.
pub(crate) fn prop(value: &Value, name: &str) -> String {
    match value {
        Value::Object(object) => match object.member(name) {
            Some(nurt_ps_runtime::PsMember::NoteProperty { value, .. }) => match value {
                Value::String(text) => text.to_string(),
                Value::Bool(flag) => flag.to_string(),
                Value::Int64(number) => number.to_string(),
                Value::Int32(number) => number.to_string(),
                Value::Null => "$null".to_owned(),
                other => other.type_name().unwrap_or_default(),
            },
            _ => "<missing>".to_owned(),
        },
        _ => "<not an object>".to_owned(),
    }
}

/// A text value.
pub(crate) fn s(text: &str) -> Value {
    Value::from(text)
}

/// An `object[]` of texts.
pub(crate) fn arr(items: &[&str]) -> Value {
    Value::array(items.iter().map(|item| Value::from(*item)).collect())
}

/// A hashtable of texts and values.
pub(crate) fn table(entries: Vec<(&str, Value)>) -> Value {
    let table = nurt_ps_runtime::PsHashtable::new(false);
    for (key, value) in entries {
        table.insert(Value::from(key), value);
    }
    Value::Hashtable(table)
}

/// The first type name of an object value.
pub(crate) fn first_type(value: &Value) -> String {
    match value {
        Value::Object(object) => object.type_names().first().cloned().unwrap_or_default(),
        _ => String::new(),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
