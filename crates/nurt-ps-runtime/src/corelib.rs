// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::core
// Responsibility:   Cmdlets of the language core: pipeline, streams, variables, locations.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets that belong to the language itself.
//!
//! They are registered by [`register_core`]: `ForEach-Object`,
//! `Where-Object`, the `Write-*` and `Out-*` cmdlets, the formatting
//! cmdlets, the variable, alias, location and drive cmdlets, and the
//! commands that run other code. The jobs, modules and object cmdlets are in
//! [`crate::core_more`].

use std::sync::Arc;

use nurt_ps_syntax::ast::BinaryOperator;

use crate::cmdlet::{
    Cmdlet, CmdletContext, CmdletInfo, CmdletInstance, CommandKind, ConfirmImpact, DriveInfo,
    ParameterSpec, Platforms, ProgressRecord, PsLocation, VariableOptions,
};
use crate::context::{CallContext, HostStream, Platform};
use crate::error::{ErrorCategory, RuntimeError};
use crate::format::{Column, FormatOptions, ViewKind, column, format_text_value};
use crate::interp::{Collect, Flow, Interp};
use crate::psobject::PsObject;
use crate::registry::CommandRegistry;
use crate::value::{PsHashtable, Value};

/// A cmdlet made from a declaration and a function that creates the
/// instance.
pub(crate) struct FnCmdlet {
    pub(crate) info: CmdletInfo,
    pub(crate) make: fn() -> Box<dyn CmdletInstance>,
}

impl Cmdlet for FnCmdlet {
    /// Returns the description of the cmdlet.
    fn info(&self) -> &CmdletInfo {
        &self.info
    }

    /// Creates the instance of the cmdlet.
    fn create(&self) -> Box<dyn CmdletInstance> {
        (self.make)()
    }
}

/// A handler of one phase of a cmdlet.
pub(crate) type Handler = fn(&mut dyn CmdletContext) -> Result<(), RuntimeError>;

/// An instance made of functions for its phases.
pub(crate) struct Phases {
    pub(crate) begin: Option<Handler>,
    pub(crate) process: Option<Handler>,
    pub(crate) end: Option<Handler>,
}

impl CmdletInstance for Phases {
    /// Runs the begin phase of the cmdlet.
    fn begin(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        match self.begin {
            Some(handler) => handler(cx),
            None => Ok(()),
        }
    }

    /// Runs the process phase of the cmdlet.
    fn process(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        match self.process {
            Some(handler) => handler(cx),
            None => Ok(()),
        }
    }

    /// Runs the end phase of the cmdlet.
    fn end(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        match self.end {
            Some(handler) => handler(cx),
            None => Ok(()),
        }
    }
}

/// An instance that collects its input and handles it at the end.
pub(crate) struct Collector {
    pub(crate) items: Vec<Value>,
    pub(crate) finish: fn(&mut dyn CmdletContext, Vec<Value>) -> Result<(), RuntimeError>,
}

impl CmdletInstance for Collector {
    /// Collects the input object.
    fn process(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        match cx.input() {
            Some(item) => self.items.push(item.clone()),
            None => {
                if let Some(direct) = cx.bound().get("InputObject").cloned() {
                    match direct {
                        Value::Array(array) => self.items.extend(array.to_vec()),
                        other => self.items.push(other),
                    }
                }
            }
        }
        Ok(())
    }

    /// Writes the collected objects to the output.
    fn end(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        let items = std::mem::take(&mut self.items);
        (self.finish)(cx, items)
    }
}

/// Declaration helper.
pub(crate) fn info(
    name: &'static str,
    module: &'static str,
    aliases: &'static [&'static str],
    parameters: Vec<ParameterSpec>,
    synopsis: &'static str,
) -> CmdletInfo {
    CmdletInfo {
        name,
        module,
        aliases,
        parameters,
        default_parameter_set: None,
        supports_should_process: false,
        confirm_impact: ConfirmImpact::Medium,
        output_types: &[],
        platforms: Platforms::ALL,
        synopsis,
    }
}

/// Adds the cmdlet to the registry for the platform.
fn add(
    registry: &mut CommandRegistry,
    platform: Platform,
    info: CmdletInfo,
    make: fn() -> Box<dyn CmdletInstance>,
) {
    registry.register(Arc::new(FnCmdlet { info, make }), platform);
}

/// Builds the cmdlet instance that runs only the process phase.
fn only_process(handler: Handler) -> Box<dyn CmdletInstance> {
    Box::new(Phases {
        begin: None,
        process: Some(handler),
        end: None,
    })
}

/// The interpreter behind a cmdlet context.
pub(crate) fn interp_of(cx: &mut dyn CmdletContext) -> Result<&mut Interp, RuntimeError> {
    CallContext::runtime_any(cx)
        .and_then(|any| any.downcast_mut::<Interp>())
        .ok_or_else(|| RuntimeError::runtime("The cmdlet runs outside of the interpreter."))
}

/// The bound parameter as a list of values.
pub(crate) fn bound_list(cx: &dyn CmdletContext, name: &str) -> Vec<Value> {
    match cx.bound().get(name) {
        Some(Value::Array(array)) => array.to_vec(),
        Some(Value::Null) | None => Vec::new(),
        Some(other) => vec![other.clone()],
    }
}

/// The bound parameter as a list of texts.
pub(crate) fn bound_texts(cx: &mut dyn CmdletContext, name: &str) -> Vec<String> {
    let values = bound_list(cx, name);
    values.iter().map(|v| cx.to_text(v)).collect()
}

/// The bound parameter as text.
pub(crate) fn bound_text(cx: &mut dyn CmdletContext, name: &str) -> Option<String> {
    let value = cx.bound().get(name).cloned()?;
    if value.is_null() {
        return None;
    }
    Some(cx.to_text(&value))
}

/// Whether a switch is bound and on.
pub(crate) fn flag(cx: &dyn CmdletContext, name: &str) -> bool {
    matches!(
        cx.bound().get(name),
        Some(Value::Switch(true)) | Some(Value::Bool(true))
    )
}

/// Builds the parameter specification with the type.
fn p(name: &'static str, type_name: &'static str) -> ParameterSpec {
    ParameterSpec::new(name, type_name)
}

/// Builds the switch parameter specification.
fn sw(name: &'static str) -> ParameterSpec {
    ParameterSpec::switch(name)
}

/// Converts the flow to an error.
fn flow_error(flow: Flow) -> RuntimeError {
    flow.into_error()
}

// ---------------------------------------------------------------- ForEach-Object

/// The value of the member `name` of `item` for `ForEach-Object NAME`: the
/// property, or the result of the method without arguments
/// (`'a' | ForEach-Object ToUpper`); `None` when the item has neither.
fn member_or_method(
    ip: &mut Interp,
    item: &Value,
    name: &str,
) -> Result<Option<Value>, RuntimeError> {
    if let Some(found) = ip.try_get_member(item, name).map_err(flow_error)? {
        return Ok(Some(found));
    }
    match ip.invoke_member(item, name, Vec::new()) {
        Ok(value) => Ok(Some(value)),
        Err(flow) => {
            let error = flow_error(flow);
            if error.error_id == "MethodNotFound" {
                Ok(None)
            } else {
                Err(error)
            }
        }
    }
}

struct ForEachObject {
    blocks: Vec<Value>,
    parallel_items: Vec<Value>,
}

impl ForEachObject {
    /// Splits the script blocks into the begin, process and end blocks.
    fn split(&self, cx: &dyn CmdletContext) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
        let begin = bound_list(cx, "Begin");
        let end = bound_list(cx, "End");
        let mut process = Vec::new();
        let mut begin_blocks = begin;
        let mut end_blocks = end;
        let listed = &self.blocks;
        match listed.as_slice() {
            [first, middle @ ..]
                if begin_blocks.is_empty() && end_blocks.is_empty() && !middle.is_empty() =>
            {
                begin_blocks.push(first.clone());
                match middle {
                    [] => {}
                    [only] => process.push(only.clone()),
                    [inner @ .., last] => {
                        process.extend(inner.iter().cloned());
                        end_blocks.push(last.clone());
                    }
                }
            }
            _ => process.extend(listed.iter().cloned()),
        }
        (begin_blocks, process, end_blocks)
    }
}

/// Runs the blocks for the item.
fn run_blocks(
    cx: &mut dyn CmdletContext,
    blocks: &[Value],
    item: Option<Value>,
    args: &[Value],
) -> Result<(), RuntimeError> {
    for block in blocks {
        if let Value::ScriptBlock(block) = block {
            let output = cx.invoke_script_block(block, None, item.clone(), args.to_vec())?;
            for value in output {
                cx.write_object(value)?;
            }
        }
    }
    Ok(())
}

impl CmdletInstance for ForEachObject {
    /// Begins the cmdlet and runs the begin blocks.
    fn begin(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        self.blocks = bound_list(cx, "Process");
        if cx.is_bound("Parallel") {
            return Ok(());
        }
        let (begin, _, _) = self.split(cx);
        let args = bound_list(cx, "ArgumentList");
        run_blocks(cx, &begin, None, &args)
    }

    /// Processes the item with the process blocks.
    fn process(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        let item = match cx.input() {
            Some(item) => Some(item.clone()),
            None => cx.bound().get("InputObject").cloned(),
        };
        if cx.is_bound("Parallel") {
            if let Some(item) = item {
                self.parallel_items.push(item);
            }
            return Ok(());
        }
        let args = bound_list(cx, "ArgumentList");
        if let Some(name) = bound_text(cx, "MemberName") {
            let Some(item) = item else { return Ok(()) };
            let ip = interp_of(cx)?;
            let outcome = if args.is_empty() {
                member_or_method(ip, &item, &name)?
            } else {
                Some(ip.invoke_member(&item, &name, args).map_err(flow_error)?)
            };
            if let Some(value) = outcome
                && !matches!(value, Value::AutomationNull)
            {
                cx.write_object(value)?;
            }
            return Ok(());
        }
        let (_, process, _) = self.split(cx);
        if let Some(Value::String(text)) = process.first() {
            let name = text.to_string();
            let Some(item) = item else { return Ok(()) };
            let ip = interp_of(cx)?;
            let found = member_or_method(ip, &item, &name)?;
            if let Some(value) = found
                && !matches!(value, Value::AutomationNull)
            {
                cx.write_object(value)?;
            }
            return Ok(());
        }
        run_blocks(cx, &process, item, &args)
    }

    /// Ends the cmdlet and runs the end blocks.
    fn end(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        if cx.is_bound("Parallel") {
            let Some(Value::ScriptBlock(block)) = cx.bound().get("Parallel").cloned() else {
                return Err(RuntimeError::runtime(
                    "The Parallel parameter needs a script block.",
                ));
            };
            let throttle = match cx.bound().get("ThrottleLimit").cloned() {
                Some(value) => num_traits::AsPrimitive::<usize>::as_(
                    crate::convert::int_of(&value).unwrap_or(5),
                ),
                None => 5,
            };
            let items = std::mem::take(&mut self.parallel_items);
            let ip = interp_of(cx)?;
            let output = ip
                .run_parallel(&block, items, throttle)
                .map_err(flow_error)?;
            for value in output {
                cx.write_object(value)?;
            }
            return Ok(());
        }
        let (_, _, end) = self.split(cx);
        let args = bound_list(cx, "ArgumentList");
        run_blocks(cx, &end, None, &args)
    }
}

// ---------------------------------------------------------------- Where-Object

const COMPARISONS: &[(&str, BinaryOperator)] = &[
    ("EQ", BinaryOperator::Ieq),
    ("CEQ", BinaryOperator::Ceq),
    ("NE", BinaryOperator::Ine),
    ("CNE", BinaryOperator::Cne),
    ("GT", BinaryOperator::Igt),
    ("CGT", BinaryOperator::Cgt),
    ("LT", BinaryOperator::Ilt),
    ("CLT", BinaryOperator::Clt),
    ("GE", BinaryOperator::Ige),
    ("CGE", BinaryOperator::Cge),
    ("LE", BinaryOperator::Ile),
    ("CLE", BinaryOperator::Cle),
    ("Like", BinaryOperator::Ilike),
    ("CLike", BinaryOperator::Clike),
    ("NotLike", BinaryOperator::Inotlike),
    ("CNotLike", BinaryOperator::Cnotlike),
    ("Match", BinaryOperator::Imatch),
    ("CMatch", BinaryOperator::Cmatch),
    ("NotMatch", BinaryOperator::Inotmatch),
    ("CNotMatch", BinaryOperator::Cnotmatch),
    ("Contains", BinaryOperator::Icontains),
    ("CContains", BinaryOperator::Ccontains),
    ("NotContains", BinaryOperator::Inotcontains),
    ("CNotContains", BinaryOperator::Cnotcontains),
    ("In", BinaryOperator::Iin),
    ("CIn", BinaryOperator::Cin),
    ("NotIn", BinaryOperator::Inotin),
    ("CNotIn", BinaryOperator::Cnotin),
    ("Is", BinaryOperator::Is),
    ("IsNot", BinaryOperator::IsNot),
];

/// Filters the input item with the condition.
fn where_process(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let item = match cx.input() {
        Some(item) => item.clone(),
        None => match cx.bound().get("InputObject") {
            Some(value) => value.clone(),
            None => return Ok(()),
        },
    };
    let filter = cx.bound().get("FilterScript").cloned();
    let property = match cx.bound().get("Property").cloned() {
        Some(value) => Some(value),
        None => match &filter {
            Some(Value::ScriptBlock(_)) | None => None,
            Some(other) => Some(other.clone()),
        },
    };
    let operator = COMPARISONS
        .iter()
        .find(|(name, _)| flag(cx, name))
        .map(|(_, op)| *op);
    let keep = match (&property, operator) {
        (Some(name), op) => {
            let name = cx.to_text(name);
            let expected = cx.bound().get("Value").cloned().unwrap_or(Value::Null);
            let ip = interp_of(cx)?;
            let actual = ip
                .try_get_member(&item, &name)
                .map_err(flow_error)?
                .unwrap_or(Value::Null);
            match op {
                Some(op) => {
                    let right = if matches!(op, BinaryOperator::Is | BinaryOperator::IsNot) {
                        let text = ip.text_of(&expected);
                        Value::Type(ip.resolve_type_text(&text)?)
                    } else {
                        expected
                    };
                    let outcome = ip.binary_op(op, actual, right).map_err(flow_error)?;
                    ip.truth(&outcome)
                }
                None => ip.truth(&actual),
            }
        }
        (None, _) => match filter {
            Some(Value::ScriptBlock(block)) => {
                let output =
                    cx.invoke_script_block(&block, None, Some(item.clone()), Vec::new())?;
                let result = crate::eval::value_of_output(output);
                cx.to_bool(&result)
            }
            _ => true,
        },
    };
    let negate = flag(cx, "Not");
    if keep != negate {
        cx.write_object(item)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- Write-*

/// Implements the Write-Output cmdlet.
fn write_output(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let objects: Vec<Value> = match cx.input() {
        Some(item) => vec![item.clone()],
        None => bound_list(cx, "InputObject"),
    };
    if flag(cx, "NoEnumerate") {
        return cx.write_object(Value::array(objects));
    }
    for object in objects {
        cx.write_object(object)?;
    }
    Ok(())
}

/// Returns the error category of the text.
fn category_of(text: &str) -> ErrorCategory {
    let lower = text.to_ascii_lowercase();
    let all = [
        ErrorCategory::NotSpecified,
        ErrorCategory::OpenError,
        ErrorCategory::CloseError,
        ErrorCategory::DeviceError,
        ErrorCategory::DeadlockDetected,
        ErrorCategory::InvalidArgument,
        ErrorCategory::InvalidData,
        ErrorCategory::InvalidOperation,
        ErrorCategory::InvalidResult,
        ErrorCategory::InvalidType,
        ErrorCategory::MetadataError,
        ErrorCategory::NotImplemented,
        ErrorCategory::NotInstalled,
        ErrorCategory::ObjectNotFound,
        ErrorCategory::OperationStopped,
        ErrorCategory::OperationTimeout,
        ErrorCategory::SyntaxError,
        ErrorCategory::ParserError,
        ErrorCategory::PermissionDenied,
        ErrorCategory::ResourceBusy,
        ErrorCategory::ResourceExists,
        ErrorCategory::ResourceUnavailable,
        ErrorCategory::ReadError,
        ErrorCategory::WriteError,
        ErrorCategory::FromStdErr,
        ErrorCategory::SecurityError,
    ];
    all.into_iter()
        .find(|c| c.name().to_ascii_lowercase() == lower)
        .unwrap_or(ErrorCategory::NotSpecified)
}

/// Implements the Write-Error cmdlet.
fn write_error_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    if let Some(record) = cx.bound().get("ErrorRecord").cloned()
        && let Some(error) = crate::errors::error_of_value(&record)
    {
        return cx.write_error(error);
    }
    let message = match cx.bound().get("Exception").cloned() {
        Some(exception) if cx.bound().get("Message").is_none() => {
            match crate::errors::error_of_value(&exception) {
                Some(error) => error.message,
                None => cx.to_text(&exception),
            }
        }
        _ => bound_text(cx, "Message").unwrap_or_default(),
    };
    let mut error = RuntimeError::new("Microsoft.PowerShell.Commands.WriteErrorException", message);
    error.error_id = bound_text(cx, "ErrorId")
        .unwrap_or_else(|| "Microsoft.PowerShell.Commands.WriteErrorException".to_owned());
    if let Some(category) = bound_text(cx, "Category") {
        error.category = category_of(&category);
    } else {
        error.category = ErrorCategory::NotSpecified;
    }
    error.target = cx.bound().get("TargetObject").cloned();
    cx.write_error(error)
}

/// Implements the Write-Warning cmdlet.
fn write_warning_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let message = bound_text(cx, "Message").unwrap_or_default();
    cx.write_warning(&message);
    Ok(())
}

/// Implements the Write-Verbose cmdlet.
fn write_verbose_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let message = bound_text(cx, "Message").unwrap_or_default();
    cx.write_verbose(&message);
    Ok(())
}

/// Implements the Write-Debug cmdlet.
fn write_debug_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let message = bound_text(cx, "Message").unwrap_or_default();
    cx.write_debug(&message);
    Ok(())
}

/// Implements the Write-Information cmdlet.
fn write_information_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let data = cx
        .bound()
        .get("MessageData")
        .cloned()
        .unwrap_or(Value::Null);
    let tags = bound_texts(cx, "Tags");
    cx.write_information(data, &tags);
    Ok(())
}

/// Implements the Write-Host cmdlet.
fn write_host_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let separator = bound_text(cx, "Separator").unwrap_or_else(|| " ".to_owned());
    let objects = match cx.input() {
        Some(item) => vec![item.clone()],
        None => bound_list(cx, "Object"),
    };
    let mut parts = Vec::new();
    for object in &objects {
        match object {
            Value::Array(array) => {
                for item in array.to_vec() {
                    parts.push(cx.to_text(&item));
                }
            }
            other => parts.push(cx.to_text(other)),
        }
    }
    let text = parts.join(&separator);
    let mut tags = vec!["PSHOST".to_owned()];
    if flag(cx, "NoNewline") {
        tags.push("NoNewLine".to_owned());
    }
    cx.write_information(Value::from(text), &tags);
    Ok(())
}

/// Implements the Write-Progress cmdlet.
fn write_progress_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let int = |cx: &dyn CmdletContext, name: &str, default: i32| -> i32 {
        cx.bound()
            .get(name)
            .and_then(crate::convert::int_of)
            .map_or(default, num_traits::AsPrimitive::<i32>::as_)
    };
    let record = ProgressRecord {
        activity_id: int(cx, "Id", 0),
        parent_activity_id: int(cx, "ParentId", -1),
        activity: bound_text(cx, "Activity").unwrap_or_default(),
        status: bound_text(cx, "Status").unwrap_or_else(|| "Processing".to_owned()),
        current_operation: bound_text(cx, "CurrentOperation"),
        percent_complete: int(cx, "PercentComplete", -1),
        seconds_remaining: int(cx, "SecondsRemaining", -1),
        completed: flag(cx, "Completed"),
    };
    cx.write_progress(record);
    Ok(())
}

// ---------------------------------------------------------------- Out-*

/// Implements the Out-Null cmdlet.
fn out_null(_cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    Ok(())
}

struct OutDefault;

impl CmdletInstance for OutDefault {
    /// Collects the input object for the Out-String cmdlet.
    fn process(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        let item = match cx.input() {
            Some(item) => vec![item.clone()],
            None => bound_list(cx, "InputObject"),
        };
        let ip = interp_of(cx)?;
        for value in item {
            ip.display_object(value);
        }
        Ok(())
    }

    /// Writes the collected objects as text.
    fn end(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        let ip = interp_of(cx)?;
        ip.flush_display();
        Ok(())
    }
}

/// Renders the items as text of the requested width.
fn out_string_finish(cx: &mut dyn CmdletContext, items: Vec<Value>) -> Result<(), RuntimeError> {
    let width = cx
        .bound()
        .get("Width")
        .and_then(crate::convert::int_of)
        .map(num_traits::AsPrimitive::<usize>::as_);
    let stream = flag(cx, "Stream");
    let no_newline = flag(cx, "NoNewline");
    let ip = interp_of(cx)?;
    let options = FormatOptions {
        width,
        ..FormatOptions::default()
    };
    let text = ip.format_with(&items, &options);
    if stream {
        let lines: Vec<Value> = text
            .trim_end_matches('\n')
            .split('\n')
            .map(Value::from)
            .collect();
        for line in lines {
            cx.write_object(line)?;
        }
        return Ok(());
    }
    let text = if no_newline {
        text.trim_end_matches('\n').to_owned()
    } else {
        text
    };
    cx.write_object(Value::from(text))
}

// ---------------------------------------------------------------- Format-*

/// Builds the column of the specification.
fn column_from_spec(cx: &mut dyn CmdletContext, spec: &Value) -> Column {
    match spec {
        Value::Hashtable(table) => {
            let text = |cx: &mut dyn CmdletContext, key: &str| -> Option<String> {
                ["", "n"]
                    .iter()
                    .find_map(|_| table.get_str(key))
                    .map(|v| cx.to_text(&v))
            };
            let header = table
                .get_str("Name")
                .or_else(|| table.get_str("Label"))
                .or_else(|| table.get_str("N"))
                .or_else(|| table.get_str("L"))
                .map(|v| cx.to_text(&v))
                .unwrap_or_default();
            let expression = table.get_str("Expression").or_else(|| table.get_str("E"));
            let (property, expression) = match expression {
                Some(Value::ScriptBlock(block)) => (None, Some(Value::ScriptBlock(block))),
                Some(other) => (Some(cx.to_text(&other)), None),
                None => (Some(header.clone()), None),
            };
            let width = table
                .get_str("Width")
                .and_then(|v| crate::convert::int_of(&v))
                .map(num_traits::AsPrimitive::<usize>::as_);
            let right = text(cx, "Alignment").map(|a| a.eq_ignore_ascii_case("right"));
            Column {
                header,
                property,
                expression,
                format: text(cx, "FormatString"),
                width,
                right,
            }
        }
        Value::ScriptBlock(block) => Column {
            header: crate::convert::script_block_text(block).trim().to_owned(),
            property: None,
            expression: Some(spec.clone()),
            format: None,
            width: None,
            right: None,
        },
        other => column(&cx.to_text(other)),
    }
}

/// Returns the format options of the view kind.
fn format_options(cx: &mut dyn CmdletContext, kind: ViewKind) -> FormatOptions {
    let specs = bound_list(cx, "Property");
    let mut columns = Vec::new();
    for spec in &specs {
        columns.push(column_from_spec(cx, spec));
    }
    let group_by = cx
        .bound()
        .get("GroupBy")
        .cloned()
        .map(|spec| column_from_spec(cx, &spec));
    FormatOptions {
        kind,
        columns,
        hide_headers: flag(cx, "HideTableHeaders"),
        group_by,
        width: None,
        wrap: flag(cx, "Wrap"),
        wide_columns: cx
            .bound()
            .get("Column")
            .and_then(crate::convert::int_of)
            .map(num_traits::AsPrimitive::<usize>::as_),
    }
}

/// Formats the items in the view kind and writes the result.
fn format_finish_with(
    cx: &mut dyn CmdletContext,
    items: Vec<Value>,
    kind: ViewKind,
) -> Result<(), RuntimeError> {
    let options = format_options(cx, kind);
    let ip = interp_of(cx)?;
    let text = ip.format_with(&items, &options);
    cx.write_object(format_text_value(text))
}

/// Finishes the Format-Table cmdlet.
fn format_table_finish(cx: &mut dyn CmdletContext, items: Vec<Value>) -> Result<(), RuntimeError> {
    format_finish_with(cx, items, ViewKind::Table)
}

/// Finishes the Format-List cmdlet.
fn format_list_finish(cx: &mut dyn CmdletContext, items: Vec<Value>) -> Result<(), RuntimeError> {
    format_finish_with(cx, items, ViewKind::List)
}

/// Finishes the Format-Wide cmdlet.
fn format_wide_finish(cx: &mut dyn CmdletContext, items: Vec<Value>) -> Result<(), RuntimeError> {
    format_finish_with(cx, items, ViewKind::Wide)
}

// ---------------------------------------------------------------- Invoke-*

/// Implements the Invoke-Expression cmdlet.
fn invoke_expression(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let text = match cx.input() {
        Some(item) => cx.to_text(&item.clone()),
        None => bound_text(cx, "Command").unwrap_or_default(),
    };
    let output = cx.session().invoke_text(&text)?;
    for value in output {
        cx.write_object(value)?;
    }
    Ok(())
}

/// Implements the Invoke-Command cmdlet.
fn invoke_command(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    if cx.is_bound("ComputerName") || cx.is_bound("Session") || cx.is_bound("HostName") {
        return Err(RuntimeError::new(
            "System.Management.Automation.RuntimeException",
            "Remote execution is not supported by Danaco Nurt.",
        )
        .with_id("RemotingUnsupported")
        .with_nurt_code(crate::error::E_PSRP_UNSUPPORTED));
    }
    let Some(Value::ScriptBlock(block)) = cx.bound().get("ScriptBlock").cloned() else {
        return Err(RuntimeError::runtime(
            "Invoke-Command needs a script block.",
        ));
    };
    let args = bound_list(cx, "ArgumentList");
    let no_new_scope = flag(cx, "NoNewScope");
    let input = cx.input().cloned();
    let ip = interp_of(cx)?;
    let mut sink = Collect::default();
    ip.run_block_simple(&block, input, None, args, !no_new_scope, &mut sink)
        .map_err(flow_error)?;
    for value in sink.0 {
        cx.write_object(value)?;
    }
    Ok(())
}

/// Implements the Set-StrictMode cmdlet.
fn set_strict_mode(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let version = if flag(cx, "Off") {
        0
    } else {
        match bound_text(cx, "Version") {
            Some(text) => {
                let lower = text.to_ascii_lowercase();
                if lower == "latest" {
                    3
                } else {
                    match lower.split('.').next().and_then(|n| n.parse::<u32>().ok()) {
                        Some(n) if (1..=3).contains(&n) => n,
                        _ => {
                            return Err(RuntimeError::argument(format!(
                                "The value \"{text}\" is not a valid version for strict mode."
                            ))
                            .with_id("InvalidStrictModeVersion"));
                        }
                    }
                }
            }
            None => 1,
        }
    };
    let ip = interp_of(cx)?;
    if let Some(scope) = ip.scopes.last() {
        scope.data.write().strict = Some(version);
    }
    Ok(())
}

// ---------------------------------------------------------------- variables

/// Returns the variable options of the parameters.
fn options_of(cx: &mut dyn CmdletContext) -> VariableOptions {
    let mut options = VariableOptions::default();
    for name in bound_texts(cx, "Option") {
        for part in name.split(',') {
            match part.trim().to_ascii_lowercase().as_str() {
                "readonly" => options.read_only = true,
                "constant" => options.constant = true,
                "private" => options.private = true,
                "allscope" => options.all_scope = true,
                _ => {}
            }
        }
    }
    options.scope = bound_text(cx, "Scope");
    options.description = bound_text(cx, "Description");
    options.force = flag(cx, "Force");
    options
}

/// Builds the object of the variable.
fn variable_object(info: &crate::cmdlet::VariableInfo) -> Value {
    let object = PsObject::custom();
    object.insert_type_name("System.Management.Automation.PSVariable");
    object.set_note("Name", Value::from(info.name.as_str()));
    object.set_note("Value", info.value.clone());
    object.set_note(
        "Description",
        Value::from(info.options.description.clone().unwrap_or_default()),
    );
    let mut options = Vec::new();
    if info.options.read_only {
        options.push("ReadOnly");
    }
    if info.options.constant {
        options.push("Constant");
    }
    if info.options.private {
        options.push("Private");
    }
    if info.options.all_scope {
        options.push("AllScope");
    }
    object.set_note(
        "Options",
        Value::from(if options.is_empty() {
            "None".to_owned()
        } else {
            options.join(", ")
        }),
    );
    object.set_note("Visibility", Value::from("Public"));
    Value::Object(Arc::new(object))
}

/// Implements the Get-Variable cmdlet.
fn get_variable(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let scope = bound_text(cx, "Scope");
    let value_only = flag(cx, "ValueOnly");
    let all = cx.session().variables(scope.as_deref());
    let mut selected = Vec::new();
    for info in all {
        let wanted = names.is_empty()
            || names
                .iter()
                .any(|pattern| crate::operators::wildcard_match(pattern, &info.name, true));
        if wanted {
            selected.push(info);
        }
    }
    for name in &names {
        if !name.contains('*') && !name.contains('?') {
            let found = selected.iter().any(|v| v.name.eq_ignore_ascii_case(name));
            if !found {
                let known = cx.session().get_variable(name);
                match known {
                    Some(value) => selected.push(crate::cmdlet::VariableInfo {
                        name: name.clone(),
                        value,
                        options: VariableOptions::default(),
                    }),
                    None => {
                        let mut error = RuntimeError::new(
                            "System.Management.Automation.ItemNotFoundException",
                            format!("Cannot find a variable with the name '{name}'."),
                        )
                        .with_id("VariableNotFound")
                        .with_category(ErrorCategory::ObjectNotFound);
                        error.target = Some(Value::from(name.as_str()));
                        cx.write_error(error)?;
                    }
                }
            }
        }
    }
    selected.sort_by_key(|v| crate::value::fold_case(&v.name));
    for info in selected {
        if value_only {
            cx.write_object(info.value)?;
        } else {
            cx.write_object(variable_object(&info))?;
        }
    }
    Ok(())
}

/// Implements the Set-Variable cmdlet.
fn set_variable_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let value = cx.bound().get("Value").cloned().unwrap_or(Value::Null);
    let options = options_of(cx);
    let pass_through = flag(cx, "PassThru");
    for name in names {
        cx.session().set_variable(&name, value.clone(), &options)?;
        if pass_through {
            let info = crate::cmdlet::VariableInfo {
                name: name.clone(),
                value: value.clone(),
                options: options.clone(),
            };
            cx.write_object(variable_object(&info))?;
        }
    }
    Ok(())
}

/// Implements the New-Variable cmdlet.
fn new_variable_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let options = options_of(cx);
    for name in &names {
        let exists = cx
            .session()
            .variables(options.scope.as_deref())
            .iter()
            .any(|v| v.name.eq_ignore_ascii_case(name));
        if exists && !options.force {
            let error = RuntimeError::new(
                "System.Management.Automation.SessionStateException",
                format!("A variable with name '{name}' already exists."),
            )
            .with_id("VariableAlreadyExists")
            .with_category(ErrorCategory::ResourceExists);
            cx.write_error(error)?;
            continue;
        }
    }
    set_variable_cmd(cx)
}

/// Implements the Remove-Variable cmdlet.
fn remove_variable_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let scope = bound_text(cx, "Scope");
    for pattern in names {
        let matching: Vec<String> = cx
            .session()
            .variables(scope.as_deref())
            .into_iter()
            .map(|v| v.name)
            .filter(|n| crate::operators::wildcard_match(&pattern, n, true))
            .collect();
        for name in matching {
            cx.session().remove_variable(&name, scope.as_deref())?;
        }
    }
    Ok(())
}

/// Implements the Clear-Variable cmdlet.
fn clear_variable_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let options = VariableOptions {
        force: flag(cx, "Force"),
        scope: bound_text(cx, "Scope"),
        ..VariableOptions::default()
    };
    for pattern in names {
        let matching: Vec<String> = cx
            .session()
            .variables(options.scope.as_deref())
            .into_iter()
            .map(|v| v.name)
            .filter(|n| crate::operators::wildcard_match(&pattern, n, true))
            .collect();
        for name in matching {
            cx.session().set_variable(&name, Value::Null, &options)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- aliases

/// Builds the object of the alias.
fn alias_object(name: &str, definition: &str) -> Value {
    let object = PsObject::custom();
    object.insert_type_name("System.Management.Automation.AliasInfo");
    object.set_note("CommandType", Value::from("Alias"));
    object.set_note("Name", Value::from(name));
    object.set_note("Definition", Value::from(definition));
    object.set_note("Options", Value::from("None"));
    object.set_member(crate::psobject::PsMember::MemberSet {
        name: "PSStandardMembers".to_owned(),
        members: vec![crate::psobject::PsMember::PropertySet {
            name: "DefaultDisplayPropertySet".to_owned(),
            properties: vec![
                "CommandType".to_owned(),
                "Name".to_owned(),
                "Version".to_owned(),
                "Source".to_owned(),
            ],
        }],
    });
    object.set_note("Version", Value::from(""));
    object.set_note("Source", Value::from(""));
    Value::Object(Arc::new(object))
}

/// Implements the Get-Alias cmdlet.
fn get_alias(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let mut all = cx.session().aliases();
    all.sort_by_key(|(name, _)| crate::value::fold_case(name));
    for pattern in &names {
        let mut found = false;
        for (name, target) in &all {
            if crate::operators::wildcard_match(pattern, name, true) {
                found = true;
                cx.write_object(alias_object(name, target))?;
            }
        }
        if !found && !pattern.contains('*') && !pattern.contains('?') {
            let mut error = RuntimeError::new(
                "System.Management.Automation.ItemNotFoundException",
                format!("This command cannot find a matching alias because an alias with the name '{pattern}' does not exist."),
            )
            .with_id("ItemNotFoundException,Microsoft.PowerShell.Commands.GetAliasCommand")
            .with_category(ErrorCategory::ObjectNotFound);
            error.target = Some(Value::from(pattern.as_str()));
            cx.write_error(error)?;
        }
    }
    if names.is_empty() {
        for (name, target) in &all {
            cx.write_object(alias_object(name, target))?;
        }
    }
    Ok(())
}

/// Implements the Set-Alias cmdlet.
fn set_alias(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name").unwrap_or_default();
    let target = bound_text(cx, "Value").unwrap_or_default();
    let options = options_of(cx);
    cx.session().set_alias(&name, &target, &options)?;
    if flag(cx, "PassThru") {
        cx.write_object(alias_object(&name, &target))?;
    }
    Ok(())
}

/// Implements the New-Alias cmdlet.
fn new_alias(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name").unwrap_or_default();
    if cx.session().get_alias(&name).is_some() && !flag(cx, "Force") {
        let error = RuntimeError::new(
            "System.Management.Automation.SessionStateException",
            format!(
                "The alias is not allowed, because an alias with the name '{name}' already exists."
            ),
        )
        .with_id("AliasAlreadyExists")
        .with_category(ErrorCategory::ResourceExists);
        return cx.write_error(error);
    }
    set_alias(cx)
}

// ---------------------------------------------------------------- commands

/// Builds the object of the command.
fn command_object(summary: &crate::cmdlet::CommandSummary) -> Value {
    let object = PsObject::custom();
    let (type_name, kind_text) = match summary.kind {
        CommandKind::Alias => ("System.Management.Automation.AliasInfo", "Alias"),
        CommandKind::Cmdlet => ("System.Management.Automation.CmdletInfo", "Cmdlet"),
        CommandKind::Function => ("System.Management.Automation.FunctionInfo", "Function"),
        CommandKind::Filter => ("System.Management.Automation.FilterInfo", "Filter"),
        CommandKind::ExternalScript => (
            "System.Management.Automation.ExternalScriptInfo",
            "ExternalScript",
        ),
        CommandKind::Application => (
            "System.Management.Automation.ApplicationInfo",
            "Application",
        ),
    };
    object.insert_type_name(type_name);
    object.set_note("CommandType", Value::from(kind_text));
    object.set_note("Name", Value::from(summary.name.as_str()));
    object.set_note("Version", Value::from(""));
    object.set_note("Source", Value::from(summary.module.as_str()));
    object.set_note("Definition", Value::from(summary.definition.as_str()));
    object.set_note("ModuleName", Value::from(summary.module.as_str()));
    match &summary.path {
        Some(path) => {
            object.set_note("Path", Value::from(path.to_string_lossy().into_owned()));
            object.set_note("Source", Value::from(path.to_string_lossy().into_owned()));
        }
        None => object.set_note("Path", Value::Null),
    }
    object.set_member(crate::psobject::PsMember::MemberSet {
        name: "PSStandardMembers".to_owned(),
        members: vec![crate::psobject::PsMember::PropertySet {
            name: "DefaultDisplayPropertySet".to_owned(),
            properties: vec![
                "CommandType".to_owned(),
                "Name".to_owned(),
                "Version".to_owned(),
                "Source".to_owned(),
            ],
        }],
    });
    Value::Object(Arc::new(object))
}

mod location_and_help_cmdlets;
pub use self::location_and_help_cmdlets::*;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
