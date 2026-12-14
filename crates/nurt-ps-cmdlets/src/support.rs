// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::support
// Responsibility:   Declaration helpers, parameter access, errors and gateway calls shared by the cmdlets.
// Dependencies:     nurt_ps_runtime, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Declaration helpers, parameter access, errors and gateway calls shared by
//! the cmdlets.

use std::sync::Arc;

use nurt_ps_runtime::cmdlet::{ConfirmImpact, VariableOptions};
use nurt_ps_runtime::error::E_NOT_IMPLEMENTED;
use nurt_ps_runtime::{
    BoundParameters, CallContext, Cmdlet, CmdletContext, CmdletInfo, CmdletInstance,
    CommandRegistry, ErrorCategory, GatewayOptions, GatewayResult, ParameterSpec, Platform,
    Platforms, RuntimeError, Value,
};

use crate::values::{items_of, num_f64, num_i64};

/// Result of a cmdlet block.
pub(crate) type Run = Result<(), RuntimeError>;

/// Declaration of one cmdlet under construction.
pub(crate) struct Spec {
    info: CmdletInfo,
}

impl Spec {
    /// A cmdlet `name` of `module` with a one-sentence synopsis.
    pub(crate) fn new(name: &'static str, module: &'static str, synopsis: &'static str) -> Spec {
        Spec {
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
        }
    }

    /// Sets the built-in aliases.
    pub(crate) fn aliases(mut self, aliases: &'static [&'static str]) -> Spec {
        self.info.aliases = aliases;
        self
    }

    /// Sets the parameters.
    pub(crate) fn params(mut self, parameters: Vec<ParameterSpec>) -> Spec {
        self.info.parameters = parameters;
        self
    }

    /// The cmdlet accepts `-WhatIf` and `-Confirm`.
    pub(crate) fn should_process(mut self, impact: ConfirmImpact) -> Spec {
        self.info.supports_should_process = true;
        self.info.confirm_impact = impact;
        self
    }

    /// Sets the default parameter set.
    pub(crate) fn default_set(mut self, name: &'static str) -> Spec {
        self.info.default_parameter_set = Some(name);
        self
    }

    /// Sets the `[OutputType()]` names.
    pub(crate) fn output(mut self, types: &'static [&'static str]) -> Spec {
        self.info.output_types = types;
        self
    }

    /// Restricts the systems on which the cmdlet exists.
    pub(crate) fn platforms(mut self, platforms: Platforms) -> Spec {
        self.info.platforms = platforms;
        self
    }

    /// Adds the cmdlet to the registry; `make` creates one instance per
    /// command.
    pub(crate) fn add(
        self,
        registry: &mut CommandRegistry,
        platform: Platform,
        make: fn() -> Box<dyn CmdletInstance>,
    ) {
        registry.register(
            Arc::new(Def {
                info: self.info,
                make,
            }),
            platform,
        );
    }
}

/// A cmdlet: its declaration and the constructor of its instances.
struct Def {
    info: CmdletInfo,
    make: fn() -> Box<dyn CmdletInstance>,
}

impl Cmdlet for Def {
    /// Returns the description of the cmdlet.
    fn info(&self) -> &CmdletInfo {
        &self.info
    }

    /// Creates the instance of the cmdlet.
    fn create(&self) -> Box<dyn CmdletInstance> {
        (self.make)()
    }
}

/// The bound parameters of a command, with typed access.
#[derive(Clone, Debug, Default)]
pub(crate) struct Args {
    map: BoundParameters,
}

impl Args {
    /// A copy of the bound parameters.
    pub(crate) fn of(bound: &BoundParameters) -> Args {
        Args { map: bound.clone() }
    }

    /// Adds the parameters of `other` that are not bound here.
    pub(crate) fn merge_missing(&mut self, other: &Args) {
        for (name, value) in other.map.iter() {
            if !self.map.contains_key(name) {
                self.map.insert(name.clone(), value.clone());
            }
        }
    }

    /// Whether the parameter is bound; an unset switch is not bound.
    pub(crate) fn has(&self, name: &str) -> bool {
        match self.map.get(name) {
            Some(Value::Switch(false)) | None => false,
            Some(_) => true,
        }
    }

    /// The bound value, even `$null`.
    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        self.map.get(name)
    }

    /// The value of a switch.
    pub(crate) fn flag(&self, name: &str) -> bool {
        matches!(
            self.map.get(name),
            Some(Value::Switch(true)) | Some(Value::Bool(true))
        )
    }

    /// The bound value; `None` when unbound or `$null`.
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        self.map.get(name).filter(|v| !v.is_null()).cloned()
    }

    /// The elements of an array parameter or the single value.
    pub(crate) fn items(&self, name: &str) -> Vec<Value> {
        match self.map.get(name) {
            Some(value) => items_of(value),
            None => Vec::new(),
        }
    }

    /// The text of the parameter.
    pub(crate) fn text(&self, cx: &mut dyn CallContext, name: &str) -> Option<String> {
        let value = self.value(name)?;
        Some(cx.to_text(&value))
    }

    /// The texts of an array parameter.
    pub(crate) fn texts(&self, cx: &mut dyn CallContext, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        for item in self.items(name) {
            if !item.is_null() {
                out.push(cx.to_text(&item));
            }
        }
        out
    }

    /// The parameter as an integer.
    pub(crate) fn int(&self, name: &str) -> Option<i64> {
        self.value(name).and_then(|v| num_i64(&v))
    }

    /// The parameter as a floating-point number.
    pub(crate) fn float(&self, name: &str) -> Option<f64> {
        self.value(name).and_then(|v| num_f64(&v))
    }
}

/// A function that runs for each object, or once at the end.
pub(crate) type Step<S> = fn(&mut S, &mut dyn CmdletContext, &Args) -> Run;

/// An instance made of two functions and a state: `step` runs in `process`
/// and receives the parameters bound for the current object; `done` runs in
/// `end` and receives every parameter seen so far.
pub(crate) struct Flow<S> {
    state: S,
    sticky: Args,
    step: Step<S>,
    done: Step<S>,
}

impl<S: Send + 'static> Flow<S> {
    /// A boxed instance.
    pub(crate) fn boxed(state: S, step: Step<S>, done: Step<S>) -> Box<dyn CmdletInstance> {
        Box::new(Flow {
            state,
            sticky: Args::default(),
            step,
            done,
        })
    }
}

impl<S: Send> CmdletInstance for Flow<S> {
    /// Runs the begin step of the cmdlet.
    fn begin(&mut self, cx: &mut dyn CmdletContext) -> Run {
        let now = Args::of(cx.bound());
        self.sticky.merge_missing(&now);
        Ok(())
    }

    /// Runs the process step of the cmdlet.
    fn process(&mut self, cx: &mut dyn CmdletContext) -> Run {
        let now = Args::of(cx.bound());
        self.sticky.merge_missing(&now);
        (self.step)(&mut self.state, cx, &now)
    }

    /// Runs the end step of the cmdlet.
    fn end(&mut self, cx: &mut dyn CmdletContext) -> Run {
        let now = Args::of(cx.bound());
        self.sticky.merge_missing(&now);
        (self.done)(&mut self.state, cx, &self.sticky)
    }
}

/// A step or a finish that does nothing.
pub(crate) fn nothing<S>(_state: &mut S, _cx: &mut dyn CmdletContext, _args: &Args) -> Run {
    Ok(())
}

/// The pipeline object of the current `process` call: `-InputObject` when
/// bound, otherwise the pipeline object.
pub(crate) fn current_input(cx: &mut dyn CmdletContext, args: &Args) -> Option<Value> {
    if let Some(value) = args.get("InputObject") {
        return Some(value.clone());
    }
    cx.input().cloned()
}

/// A step that stores every input object in the state.
pub(crate) fn collect_input(
    state: &mut Vec<Value>,
    cx: &mut dyn CmdletContext,
    args: &Args,
) -> Run {
    if let Some(value) = current_input(cx, args) {
        state.push(value);
    }
    Ok(())
}

/// A parameter without options.
pub(crate) fn p(name: &'static str, type_name: &'static str) -> ParameterSpec {
    ParameterSpec::new(name, type_name)
}

/// A switch parameter.
pub(crate) fn sw(name: &'static str) -> ParameterSpec {
    ParameterSpec::switch(name)
}

/// The `-InputObject` parameter bound from the pipeline.
pub(crate) fn input_object() -> ParameterSpec {
    ParameterSpec::new("InputObject", "object").from_pipeline()
}

/// `-Path` of the provider cmdlets.
pub(crate) fn path_param() -> ParameterSpec {
    ParameterSpec::new("Path", "string[]")
        .position(0)
        .from_pipeline()
        .from_property()
}

/// `-LiteralPath` of the provider cmdlets.
pub(crate) fn literal_path_param() -> ParameterSpec {
    ParameterSpec::new("LiteralPath", "string[]")
        .aliases(&["PSPath", "LP"])
        .from_property()
}

/// An exception of the "path does not exist" kind.
pub(crate) fn not_found(path: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.ItemNotFoundException",
        format!("Cannot find path '{path}' because it does not exist."),
    )
    .with_id("PathNotFound")
    .with_category(ErrorCategory::ObjectNotFound)
    .with_target(Value::from(path))
}

/// An exception of the "feature not available" kind.
pub(crate) fn unsupported(feature: &str) -> RuntimeError {
    RuntimeError::new(
        "System.NotSupportedException",
        format!("{feature} is not supported by Danaco Nurt."),
    )
    .with_id("NotSupported")
    .with_category(ErrorCategory::NotImplemented)
    .with_nurt_code(E_NOT_IMPLEMENTED)
}

/// A parameter value outside the allowed values.
pub(crate) fn bad_value(parameter: &str, value: &str) -> RuntimeError {
    RuntimeError::argument(format!(
        "Cannot validate argument on parameter '{parameter}'. The argument \"{value}\" is not supported."
    ))
    .with_id("ParameterArgumentValidationError")
}

/// Runs a Nurt program through the gateway of the session.
///
/// `preview` computes the effect only.
pub(crate) fn run_nurt(
    cx: &mut dyn CmdletContext,
    program: &str,
    preview: bool,
) -> Result<GatewayResult, RuntimeError> {
    let gateway = match cx.system() {
        Some(gateway) => gateway,
        None => {
            return Err(RuntimeError::new(
                "System.InvalidOperationException",
                "The Nurt engine is not available in this session, so the command cannot reach the system.",
            )
            .with_id("EngineUnavailable")
            .with_category(ErrorCategory::NotImplemented)
            .with_nurt_code(E_NOT_IMPLEMENTED));
        }
    };
    let options = GatewayOptions {
        preview,
        base: Some(cx.location()),
        environment: Vec::new(),
    };
    gateway.run_program(program, &options)
}

/// Runs a changing program under `ShouldProcess`: the program runs when the
/// action is confirmed, and as a preview under `-WhatIf`. Returns `None`
/// when nothing ran.
pub(crate) fn run_change(
    cx: &mut dyn CmdletContext,
    target: &str,
    action: &str,
    program: &str,
) -> Result<Option<GatewayResult>, RuntimeError> {
    if cx.should_process(target, action)? {
        return Ok(Some(run_nurt(cx, program, false)?));
    }
    if cx.what_if() {
        return Ok(Some(run_nurt(cx, program, true)?));
    }
    Ok(None)
}

/// Options for a variable set by a cmdlet.
pub(crate) fn plain_variable() -> VariableOptions {
    VariableOptions::default()
}

/// A JSON string field.
pub(crate) fn jstr(record: &serde_json::Value, key: &str) -> Option<String> {
    record.get(key).and_then(|v| v.as_str()).map(str::to_owned)
}

/// A JSON integer field.
pub(crate) fn ji64(record: &serde_json::Value, key: &str) -> Option<i64> {
    record.get(key).and_then(|v| v.as_i64())
}

/// A JSON boolean field.
pub(crate) fn jbool(record: &serde_json::Value, key: &str) -> Option<bool> {
    record.get(key).and_then(|v| v.as_bool())
}

/// The newline of the platform of the session.
pub(crate) fn newline(platform: Platform) -> &'static str {
    if platform == Platform::Windows {
        "\r\n"
    } else {
        "\n"
    }
}

/// Splits text into lines at `\n`, `\r\n` and `\r`; the last line has no
/// terminator and an empty tail is dropped.
pub(crate) fn split_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\n' => lines.push(std::mem::take(&mut current)),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines.push(std::mem::take(&mut current));
            }
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
