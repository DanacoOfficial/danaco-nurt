// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::errors
// Responsibility:   ErrorRecord and exception objects, the ConciseView of errors, $Error.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Error records and exceptions as script values.
//!
//! A [`RuntimeError`] becomes a `System.Management.Automation.ErrorRecord`
//! when a script can see it: in `catch`, in `$Error`, on the error stream
//! and in `2>&1`. The record keeps the error and answers `Exception`,
//! `CategoryInfo`, `FullyQualifiedErrorId`, `TargetObject` and
//! `InvocationInfo`. The text shown for an unhandled error is the
//! `ConciseView` of PowerShell 7.

use std::any::Any;
use std::sync::Arc;

use crate::context::CallContext;
use crate::error::{ErrorCategory, RuntimeError};
use crate::instance::NetInstance;
use crate::interp::Interp;
use crate::lang_types::{error_record_type_direct, exception_type_direct};
use crate::psobject::PsObject;
use crate::types::{MemberInfo, TypeRef};
use crate::value::{PsArray, PsHashtable, Value};

/// A .NET exception object.
#[derive(Debug)]
pub(crate) struct ExceptionInstance {
    pub(crate) error: RuntimeError,
    ty: TypeRef,
}

/// The exception object of `error`.
pub(crate) fn exception_value(error: &RuntimeError) -> Value {
    if let Some(Value::Instance(instance)) = &error.thrown
        && instance.ps_type().full_name() == error.exception_type
    {
        return Value::Instance(instance.clone());
    }
    Value::Instance(Arc::new(ExceptionInstance {
        error: error.clone(),
        ty: exception_type_direct(&error.exception_type),
    }))
}

/// Returns the short name of the type.
fn short_type_name(full: &str) -> &str {
    full.rsplit('.').next().unwrap_or(full)
}

impl NetInstance for ExceptionInstance {
    /// Returns the type of the object.
    fn ps_type(&self) -> TypeRef {
        self.ty.clone()
    }

    /// Returns the object for downcasting.
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Returns the value of the property.
    fn get_property(
        &self,
        name: &str,
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "message" => Some(Value::from(self.error.message.as_str())),
            "innerexception" => Some(match &self.error.inner {
                Some(inner) => exception_value(inner),
                None => Value::Null,
            }),
            "source" | "helplink" | "targetsite" => Some(Value::Null),
            "stacktrace" => Some(Value::Null),
            "hresult" => Some(Value::Int32(-2_146_233_088)),
            "data" => Some(Value::Hashtable(PsHashtable::new(false))),
            "errorrecord" => Some(error_record_value(&self.error, None)),
            "targetobject" => Some(self.error.target.clone().unwrap_or(Value::Null)),
            "errorid" => Some(Value::from(self.error.error_id.as_str())),
            _ => None,
        })
    }

    /// Invokes the method of the object.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        Ok(match (name.to_ascii_lowercase().as_str(), args.len()) {
            ("tostring", 0) => Some(Value::from(format!(
                "{}: {}",
                self.error.exception_type, self.error.message
            ))),
            ("getbaseexception", 0) => {
                let mut current = &self.error;
                while let Some(inner) = &current.inner {
                    current = inner;
                }
                Some(exception_value(current))
            }
            ("gethashcode", 0) => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                self.error.message.len(),
            ))),
            _ => None,
        })
    }

    /// Returns the members of the object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("Data", "System.Collections.IDictionary Data {get;}"),
            MemberInfo::property("HelpLink", "string HelpLink {get;set;}"),
            MemberInfo::property("HResult", "int HResult {get;set;}"),
            MemberInfo::property("InnerException", "System.Exception InnerException {get;}"),
            MemberInfo::property("Message", "string Message {get;}"),
            MemberInfo::property("Source", "string Source {get;set;}"),
            MemberInfo::property("StackTrace", "string StackTrace {get;}"),
            MemberInfo::method("GetBaseException", "System.Exception GetBaseException()"),
            MemberInfo::method("ToString", "string ToString()"),
        ]
    }

    /// Returns the text of the object.
    fn to_text(&self, _cx: &mut dyn CallContext) -> String {
        format!("{}: {}", self.error.exception_type, self.error.message)
    }
}

/// An `ErrorRecord`.
#[derive(Debug)]
pub(crate) struct ErrorRecordInstance {
    /// The error the record describes.
    pub(crate) error: RuntimeError,
    /// The command that raised the error.
    pub(crate) command: Option<String>,
    ty: TypeRef,
}

/// The error record of `error`; `command` names the command that raised
/// it.
pub(crate) fn error_record_value(error: &RuntimeError, command: Option<&str>) -> Value {
    Value::Instance(Arc::new(ErrorRecordInstance {
        error: error.clone(),
        command: command.map(str::to_owned),
        ty: error_record_type_direct(),
    }))
}

/// The error behind a value that is an error record or an exception.
pub(crate) fn error_of_value(value: &Value) -> Option<RuntimeError> {
    if let Value::Instance(instance) = value {
        if let Some(record) = instance.as_any().downcast_ref::<ErrorRecordInstance>() {
            return Some(record.error.clone());
        }
        if let Some(exception) = instance.as_any().downcast_ref::<ExceptionInstance>() {
            return Some(exception.error.clone());
        }
    }
    if let Value::Object(object) = value
        && let Some(base) = object.base_value()
    {
        return error_of_value(&base);
    }
    None
}

/// The command recorded in an error record.
pub(crate) fn command_of_value(value: &Value) -> Option<String> {
    if let Value::Instance(instance) = value
        && let Some(record) = instance.as_any().downcast_ref::<ErrorRecordInstance>()
    {
        return record.command.clone();
    }
    None
}

/// The text of the position of an error, as `PositionMessage` shows it.
pub(crate) fn position_message(error: &RuntimeError) -> String {
    let Some(position) = &error.position else {
        return String::new();
    };
    let line = position.span.start.line;
    let column = position.span.start.column;
    let header = match &position.file {
        Some(file) => format!("At {}:{line} char:{column}", file.display()),
        None => format!("At line:{line} char:{column}"),
    };
    let width = position
        .span
        .len()
        .min(
            position
                .line_text
                .chars()
                .count()
                .saturating_sub(column as usize - 1),
        )
        .max(1);
    format!(
        "{header}\n+ {}\n+ {}{}",
        position.line_text.trim_end(),
        " ".repeat(column as usize - 1),
        "~".repeat(width)
    )
}

/// Builds the invocation information of the error.
fn invocation_info(error: &RuntimeError, command: Option<&str>) -> Value {
    let object = PsObject::custom();
    let command_object = PsObject::custom();
    let name = command.unwrap_or("");
    command_object.set_note("Name", Value::from(name));
    object.set_note("MyCommand", Value::Object(Arc::new(command_object)));
    object.set_note("InvocationName", Value::from(name));
    match &error.position {
        Some(position) => {
            object.set_note(
                "ScriptLineNumber",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    position.span.start.line,
                )),
            );
            object.set_note(
                "OffsetInLine",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    position.span.start.column,
                )),
            );
            object.set_note("Line", Value::from(position.line_text.as_str()));
            object.set_note(
                "ScriptName",
                match &position.file {
                    Some(file) => Value::from(file.to_string_lossy().into_owned()),
                    None => Value::from(""),
                },
            );
            object.set_note(
                "PSScriptRoot",
                match position.file.as_ref().and_then(|file| file.parent()) {
                    Some(parent) => Value::from(parent.to_string_lossy().into_owned()),
                    None => Value::from(""),
                },
            );
            object.set_note(
                "PSCommandPath",
                match &position.file {
                    Some(file) => Value::from(file.to_string_lossy().into_owned()),
                    None => Value::Null,
                },
            );
        }
        None => {
            object.set_note("ScriptLineNumber", Value::Int32(0));
            object.set_note("OffsetInLine", Value::Int32(0));
            object.set_note("Line", Value::from(""));
            object.set_note("ScriptName", Value::from(""));
        }
    }
    object.set_note("PositionMessage", Value::from(position_message(error)));
    Value::Object(Arc::new(object))
}

/// Builds the category information of the error.
fn category_info(error: &RuntimeError, command: Option<&str>) -> Value {
    let reason = short_type_name(&error.exception_type).to_owned();
    let target_name = match &error.target {
        Some(Value::String(text)) => text.to_string(),
        Some(_) => String::new(),
        None => String::new(),
    };
    let target_type = match &error.target {
        Some(Value::String(_)) => "String".to_owned(),
        Some(value) => value
            .type_name()
            .map(|name| short_type_name(&name).to_owned())
            .unwrap_or_default(),
        None => String::new(),
    };
    let activity = command.unwrap_or("").to_owned();
    let text = format!(
        "{}: ({}:{}) [{}], {}",
        error.category.name(),
        target_name,
        target_type,
        activity,
        reason
    );
    let object = PsObject::wrap(
        Value::from(text),
        vec!["System.Management.Automation.ErrorCategoryInfo".to_owned()],
    );
    object.set_note("Category", Value::from(error.category.name()));
    object.set_note("Activity", Value::from(activity));
    object.set_note("Reason", Value::from(reason));
    object.set_note("TargetName", Value::from(target_name));
    object.set_note("TargetType", Value::from(target_type));
    Value::Object(Arc::new(object))
}

impl NetInstance for ErrorRecordInstance {
    /// Returns the type of the object.
    fn ps_type(&self) -> TypeRef {
        self.ty.clone()
    }

    /// Returns the object for downcasting.
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Returns the value of the property.
    fn get_property(
        &self,
        name: &str,
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let command = self.command.as_deref();
        Ok(match name.to_ascii_lowercase().as_str() {
            "exception" => Some(match &self.error.thrown {
                Some(Value::Instance(instance)) if exception_instance_like(instance) => {
                    Value::Instance(instance.clone())
                }
                _ => exception_value(&self.error),
            }),
            "targetobject" => Some(self.error.target.clone().unwrap_or(Value::Null)),
            "categoryinfo" => Some(category_info(&self.error, command)),
            "fullyqualifiederrorid" => Some(Value::from(match command {
                Some(name) if !self.error.error_id.contains(',') => {
                    format!("{},{}", self.error.error_id, name)
                }
                _ => self.error.error_id.clone(),
            })),
            "errordetails" | "psmessagedetails" => Some(Value::Null),
            "invocationinfo" => Some(invocation_info(&self.error, command)),
            "scriptstacktrace" => Some(Value::from(match &self.error.position {
                Some(position) => format!(
                    "at <ScriptBlock>, {}: line {}",
                    position
                        .file
                        .as_ref()
                        .map_or_else(|| "<No file>".to_owned(), |f| f.display().to_string()),
                    position.span.start.line
                ),
                None => String::new(),
            })),
            "pipelineiterationinfo" => Some(Value::Array(PsArray::new(Vec::new()))),
            "message" => Some(Value::from(self.error.message.as_str())),
            _ => None,
        })
    }

    /// Invokes the method of the object.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        Ok(match (name.to_ascii_lowercase().as_str(), args.len()) {
            ("tostring", 0) => Some(Value::from(self.error.message.as_str())),
            _ => None,
        })
    }

    /// Returns the members of the object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property(
                "CategoryInfo",
                "System.Management.Automation.ErrorCategoryInfo CategoryInfo {get;}",
            ),
            MemberInfo::property(
                "ErrorDetails",
                "System.Management.Automation.ErrorDetails ErrorDetails {get;set;}",
            ),
            MemberInfo::property("Exception", "System.Exception Exception {get;}"),
            MemberInfo::property(
                "FullyQualifiedErrorId",
                "string FullyQualifiedErrorId {get;}",
            ),
            MemberInfo::property(
                "InvocationInfo",
                "System.Management.Automation.InvocationInfo InvocationInfo {get;}",
            ),
            MemberInfo::property(
                "PipelineIterationInfo",
                "System.Collections.ObjectModel.ReadOnlyCollection[int] PipelineIterationInfo {get;}",
            ),
            MemberInfo::property("ScriptStackTrace", "string ScriptStackTrace {get;}"),
            MemberInfo::property("TargetObject", "System.Object TargetObject {get;}"),
            MemberInfo::method("ToString", "string ToString()"),
        ]
    }

    /// Returns the text of the object.
    fn to_text(&self, _cx: &mut dyn CallContext) -> String {
        self.error.message.clone()
    }
}

/// Returns whether the instance looks like an exception.
fn exception_instance_like(instance: &Arc<dyn NetInstance>) -> bool {
    is_exception_instance(instance)
}

/// Whether an emulated object is an exception: its type, or a base class
/// of it, is an exception type.
pub(crate) fn is_exception_instance(instance: &Arc<dyn NetInstance>) -> bool {
    if instance.as_any().is::<ExceptionInstance>() {
        return true;
    }
    let mut current = Some(instance.ps_type());
    while let Some(ty) = current {
        if crate::lang_types::exception_is_a(ty.full_name(), "System.Exception") {
            return true;
        }
        current = ty.base_type();
    }
    false
}

/// The ConciseView of an error.
pub(crate) fn concise_view(error: &RuntimeError, command: Option<&str>, ansi: bool) -> String {
    let (start, end) = if ansi {
        ("\u{1b}[31;1m", "\u{1b}[0m")
    } else {
        ("", "")
    };
    let header = match command {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => {
            if error.category == ErrorCategory::OperationStopped
                && error.exception_type == "System.Management.Automation.RuntimeException"
            {
                "Exception".to_owned()
            } else {
                short_type_name(&error.exception_type).to_owned()
            }
        }
    };
    let message = match error.nurt_code {
        Some(code) => format!("{} ({code})", error.message),
        None => error.message.clone(),
    };
    match &error.position {
        Some(position) if position.file.is_some() => {
            let file = position
                .file
                .as_ref()
                .map(|f| f.display().to_string())
                .unwrap_or_default();
            let line = position.span.start.line;
            let column = position.span.start.column as usize;
            let number = line.to_string();
            let gutter = " ".repeat(number.len().max(4));
            let width = position
                .span
                .len()
                .min(
                    position
                        .line_text
                        .chars()
                        .count()
                        .saturating_sub(column.saturating_sub(1)),
                )
                .max(1);
            let mut text = format!("{start}{header}: {file}:{line}{end}\n");
            text.push_str(&format!("{start}Line |{end}\n"));
            text.push_str(&format!(
                "{start}{:>4} |  {}{end}\n",
                number,
                position.line_text.trim_end()
            ));
            text.push_str(&format!(
                "{start}{gutter} |  {}{}{end}\n",
                " ".repeat(column.saturating_sub(1)),
                "~".repeat(width)
            ));
            for line in message.lines() {
                text.push_str(&format!("{start}{gutter} | {line}{end}\n"));
            }
            text
        }
        _ => {
            let mut text = String::new();
            for (index, line) in message.lines().enumerate() {
                if index == 0 {
                    text.push_str(&format!("{start}{header}: {line}{end}\n"));
                } else {
                    text.push_str(&format!("{start}{line}{end}\n"));
                }
            }
            if text.is_empty() {
                text.push_str(&format!("{start}{header}: {end}\n"));
            }
            text
        }
    }
}

impl Interp {
    /// Records an error in `$Error` (newest first, at most 256) and returns
    /// the error record value.
    pub(crate) fn record_error(&mut self, error: &RuntimeError, command: Option<&str>) -> Value {
        let record = error_record_value(error, command);
        self.error_log.push(record.clone());
        if self.error_log.len() > 4096 {
            self.error_log.drain(..2048);
        }
        let existing = self.lookup_var("Error");
        let mut items = match existing {
            Some(Value::Array(array)) => array.to_vec(),
            _ => Vec::new(),
        };
        items.insert(0, record.clone());
        items.truncate(256);
        let global = self.global_scope();
        let key = crate::value::fold_case("Error");
        let mut data = global.data.write();
        match data.vars.get(&key) {
            Some(variable) => {
                *variable.cell.write() = Value::array(items);
            }
            None => {
                data.vars.insert(
                    key,
                    crate::interp::Variable {
                        name: "Error".to_owned(),
                        cell: crate::value::new_cell(Value::array(items)),
                        options: crate::interp::VarOptions::default(),
                        constraint: None,
                        validators: Vec::new(),
                        description: None,
                    },
                );
            }
        }
        record
    }
}

#[cfg(test)]
mod tests {
    use super::concise_view;
    use crate::error::RuntimeError;

    /// Covers the case: concise view ends the message with the nurt code.
    #[test]
    fn concise_view_ends_the_message_with_the_nurt_code() {
        let error = RuntimeError::dotnet_unavailable("System.Windows.Forms.Form");
        assert_eq!(
            concise_view(&error, None, false),
            "RuntimeException: The .NET type or member 'System.Windows.Forms.Form' is not available in Danaco Nurt; use a cmdlet or a Nurt command instead. (E_DOTNET_UNAVAILABLE)\n"
        );
    }

    /// Covers the case: concise view without a nurt code is the message.
    #[test]
    fn concise_view_without_a_nurt_code_is_the_message() {
        let error = RuntimeError::new("System.IO.FileNotFoundException", "missing");
        assert_eq!(
            concise_view(&error, None, false),
            "FileNotFoundException: missing\n"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
