// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::cmdlet_obj
// Responsibility:   The $PSCmdlet object of advanced functions.
// Dependencies:     parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `$PSCmdlet`.
//!
//! An advanced function (one with `[CmdletBinding()]` or `[Parameter()]`
//! attributes) gets a `$PSCmdlet` object. Its `Write*` methods put records
//! into a buffer that the running frame drains after every statement, so the
//! output keeps its order and goes through the redirections of the command.

use std::any::Any;
use std::sync::Arc;

use parking_lot::Mutex;

use crate::calls::CmdletOut;
use crate::context::{CallContext, HostStream};
use crate::error::RuntimeError;
use crate::errors::error_of_value;
use crate::instance::NetInstance;
use crate::lang_types::plain_type_direct;
use crate::streams::{Stream, record_object};
use crate::types::{MemberInfo, TypeRef};
use crate::value::{Value, arg};

/// The `$PSCmdlet` object.
#[derive(Debug)]
pub(crate) struct PsCmdletInstance {
    out: Arc<Mutex<CmdletOut>>,
    name: String,
    set: String,
    supports_should_process: bool,
    what_if: bool,
    ty: TypeRef,
}

impl std::fmt::Debug for CmdletOut {
    /// Writes the debug form of the object to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CmdletOut")
            .field("objects", &self.objects.len())
            .field("streams", &self.streams.len())
            .finish()
    }
}

/// Creates the `$PSCmdlet` value of a function.
pub(crate) fn new_ps_cmdlet(
    out: Arc<Mutex<CmdletOut>>,
    name: &str,
    set: &str,
    supports_should_process: bool,
    what_if: bool,
) -> Value {
    Value::Instance(Arc::new(PsCmdletInstance {
        out,
        name: name.to_owned(),
        set: set.to_owned(),
        supports_should_process,
        what_if,
        ty: plain_type_direct("System.Management.Automation.PSScriptCmdlet"),
    }))
}

impl PsCmdletInstance {
    /// Returns whether the what-if mode is active.
    fn what_if_active(&self, cx: &mut dyn CallContext) -> bool {
        self.what_if
            || matches!(
                cx.get_variable("WhatIfPreference"),
                Some(Value::Bool(true)) | Some(Value::Switch(true))
            )
    }
}

impl NetInstance for PsCmdletInstance {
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
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "parametersetname" => Some(Value::from(self.set.as_str())),
            "myinvocation" => cx.get_variable("MyInvocation"),
            "commandruntime" => Some(Value::from(self.name.as_str())),
            _ => None,
        })
    }

    /// Invokes the method of the object.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        let void = Some(Value::AutomationNull);
        match (lower.as_str(), args.len()) {
            ("writeobject", 1) => {
                self.out.lock().objects.push(arg(args, 0));
                Ok(void)
            }
            ("writeobject", 2) => {
                let enumerate = cx.to_bool(&arg(args, 1));
                match (&arg(args, 0), enumerate) {
                    (Value::Array(array), true) => {
                        self.out.lock().objects.extend(array.to_vec());
                    }
                    (other, _) => self.out.lock().objects.push(other.clone()),
                }
                Ok(void)
            }
            ("writeerror", 1) => {
                self.out.lock().streams.push((Stream::Error, arg(args, 0)));
                Ok(void)
            }
            ("writewarning", 1) => {
                let text = cx.to_text(&arg(args, 0));
                self.out
                    .lock()
                    .streams
                    .push((Stream::Warning, record_object(Stream::Warning, &text, None)));
                Ok(void)
            }
            ("writeverbose", 1) => {
                let text = cx.to_text(&arg(args, 0));
                let shown = cx
                    .get_variable("VerbosePreference")
                    .and_then(|v| {
                        v.as_str()
                            .map(|s| !s.eq_ignore_ascii_case("SilentlyContinue"))
                    })
                    .unwrap_or(false);
                if shown {
                    self.out
                        .lock()
                        .streams
                        .push((Stream::Verbose, record_object(Stream::Verbose, &text, None)));
                }
                Ok(void)
            }
            ("writedebug", 1) => {
                let text = cx.to_text(&arg(args, 0));
                let shown = cx
                    .get_variable("DebugPreference")
                    .and_then(|v| {
                        v.as_str()
                            .map(|s| !s.eq_ignore_ascii_case("SilentlyContinue"))
                    })
                    .unwrap_or(false);
                if shown {
                    self.out
                        .lock()
                        .streams
                        .push((Stream::Debug, record_object(Stream::Debug, &text, None)));
                }
                Ok(void)
            }
            ("writeinformation", 2) | ("writeinformation", 1) => {
                let text = cx.to_text(&arg(args, 0));
                self.out.lock().streams.push((
                    Stream::Information,
                    record_object(Stream::Information, &text, Some(arg(args, 0))),
                ));
                Ok(void)
            }
            ("shouldprocess", 1) | ("shouldprocess", 2) | ("shouldprocess", 3) => {
                if !self.what_if_active(cx) {
                    return Ok(Some(Value::Bool(true)));
                }
                let (target, action) = match args.len() {
                    1 => (cx.to_text(&arg(args, 0)), self.name.clone()),
                    2 => (cx.to_text(&arg(args, 0)), cx.to_text(&arg(args, 1))),
                    _ => (cx.to_text(&arg(args, 2)), cx.to_text(&arg(args, 0))),
                };
                let text = if args.len() == 3 {
                    format!("What if: {action}\n")
                } else {
                    format!(
                        "What if: Performing the operation \"{action}\" on target \"{target}\".\n"
                    )
                };
                cx.host().write(HostStream::Output, &text);
                Ok(Some(Value::Bool(false)))
            }
            ("shouldcontinue", 2) | ("shouldcontinue", 3) | ("shouldcontinue", 4) => {
                Ok(Some(Value::Bool(true)))
            }
            ("throwterminatingerror", 1) => match error_of_value(&arg(args, 0)) {
                Some(error) => Err(error),
                None => Err(RuntimeError::runtime("The argument is not an ErrorRecord.")),
            },
            ("getvariablevalue", 1) => {
                let variable = cx.to_text(&arg(args, 0));
                Ok(Some(cx.get_variable(&variable).unwrap_or(Value::Null)))
            }
            _ => Ok(None),
        }
    }

    /// Returns the members of the object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("ParameterSetName", "string ParameterSetName {get;}"),
            MemberInfo::property(
                "MyInvocation",
                "System.Management.Automation.InvocationInfo MyInvocation {get;}",
            ),
            MemberInfo::method("ShouldProcess", "bool ShouldProcess(string target)"),
            MemberInfo::method(
                "ShouldContinue",
                "bool ShouldContinue(string query, string caption)",
            ),
            MemberInfo::method(
                "ThrowTerminatingError",
                "void ThrowTerminatingError(System.Management.Automation.ErrorRecord errorRecord)",
            ),
            MemberInfo::method(
                "WriteObject",
                "void WriteObject(System.Object sendToPipeline)",
            ),
            MemberInfo::method(
                "WriteError",
                "void WriteError(System.Management.Automation.ErrorRecord errorRecord)",
            ),
            MemberInfo::method("WriteWarning", "void WriteWarning(string text)"),
            MemberInfo::method("WriteVerbose", "void WriteVerbose(string text)"),
            MemberInfo::method("WriteDebug", "void WriteDebug(string text)"),
        ]
    }

    /// Returns the text of the object.
    fn to_text(&self, _cx: &mut dyn CallContext) -> String {
        let _ = self.supports_should_process;
        "System.Management.Automation.PSScriptCmdlet".to_owned()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
