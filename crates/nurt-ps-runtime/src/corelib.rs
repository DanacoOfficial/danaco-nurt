// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::core
// Responsibility:   Cmdlets of the language core: pipeline, streams, variables, locations.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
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
    fn info(&self) -> &CmdletInfo {
        &self.info
    }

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
    fn begin(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        match self.begin {
            Some(handler) => handler(cx),
            None => Ok(()),
        }
    }

    fn process(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        match self.process {
            Some(handler) => handler(cx),
            None => Ok(()),
        }
    }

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

fn add(
    registry: &mut CommandRegistry,
    platform: Platform,
    info: CmdletInfo,
    make: fn() -> Box<dyn CmdletInstance>,
) {
    registry.register(Arc::new(FnCmdlet { info, make }), platform);
}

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

fn p(name: &'static str, type_name: &'static str) -> ParameterSpec {
    ParameterSpec::new(name, type_name)
}

fn sw(name: &'static str) -> ParameterSpec {
    ParameterSpec::switch(name)
}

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
    fn begin(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        self.blocks = bound_list(cx, "Process");
        if cx.is_bound("Parallel") {
            return Ok(());
        }
        let (begin, _, _) = self.split(cx);
        let args = bound_list(cx, "ArgumentList");
        run_blocks(cx, &begin, None, &args)
    }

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

fn write_warning_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let message = bound_text(cx, "Message").unwrap_or_default();
    cx.write_warning(&message);
    Ok(())
}

fn write_verbose_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let message = bound_text(cx, "Message").unwrap_or_default();
    cx.write_verbose(&message);
    Ok(())
}

fn write_debug_cmd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let message = bound_text(cx, "Message").unwrap_or_default();
    cx.write_debug(&message);
    Ok(())
}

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

fn out_null(_cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    Ok(())
}

struct OutDefault;

impl CmdletInstance for OutDefault {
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

    fn end(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        let ip = interp_of(cx)?;
        ip.flush_display();
        Ok(())
    }
}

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

fn format_table_finish(cx: &mut dyn CmdletContext, items: Vec<Value>) -> Result<(), RuntimeError> {
    format_finish_with(cx, items, ViewKind::Table)
}

fn format_list_finish(cx: &mut dyn CmdletContext, items: Vec<Value>) -> Result<(), RuntimeError> {
    format_finish_with(cx, items, ViewKind::List)
}

fn format_wide_finish(cx: &mut dyn CmdletContext, items: Vec<Value>) -> Result<(), RuntimeError> {
    format_finish_with(cx, items, ViewKind::Wide)
}

// ---------------------------------------------------------------- Invoke-*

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

fn get_command(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let module = bound_text(cx, "Module");
    let mut kinds = Vec::new();
    for text in bound_texts(cx, "CommandType") {
        for part in text.split(',') {
            match part.trim().to_ascii_lowercase().as_str() {
                "alias" => kinds.push(CommandKind::Alias),
                "cmdlet" => kinds.push(CommandKind::Cmdlet),
                "function" => {
                    kinds.push(CommandKind::Function);
                    kinds.push(CommandKind::Filter);
                }
                "filter" => kinds.push(CommandKind::Filter),
                "externalscript" => kinds.push(CommandKind::ExternalScript),
                "application" => kinds.push(CommandKind::Application),
                "all" => {}
                _ => {}
            }
        }
    }
    let patterns = if names.is_empty() {
        vec!["*".to_owned()]
    } else {
        names.clone()
    };
    let mut found_any = false;
    for pattern in &patterns {
        let mut results = cx.session().find_commands(pattern, &kinds);
        if let Some(module) = &module {
            results.retain(|r| crate::operators::wildcard_match(module, &r.module, true));
        }
        if results.is_empty()
            && !pattern.contains('*')
            && !pattern.contains('?')
            && module.is_none()
        {
            let mut error = RuntimeError::new(
                "System.Management.Automation.CommandNotFoundException",
                format!("The term '{pattern}' is not recognized as a name of a cmdlet, function, script file, or executable program.\nCheck the spelling of the name, or if a path was included, verify that the path is correct and try again."),
            )
            .with_id("CommandNotFoundException")
            .with_category(ErrorCategory::ObjectNotFound);
            error.target = Some(Value::from(pattern.as_str()));
            cx.write_error(error)?;
            continue;
        }
        results.sort_by(|a, b| {
            crate::value::fold_case(&a.name).cmp(&crate::value::fold_case(&b.name))
        });
        for summary in results {
            found_any = true;
            cx.write_object(command_object(&summary))?;
        }
    }
    let _ = found_any;
    Ok(())
}

fn get_help(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name").unwrap_or_default();
    let found = cx.session().find_commands(&name, &[]);
    let Some(summary) = found.into_iter().next() else {
        let error = RuntimeError::new(
            "System.Management.Automation.Help.HelpNotFoundException",
            format!("Get-Help could not find {name} in a help file in this session."),
        )
        .with_id("HelpNotFound")
        .with_category(ErrorCategory::ObjectNotFound);
        return cx.write_error(error);
    };
    let object = PsObject::custom();
    object.insert_type_name("HelpInfo");
    object.set_note("Name", Value::from(summary.name.as_str()));
    object.set_note("Category", Value::from(format!("{:?}", summary.kind)));
    object.set_note("Synopsis", Value::from(summary.definition.as_str()));
    object.set_note("ModuleName", Value::from(summary.module.as_str()));
    cx.write_object(Value::Object(Arc::new(object)))
}

// ---------------------------------------------------------------- locations and drives

fn location_object(location: &PsLocation) -> Value {
    let object = PsObject::wrap(
        Value::from(location_text(location)),
        vec![
            "System.Management.Automation.PathInfo".to_owned(),
            "System.Object".to_owned(),
        ],
    );
    object.set_note("Path", Value::from(location_text(location)));
    object.set_note("Drive", Value::from(location.drive.as_str()));
    object.set_note(
        "Provider",
        Value::from(format!("Microsoft.PowerShell.Core\\{}", location.provider)),
    );
    object.set_note("ProviderPath", Value::from(location.path.as_str()));
    Value::Object(Arc::new(object))
}

fn location_text(location: &PsLocation) -> String {
    if location.provider == "FileSystem" {
        location.path.clone()
    } else {
        format!("{}:{}", location.drive, location.path)
    }
}

fn get_location(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    if flag(cx, "Stack") {
        let stack_name = bound_text(cx, "StackName");
        let items: Vec<PsLocation> = cx.session().location_stack(stack_name.as_deref()).clone();
        for location in items.iter().rev() {
            cx.write_object(location_object(location))?;
        }
        return Ok(());
    }
    let location = cx.session().location();
    cx.write_object(location_object(&location))
}

fn resolve_location(cx: &mut dyn CmdletContext, text: &str) -> Result<PsLocation, RuntimeError> {
    let path = CallContext::resolve_path(cx, text);
    let metadata = std::fs::metadata(&path);
    match metadata {
        Ok(meta) if meta.is_dir() => {
            let drive = cx.session().location().drive.clone();
            Ok(PsLocation {
                drive,
                provider: "FileSystem".to_owned(),
                path: path.to_string_lossy().into_owned(),
            })
        }
        Ok(_) => Err(RuntimeError::new(
            "System.Management.Automation.ItemNotFoundException",
            format!(
                "Cannot find path '{}' because it is not a directory.",
                path.display()
            ),
        )
        .with_id("PathNotFound")
        .with_category(ErrorCategory::ObjectNotFound)),
        Err(_) => {
            let mut error = RuntimeError::new(
                "System.Management.Automation.ItemNotFoundException",
                format!(
                    "Cannot find path '{}' because it does not exist.",
                    path.display()
                ),
            )
            .with_id("PathNotFound")
            .with_category(ErrorCategory::ObjectNotFound);
            error.target = Some(Value::from(path.to_string_lossy().into_owned()));
            Err(error)
        }
    }
}

fn set_location(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let text = match bound_text(cx, "Path").or_else(|| bound_text(cx, "LiteralPath")) {
        Some(text) => text,
        None => cx
            .get_variable("HOME")
            .map(|v| cx.to_text(&v))
            .unwrap_or_default(),
    };
    let previous = cx.session().location();
    let target = if text == "-" {
        let stored = cx.session().location_stack(Some("-")).last().cloned();
        match stored {
            Some(location) => location,
            None => return Err(RuntimeError::runtime("There is no previous location.")),
        }
    } else {
        match resolve_location(cx, &text) {
            Ok(location) => location,
            Err(error) => return cx.write_error(error),
        }
    };
    {
        let stack = cx.session().location_stack(Some("-"));
        stack.clear();
        stack.push(previous);
    }
    cx.session().set_location(target.clone());
    if flag(cx, "PassThru") {
        cx.write_object(location_object(&target))?;
    }
    Ok(())
}

fn push_location(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let stack_name = bound_text(cx, "StackName");
    let current = cx.session().location();
    if let Some(text) = bound_text(cx, "Path").or_else(|| bound_text(cx, "LiteralPath")) {
        let target = match resolve_location(cx, &text) {
            Ok(location) => location,
            Err(error) => return cx.write_error(error),
        };
        cx.session()
            .location_stack(stack_name.as_deref())
            .push(current);
        cx.session().set_location(target.clone());
        if flag(cx, "PassThru") {
            cx.write_object(location_object(&target))?;
        }
        return Ok(());
    }
    cx.session()
        .location_stack(stack_name.as_deref())
        .push(current);
    Ok(())
}

fn pop_location(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let stack_name = bound_text(cx, "StackName");
    let popped = cx.session().location_stack(stack_name.as_deref()).pop();
    match popped {
        Some(location) => {
            cx.session().set_location(location.clone());
            if flag(cx, "PassThru") {
                cx.write_object(location_object(&location))?;
            }
            Ok(())
        }
        None => {
            let error = RuntimeError::new(
                "System.InvalidOperationException",
                "Cannot find a provider with the name '' or the stack is empty.",
            )
            .with_id("StackEmpty")
            .with_category(ErrorCategory::InvalidOperation);
            cx.write_error(error)
        }
    }
}

fn drive_object(drive: &DriveInfo) -> Value {
    let object = PsObject::custom();
    object.insert_type_name("System.Management.Automation.PSDriveInfo");
    object.set_note("Name", Value::from(drive.name.as_str()));
    object.set_note("Used", Value::Null);
    object.set_note("Free", Value::Null);
    object.set_note(
        "Provider",
        Value::from(format!("Microsoft.PowerShell.Core\\{}", drive.provider)),
    );
    object.set_note("Root", Value::from(drive.root.as_str()));
    object.set_note("Description", Value::from(drive.description.as_str()));
    object.set_note("CurrentLocation", Value::from(""));
    Value::Object(Arc::new(object))
}

fn get_psdrive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = bound_texts(cx, "Name");
    let providers = bound_texts(cx, "PSProvider");
    for drive in cx.session().drives() {
        let by_name = names.is_empty()
            || names
                .iter()
                .any(|n| crate::operators::wildcard_match(n, &drive.name, true));
        let by_provider = providers.is_empty()
            || providers
                .iter()
                .any(|n| crate::operators::wildcard_match(n, &drive.provider, true));
        if by_name && by_provider {
            cx.write_object(drive_object(&drive))?;
        }
    }
    Ok(())
}

fn new_psdrive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name").unwrap_or_default();
    let provider = bound_text(cx, "PSProvider").unwrap_or_else(|| "FileSystem".to_owned());
    let root = bound_text(cx, "Root").unwrap_or_default();
    let description = bound_text(cx, "Description").unwrap_or_default();
    let drive = DriveInfo {
        name,
        provider,
        root,
        description,
    };
    cx.session().add_drive(drive.clone())?;
    cx.write_object(drive_object(&drive))
}

fn remove_psdrive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    for name in bound_texts(cx, "Name") {
        if !cx.session().remove_drive(&name) {
            let error = RuntimeError::new(
                "System.Management.Automation.DriveNotFoundException",
                format!("Cannot find drive. A drive with the name '{name}' does not exist."),
            )
            .with_id("DriveNotFound")
            .with_category(ErrorCategory::ObjectNotFound);
            cx.write_error(error)?;
        }
    }
    Ok(())
}

/// Silences the unused warning of the host stream import used by tests.
#[allow(
    dead_code,
    reason = "the function keeps the stream import that the tests use"
)]
fn output_stream() -> HostStream {
    HostStream::Output
}

/// A hashtable literal helper used by the other cmdlet files.
pub(crate) fn table_of(pairs: Vec<(&str, Value)>) -> Value {
    let table = PsHashtable::new(true);
    for (key, value) in pairs {
        table.insert(Value::from(key), value);
    }
    Value::Hashtable(table)
}

/// Registers the cmdlets of the language core.
pub fn register_core(registry: &mut CommandRegistry, platform: Platform) {
    const CORE: &str = "Microsoft.PowerShell.Core";
    const UTILITY: &str = "Microsoft.PowerShell.Utility";
    const MANAGEMENT: &str = "Microsoft.PowerShell.Management";

    let mut foreach = info(
        "ForEach-Object",
        CORE,
        &["foreach", "%"],
        vec![
            p("Process", "object[]")
                .position(0)
                .sets(&["ScriptBlockSet"]),
            p("InputObject", "object").from_pipeline(),
            p("Begin", "object[]"),
            p("End", "object[]"),
            p("RemainingScripts", "object[]").remaining(),
            p("MemberName", "string")
                .position(0)
                .sets(&["PropertyAndMethodSet"]),
            p("ArgumentList", "object[]").aliases(&["Args"]),
            p("Parallel", "scriptblock").sets(&["ParallelParameterSet"]),
            p("ThrottleLimit", "int").sets(&["ParallelParameterSet"]),
            p("TimeoutSeconds", "int").sets(&["ParallelParameterSet"]),
            sw("AsJob").sets(&["ParallelParameterSet"]),
            sw("UseNewRunspace").sets(&["ParallelParameterSet"]),
        ],
        "Performs an operation on each item in a collection of input objects.",
    );
    foreach.default_parameter_set = Some("ScriptBlockSet");
    add(registry, platform, foreach, || {
        Box::new(ForEachObject {
            blocks: Vec::new(),
            parallel_items: Vec::new(),
        })
    });

    let mut where_params = vec![
        p("FilterScript", "object")
            .position(0)
            .sets(&["ScriptBlockSet"]),
        p("InputObject", "object").from_pipeline(),
        p("Property", "string").sets(&["EqualSet"]),
        p("Value", "object").position(1),
        sw("Not"),
    ];
    for (name, _) in COMPARISONS {
        where_params.push(sw(name));
    }
    let mut where_info = info(
        "Where-Object",
        CORE,
        &["where", "?"],
        where_params,
        "Selects objects from a collection based on their property values.",
    );
    where_info.default_parameter_set = Some("ScriptBlockSet");
    add(registry, platform, where_info, || {
        only_process(where_process)
    });

    add(
        registry,
        platform,
        info(
            "Write-Output",
            UTILITY,
            &["echo", "write"],
            vec![
                p("InputObject", "object[]")
                    .position(0)
                    .from_pipeline()
                    .remaining(),
                sw("NoEnumerate"),
            ],
            "Sends the specified objects to the next command in the pipeline.",
        ),
        || only_process(write_output),
    );
    add(
        registry,
        platform,
        info(
            "Write-Error",
            UTILITY,
            &[],
            vec![
                p("Message", "string").position(0).aliases(&["Msg"]),
                p("Exception", "object"),
                p("ErrorRecord", "object"),
                p("Category", "string"),
                p("ErrorId", "string"),
                p("TargetObject", "object"),
                p("RecommendedAction", "string"),
                p("CategoryActivity", "string"),
                p("CategoryReason", "string"),
                p("CategoryTargetName", "string"),
                p("CategoryTargetType", "string"),
            ],
            "Writes an object to the error stream.",
        ),
        || only_process(write_error_cmd),
    );
    for (name, handler, synopsis) in [
        (
            "Write-Warning",
            write_warning_cmd as Handler,
            "Writes a warning message.",
        ),
        (
            "Write-Verbose",
            write_verbose_cmd as Handler,
            "Writes text to the verbose message stream.",
        ),
        (
            "Write-Debug",
            write_debug_cmd as Handler,
            "Writes a debug message to the console.",
        ),
    ] {
        let declared = info(
            name,
            UTILITY,
            &[],
            vec![
                p("Message", "string")
                    .position(0)
                    .mandatory()
                    .from_pipeline()
                    .aliases(&["Msg"]),
            ],
            synopsis,
        );
        let make: fn() -> Box<dyn CmdletInstance> = match name {
            "Write-Warning" => || only_process(write_warning_cmd),
            "Write-Verbose" => || only_process(write_verbose_cmd),
            _ => || only_process(write_debug_cmd),
        };
        let _ = handler;
        add(registry, platform, declared, make);
    }
    add(
        registry,
        platform,
        info(
            "Write-Information",
            UTILITY,
            &[],
            vec![
                p("MessageData", "object")
                    .position(0)
                    .mandatory()
                    .aliases(&["Msg"]),
                p("Tags", "string[]").position(1),
            ],
            "Specifies how PowerShell handles information stream data for a command.",
        ),
        || only_process(write_information_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Write-Host",
            UTILITY,
            &[],
            vec![
                p("Object", "object")
                    .position(0)
                    .from_pipeline()
                    .remaining(),
                sw("NoNewline"),
                p("Separator", "object"),
                p("ForegroundColor", "string"),
                p("BackgroundColor", "string"),
            ],
            "Writes customized output to a host.",
        ),
        || only_process(write_host_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Write-Progress",
            UTILITY,
            &[],
            vec![
                p("Activity", "string").position(0).mandatory(),
                p("Status", "string").position(1),
                p("Id", "int").position(2),
                p("PercentComplete", "int"),
                p("SecondsRemaining", "int"),
                p("CurrentOperation", "string"),
                p("ParentId", "int"),
                sw("Completed"),
                p("SourceId", "int"),
            ],
            "Displays a progress bar within a PowerShell command window.",
        ),
        || only_process(write_progress_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Out-Null",
            CORE,
            &[],
            vec![p("InputObject", "object").from_pipeline()],
            "Hides the output instead of sending it down the pipeline or displaying it.",
        ),
        || only_process(out_null),
    );
    for name in ["Out-Default", "Out-Host"] {
        let declared = info(
            if name == "Out-Default" {
                "Out-Default"
            } else {
                "Out-Host"
            },
            CORE,
            &[],
            vec![
                p("InputObject", "object").from_pipeline(),
                sw("Paging"),
                sw("Transcript"),
            ],
            "Sends the output to the host.",
        );
        add(registry, platform, declared, || Box::new(OutDefault));
    }
    add(
        registry,
        platform,
        info(
            "Out-String",
            UTILITY,
            &[],
            vec![
                p("InputObject", "object").from_pipeline(),
                sw("Stream"),
                p("Width", "int"),
                sw("NoNewline"),
            ],
            "Outputs input objects as a string.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: out_string_finish,
            })
        },
    );
    let format_params = || {
        vec![
            p("Property", "object[]").position(0),
            p("InputObject", "object").from_pipeline(),
            sw("AutoSize"),
            sw("HideTableHeaders"),
            sw("Wrap"),
            p("GroupBy", "object"),
            p("View", "string"),
            sw("Force"),
            p("ShowError", "switch"),
            p("DisplayError", "switch"),
            p("Column", "int"),
            p("Depth", "int"),
            p("Expand", "string"),
        ]
    };
    add(
        registry,
        platform,
        info(
            "Format-Table",
            UTILITY,
            &["ft"],
            format_params(),
            "Formats the output as a table.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: format_table_finish,
            })
        },
    );
    add(
        registry,
        platform,
        info(
            "Format-List",
            UTILITY,
            &["fl"],
            format_params(),
            "Formats the output as a list of properties.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: format_list_finish,
            })
        },
    );
    add(
        registry,
        platform,
        info(
            "Format-Wide",
            UTILITY,
            &["fw"],
            format_params(),
            "Formats objects as a wide table.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: format_wide_finish,
            })
        },
    );
    add(
        registry,
        platform,
        info(
            "Format-Custom",
            UTILITY,
            &["fc"],
            format_params(),
            "Uses a customized view to format the output.",
        ),
        || {
            Box::new(Collector {
                items: Vec::new(),
                finish: format_list_finish,
            })
        },
    );
    add(
        registry,
        platform,
        info(
            "Invoke-Expression",
            UTILITY,
            &["iex"],
            vec![
                p("Command", "string")
                    .position(0)
                    .mandatory()
                    .from_pipeline(),
            ],
            "Runs commands or expressions on the local computer.",
        ),
        || only_process(invoke_expression),
    );
    add(
        registry,
        platform,
        info(
            "Invoke-Command",
            CORE,
            &["icm"],
            vec![
                p("ScriptBlock", "scriptblock").position(0).mandatory(),
                p("ArgumentList", "object[]").aliases(&["Args"]),
                p("InputObject", "object").from_pipeline(),
                sw("NoNewScope"),
                p("ComputerName", "string[]"),
                p("Session", "object[]"),
                p("HostName", "string[]"),
            ],
            "Runs commands on local and remote computers.",
        ),
        || only_process(invoke_command),
    );
    add(
        registry,
        platform,
        info(
            "Set-StrictMode",
            CORE,
            &[],
            vec![
                p("Version", "string").mandatory().sets(&["Version"]),
                sw("Off").mandatory().sets(&["Off"]),
            ],
            "Establishes and enforces coding rules in expressions, scripts, and script blocks.",
        ),
        || only_process(set_strict_mode),
    );
    let variable_name = |mandatory: bool| {
        let spec = p("Name", "string[]")
            .position(0)
            .from_pipeline_by_name_flag();
        if mandatory { spec.mandatory() } else { spec }
    };
    add(
        registry,
        platform,
        info(
            "Get-Variable",
            UTILITY,
            &["gv"],
            vec![
                p("Name", "string[]").position(0),
                sw("ValueOnly"),
                p("Include", "string[]"),
                p("Exclude", "string[]"),
                p("Scope", "string"),
            ],
            "Gets the variables in the current console.",
        ),
        || only_process(get_variable),
    );
    let setter_params = || {
        vec![
            p("Name", "string[]")
                .position(0)
                .mandatory()
                .from_property(),
            p("Value", "object").position(1).from_pipeline(),
            p("Option", "string[]"),
            p("Description", "string"),
            p("Scope", "string"),
            sw("PassThru"),
            sw("Force"),
            p("Visibility", "string"),
        ]
    };
    add(
        registry,
        platform,
        info(
            "Set-Variable",
            UTILITY,
            &["set", "sv"],
            setter_params(),
            "Sets the value of a variable.",
        ),
        || only_process(set_variable_cmd),
    );
    add(
        registry,
        platform,
        info(
            "New-Variable",
            UTILITY,
            &["nv"],
            setter_params(),
            "Creates a new variable.",
        ),
        || only_process(new_variable_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Remove-Variable",
            UTILITY,
            &["rv"],
            vec![
                variable_name(true),
                p("Include", "string[]"),
                p("Exclude", "string[]"),
                sw("Force"),
                p("Scope", "string"),
            ],
            "Deletes a variable and its value.",
        ),
        || only_process(remove_variable_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Clear-Variable",
            UTILITY,
            &["clv"],
            vec![
                variable_name(true),
                p("Include", "string[]"),
                p("Exclude", "string[]"),
                sw("Force"),
                sw("PassThru"),
                p("Scope", "string"),
            ],
            "Deletes the value of a variable.",
        ),
        || only_process(clear_variable_cmd),
    );
    add(
        registry,
        platform,
        info(
            "Get-Alias",
            UTILITY,
            &["gal"],
            vec![
                p("Name", "string[]").position(0),
                p("Exclude", "string[]"),
                p("Scope", "string"),
                p("Definition", "string[]"),
            ],
            "Gets the aliases for the current session.",
        ),
        || only_process(get_alias),
    );
    let alias_params = || {
        vec![
            p("Name", "string").position(0).mandatory(),
            p("Value", "string").position(1).mandatory(),
            p("Description", "string"),
            p("Option", "string[]"),
            sw("PassThru"),
            p("Scope", "string"),
            sw("Force"),
        ]
    };
    add(
        registry,
        platform,
        info(
            "Set-Alias",
            UTILITY,
            &["sal"],
            alias_params(),
            "Creates or changes an alias for a cmdlet or other command in the current PowerShell session.",
        ),
        || only_process(set_alias),
    );
    add(
        registry,
        platform,
        info(
            "New-Alias",
            UTILITY,
            &["nal"],
            alias_params(),
            "Creates a new alias.",
        ),
        || only_process(new_alias),
    );
    add(
        registry,
        platform,
        info(
            "Get-Command",
            CORE,
            &["gcm"],
            vec![
                p("Name", "string[]")
                    .position(0)
                    .from_pipeline()
                    .from_property(),
                p("CommandType", "string[]"),
                p("Module", "string[]"),
                sw("All"),
                sw("Syntax"),
                p("ArgumentList", "object[]"),
                sw("ListImported"),
                p("TotalCount", "int"),
                sw("ShowCommandInfo"),
            ],
            "Gets all commands.",
        ),
        || only_process(get_command),
    );
    add(
        registry,
        platform,
        info(
            "Get-Help",
            CORE,
            &["help", "man"],
            vec![
                p("Name", "string").position(0),
                sw("Full"),
                sw("Examples"),
                sw("Detailed"),
                sw("Online"),
                p("Category", "string[]"),
                p("Parameter", "string"),
            ],
            "Displays information about PowerShell commands and concepts.",
        ),
        || only_process(get_help),
    );
    add(
        registry,
        platform,
        info(
            "Get-Location",
            MANAGEMENT,
            &["gl", "pwd"],
            vec![
                sw("Stack"),
                p("StackName", "string[]"),
                p("PSProvider", "string[]"),
                p("PSDrive", "string[]"),
            ],
            "Gets information about the current working location or a location stack.",
        ),
        || only_process(get_location),
    );
    add(
        registry,
        platform,
        info(
            "Set-Location",
            MANAGEMENT,
            &["sl", "cd", "chdir"],
            vec![
                p("Path", "string")
                    .position(0)
                    .from_pipeline()
                    .from_property(),
                p("LiteralPath", "string").aliases(&["PSPath", "LP"]),
                sw("PassThru"),
                p("StackName", "string"),
            ],
            "Sets the current working location to a specified location.",
        ),
        || only_process(set_location),
    );
    add(
        registry,
        platform,
        info(
            "Push-Location",
            MANAGEMENT,
            &["pushd"],
            vec![
                p("Path", "string")
                    .position(0)
                    .from_pipeline()
                    .from_property(),
                p("LiteralPath", "string").aliases(&["PSPath", "LP"]),
                sw("PassThru"),
                p("StackName", "string"),
            ],
            "Adds the current location to the top of a location stack.",
        ),
        || only_process(push_location),
    );
    add(
        registry,
        platform,
        info(
            "Pop-Location",
            MANAGEMENT,
            &["popd"],
            vec![sw("PassThru"), p("StackName", "string")],
            "Changes your location to the location that was most recently pushed onto the stack.",
        ),
        || only_process(pop_location),
    );
    add(
        registry,
        platform,
        info(
            "Get-PSDrive",
            MANAGEMENT,
            &["gdr"],
            vec![
                p("Name", "string[]").position(0),
                p("PSProvider", "string[]"),
                p("Scope", "string"),
            ],
            "Gets drives in the current session.",
        ),
        || only_process(get_psdrive),
    );
    add(
        registry,
        platform,
        info(
            "New-PSDrive",
            MANAGEMENT,
            &["mount", "ndr"],
            vec![
                p("Name", "string").position(0).mandatory(),
                p("PSProvider", "string").position(1),
                p("Root", "string").position(2),
                p("Description", "string"),
                p("Scope", "string"),
                sw("Persist"),
            ],
            "Creates temporary and persistent mapped network drives.",
        ),
        || only_process(new_psdrive),
    );
    add(
        registry,
        platform,
        info(
            "Remove-PSDrive",
            MANAGEMENT,
            &["rdr"],
            vec![
                p("Name", "string[]").position(0).mandatory(),
                p("PSProvider", "string[]"),
                p("Scope", "string"),
                sw("Force"),
            ],
            "Removes temporary PowerShell drives and disconnects mapped network drives.",
        ),
        || only_process(remove_psdrive),
    );
    crate::core_more::register_more(registry, platform);
}

trait FromPipelineByName {
    fn from_pipeline_by_name_flag(self) -> Self;
}

impl FromPipelineByName for ParameterSpec {
    fn from_pipeline_by_name_flag(self) -> Self {
        self.from_property()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
