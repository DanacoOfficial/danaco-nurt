// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::callctx
// Responsibility:   The context of cmdlets and emulated types: CallContext and CmdletContext.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The services the runtime gives to emulated types and cmdlets.
//!
//! [`Interp`] implements [`CallContext`] for emulated types. A running cmdlet
//! gets a [`CmdletCx`], which adds the output of the command, its bound
//! parameters and the pipeline input, and delegates the rest to the
//! interpreter.

use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::Arc;

use crate::binder::Binding;
use crate::cmdlet::{BoundParameters, CmdletContext, ProgressRecord, SessionAccess};
use crate::context::{CallContext, HostStream, Platform, PsHost};
use crate::error::RuntimeError;
use crate::gateway::SystemGateway;
use crate::interp::{Collect, Flow, Interp, Sink};
use crate::streams::{Stream, record_object};
use crate::types::{TypeRef, TypeRegistry};
use crate::value::{ScriptBlockRef, Value};

impl CallContext for Interp {
    /// Returns the type registry.
    fn types(&self) -> &TypeRegistry {
        &self.shared.types
    }

    /// Converts the value to the type.
    fn convert(&mut self, value: &Value, target: &TypeRef) -> Result<Value, RuntimeError> {
        self.convert_value(value, target)
    }

    /// Converts the value to the named type.
    fn convert_to(&mut self, value: &Value, type_name: &str) -> Result<Value, RuntimeError> {
        let ty = self.resolve_type_text(type_name)?;
        self.convert_value(value, &ty)
    }

    /// Returns the text of the value.
    fn to_text(&mut self, value: &Value) -> String {
        self.text_of(value)
    }

    /// Returns whether the value is true.
    fn to_bool(&mut self, value: &Value) -> bool {
        self.truth(value)
    }

    /// Compares the two values.
    fn compare(
        &mut self,
        left: &Value,
        right: &Value,
        case_sensitive: bool,
    ) -> Result<Ordering, RuntimeError> {
        self.compare_ordering(left, right, case_sensitive)
    }

    /// Returns whether the two values are equal.
    fn equals(&mut self, left: &Value, right: &Value, case_sensitive: bool) -> bool {
        self.values_equal(left, right, case_sensitive)
    }

    /// Invokes the script block.
    fn invoke_script_block(
        &mut self,
        block: &ScriptBlockRef,
        this: Option<Value>,
        input: Option<Value>,
        args: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        let mut sink = Collect::default();
        self.run_block_simple(block, input, this, args, false, &mut sink)
            .map_err(Flow::into_error)?;
        Ok(sink.0)
    }

    /// Returns the value of the variable.
    fn get_variable(&self, name: &str) -> Option<Value> {
        self.lookup_var(name)
    }

    /// Returns the variables of the current scope.
    fn local_variables(&self) -> Vec<(String, Value)> {
        self.scopes.last().map_or_else(Vec::new, |scope| {
            scope
                .data
                .read()
                .vars
                .values()
                .map(|variable| (variable.name.clone(), variable.cell.read().clone()))
                .collect()
        })
    }

    /// Returns the strict mode version.
    fn strict_mode(&self) -> u32 {
        self.strict_version()
    }

    /// Returns the current location of the file system.
    fn location(&self) -> PathBuf {
        self.fs_dir.clone()
    }

    /// Returns the directory of the process.
    fn process_directory(&self) -> PathBuf {
        self.process_dir.clone()
    }

    /// Resolves the path against the current location.
    fn resolve_path(&self, path: &str) -> PathBuf {
        self.resolve_fs_path(path)
    }

    /// Returns the value of the environment variable.
    fn env_var(&self, name: &str) -> Option<String> {
        self.env_get(name)
    }

    /// Sets or removes the environment variable.
    fn set_env_var(&mut self, name: &str, value: Option<String>) {
        self.env_set(name, value);
    }

    /// Returns all environment variables.
    fn environment(&self) -> Vec<(String, String)> {
        self.env
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }

    /// Returns the platform of the runtime.
    fn platform(&self) -> Platform {
        self.shared.platform
    }

    /// Returns the system gateway.
    fn system(&self) -> Option<Arc<dyn SystemGateway>> {
        self.shared.gateway.clone()
    }

    /// Returns the host of the session.
    fn host(&mut self) -> &mut dyn PsHost {
        self.host.as_mut()
    }

    /// Returns whether the runtime is stopping.
    fn stopping(&self) -> bool {
        self.shared.stop.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Returns the runtime for downcasting.
    fn runtime_any(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// The context of one running cmdlet.
pub(crate) struct CmdletCx<'a> {
    ip: &'a mut Interp,
    out: &'a mut dyn Sink,
    name: &'a str,
    binding: &'a Binding,
    input: Option<&'a Value>,
    expecting: bool,
    id: u64,
    index: usize,
}

impl<'a> CmdletCx<'a> {
    /// Creates the context for one call of a cmdlet block.
    #[allow(
        clippy::too_many_arguments,
        reason = "the call passes every part of the request as its own argument"
    )]
    /// Creates the context of the cmdlet call.
    pub(crate) fn new(
        ip: &'a mut Interp,
        out: &'a mut dyn Sink,
        name: &'a str,
        binding: &'a Binding,
        input: Option<&'a Value>,
        expecting: bool,
        id: u64,
        index: usize,
    ) -> Self {
        CmdletCx {
            ip,
            out,
            name,
            binding,
            input,
            expecting,
            id,
            index,
        }
    }
}

impl CallContext for CmdletCx<'_> {
    /// Returns the type registry.
    fn types(&self) -> &TypeRegistry {
        CallContext::types(&*self.ip)
    }

    /// Converts the value to the type.
    fn convert(&mut self, value: &Value, target: &TypeRef) -> Result<Value, RuntimeError> {
        self.ip.convert(value, target)
    }

    /// Converts the value to the named type.
    fn convert_to(&mut self, value: &Value, type_name: &str) -> Result<Value, RuntimeError> {
        self.ip.convert_to(value, type_name)
    }

    /// Returns the text of the value.
    fn to_text(&mut self, value: &Value) -> String {
        self.ip.text_of(value)
    }

    /// Returns whether the value is true.
    fn to_bool(&mut self, value: &Value) -> bool {
        self.ip.truth(value)
    }

    /// Compares the two values.
    fn compare(
        &mut self,
        left: &Value,
        right: &Value,
        case_sensitive: bool,
    ) -> Result<Ordering, RuntimeError> {
        self.ip.compare_ordering(left, right, case_sensitive)
    }

    /// Returns whether the two values are equal.
    fn equals(&mut self, left: &Value, right: &Value, case_sensitive: bool) -> bool {
        self.ip.values_equal(left, right, case_sensitive)
    }

    /// Invokes the script block.
    fn invoke_script_block(
        &mut self,
        block: &ScriptBlockRef,
        this: Option<Value>,
        input: Option<Value>,
        args: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        CallContext::invoke_script_block(&mut *self.ip, block, this, input, args)
    }

    /// Returns the value of the variable.
    fn get_variable(&self, name: &str) -> Option<Value> {
        self.ip.lookup_var(name)
    }

    /// Returns the variables of the current scope.
    fn local_variables(&self) -> Vec<(String, Value)> {
        CallContext::local_variables(&*self.ip)
    }

    /// Returns the strict mode version.
    fn strict_mode(&self) -> u32 {
        self.ip.strict_version()
    }

    /// Returns the current location.
    fn location(&self) -> PathBuf {
        CallContext::location(&*self.ip)
    }

    /// Returns the directory of the process.
    fn process_directory(&self) -> PathBuf {
        self.ip.process_dir.clone()
    }

    /// Resolves the path against the current location.
    fn resolve_path(&self, path: &str) -> PathBuf {
        self.ip.resolve_fs_path(path)
    }

    /// Returns the value of the environment variable.
    fn env_var(&self, name: &str) -> Option<String> {
        self.ip.env_get(name)
    }

    /// Sets or removes the environment variable.
    fn set_env_var(&mut self, name: &str, value: Option<String>) {
        self.ip.env_set(name, value);
    }

    /// Returns all environment variables.
    fn environment(&self) -> Vec<(String, String)> {
        CallContext::environment(&*self.ip)
    }

    /// Returns the platform of the runtime.
    fn platform(&self) -> Platform {
        self.ip.shared.platform
    }

    /// Returns the system gateway.
    fn system(&self) -> Option<Arc<dyn SystemGateway>> {
        self.ip.shared.gateway.clone()
    }

    /// Returns the host of the session.
    fn host(&mut self) -> &mut dyn PsHost {
        self.ip.host.as_mut()
    }

    /// Returns whether the runtime is stopping.
    fn stopping(&self) -> bool {
        CallContext::stopping(&*self.ip)
    }

    /// Returns the runtime for downcasting.
    fn runtime_any(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(&mut *self.ip)
    }
}

impl CmdletContext for CmdletCx<'_> {
    /// Returns the name of the command.
    fn command_name(&self) -> &str {
        self.name
    }

    /// Returns the bound parameters.
    fn bound(&self) -> &BoundParameters {
        &self.binding.values
    }

    /// Returns the name of the parameter set.
    fn parameter_set(&self) -> &str {
        &self.binding.set
    }

    /// Returns the current input object.
    fn input(&self) -> Option<&Value> {
        self.input
    }

    /// Returns whether the cmdlet expects input.
    fn expecting_input(&self) -> bool {
        self.expecting
    }

    /// Writes the value to the output.
    fn write_object(&mut self, value: Value) -> Result<(), RuntimeError> {
        self.out
            .emit(&mut *self.ip, value)
            .map_err(Flow::into_error)
    }

    /// Reports the error of the cmdlet.
    fn write_error(&mut self, error: RuntimeError) -> Result<(), RuntimeError> {
        self.ip
            .report_error(error, Some(self.name))
            .map_err(Flow::into_error)
    }

    /// Writes the warning message.
    fn write_warning(&mut self, message: &str) {
        self.ip.write_message(Stream::Warning, message).ok();
    }

    /// Writes the verbose message.
    fn write_verbose(&mut self, message: &str) {
        self.ip.write_message(Stream::Verbose, message).ok();
    }

    /// Writes the debug message.
    fn write_debug(&mut self, message: &str) {
        self.ip.write_message(Stream::Debug, message).ok();
    }

    /// Writes the information record with the tags.
    fn write_information(&mut self, data: Value, tags: &[String]) {
        let text = self.ip.text_of(&data);
        let host_tag = tags.iter().any(|tag| tag.eq_ignore_ascii_case("PSHOST"));
        if !host_tag {
            self.ip.write_message(Stream::Information, &text).ok();
            return;
        }
        let record = record_object(Stream::Information, &text, Some(data));
        if tags.iter().any(|tag| tag.eq_ignore_ascii_case("NoNewLine"))
            && let Value::Object(object) = &record
        {
            object.set_note("NoNewLine", Value::Bool(true));
        }
        self.ip.write_stream(Stream::Information, record);
    }

    /// Writes the progress record according to the preference.
    fn write_progress(&mut self, record: ProgressRecord) {
        let preference = self.ip.preference("ProgressPreference", "Continue");
        if preference.eq_ignore_ascii_case("SilentlyContinue") || record.completed {
            return;
        }
        let percent = if record.percent_complete >= 0 {
            format!(" [{}%]", record.percent_complete)
        } else {
            String::new()
        };
        let text = format!("{}: {}{}", record.activity, record.status, percent);
        self.ip
            .host
            .write(HostStream::Progress, &format!("{text}\n"));
    }

    /// Returns whether the action on the target should be processed.
    fn should_process(&mut self, target: &str, action: &str) -> Result<bool, RuntimeError> {
        if self.what_if() {
            let text =
                format!("What if: Performing the operation \"{action}\" on target \"{target}\".\n");
            self.ip.host.write(HostStream::Output, &text);
            return Ok(false);
        }
        Ok(true)
    }

    /// Returns whether the what-if mode is set.
    fn what_if(&self) -> bool {
        self.binding.common.what_if
            || matches!(
                self.ip.lookup_var("WhatIfPreference"),
                Some(Value::Bool(true)) | Some(Value::Switch(true))
            )
    }

    /// Returns whether the operation should continue.
    fn should_continue(&mut self, _query: &str, _caption: &str) -> Result<bool, RuntimeError> {
        Ok(true)
    }

    /// Stops the upstream commands of the pipeline.
    fn stop_upstream(&mut self) {
        let index = self.index;
        self.ip
            .stop_marks
            .entry(self.id)
            .and_modify(|mark| *mark = (*mark).max(index))
            .or_insert(index);
    }

    /// Returns the access to the session.
    fn session(&mut self) -> &mut dyn SessionAccess {
        &mut *self.ip
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
