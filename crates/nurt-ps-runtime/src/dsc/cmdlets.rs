// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::dsc::cmdlets
// Responsibility:   The cmdlets of desired state configuration: Start-DscConfiguration, Test-DscConfiguration, Get-DscConfiguration, Get-DscResource and Invoke-DscResource.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets that apply, test and read a configuration and that call a
//! resource directly.

use std::sync::Arc;

use super::{MODULE_NAME, MODULE_VERSION, RESOURCES, Resource, canonical_kind};
use crate::cmdlet::{CmdletContext, CmdletInstance, ParameterSpec};
use crate::context::Platform;
use crate::corelib::{FnCmdlet, Phases, bound_text, bound_texts, info, interp_of};
use crate::error::RuntimeError;
use crate::interp::{Flow, Interp};
use crate::registry::CommandRegistry;
use crate::value::{PsHashtable, Value};

/// The error of a failed run of the engine.
fn failure(flow: Flow) -> RuntimeError {
    flow.into_error()
}

/// The resources of the documents at `path`, or the applied ones.
fn resources_of(ip: &mut Interp, path: Option<String>) -> Result<Vec<Resource>, RuntimeError> {
    match path {
        Some(path) => {
            let items = ip.dsc_read(&path).map_err(failure)?;
            Ok(items.into_iter().map(|(_, resource)| resource).collect())
        }
        None if ip.dsc_applied.is_empty() => Err(RuntimeError::runtime(
            "No configuration has been applied in this session.",
        )),
        None => Ok(ip.dsc_applied.clone()),
    }
}

/// `Start-DscConfiguration`: applies the documents of `-Path` to this computer.
fn start(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let path = bound_text(cx, "Path")
        .ok_or_else(|| RuntimeError::runtime("The parameter Path is required."))?;
    let ip = interp_of(cx)?;
    let items = ip.dsc_read(&path).map_err(failure)?;
    ip.dsc_apply(items).map_err(failure)
}

/// `Test-DscConfiguration`: whether every resource is in the desired state.
fn test(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let path = bound_text(cx, "Path");
    let ip = interp_of(cx)?;
    let resources = resources_of(ip, path)?;
    let mut all = true;
    for resource in &resources {
        all &= ip.dsc_test(resource).map_err(failure)?;
    }
    cx.write_object(Value::Bool(all))
}

/// `Get-DscConfiguration`: the current state of every resource.
fn get_configuration(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let path = bound_text(cx, "Path");
    let ip = interp_of(cx)?;
    let resources = resources_of(ip, path)?;
    let mut objects = Vec::new();
    for resource in &resources {
        let mut pairs = vec![("ResourceId".to_owned(), Value::from(resource.id().as_str()))];
        pairs.extend(ip.dsc_get(resource).map_err(failure)?);
        objects.push(Interp::custom_object(pairs));
    }
    for object in objects {
        cx.write_object(object)?;
    }
    Ok(())
}

/// `Get-DscResource`: the built-in resources.
fn get_resource(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let wanted = bound_texts(cx, "Name");
    for (kind, _) in RESOURCES {
        if !wanted.is_empty() && !wanted.iter().any(|name| name.eq_ignore_ascii_case(kind)) {
            continue;
        }
        let pairs = vec![
            ("Name".to_owned(), Value::from(*kind)),
            ("ResourceType".to_owned(), Value::from(*kind)),
            ("ModuleName".to_owned(), Value::from(MODULE_NAME)),
            ("Version".to_owned(), Value::from(MODULE_VERSION)),
        ];
        cx.write_object(Interp::custom_object(pairs))?;
    }
    Ok(())
}

/// `Invoke-DscResource`: calls `Get`, `Set` or `Test` of one resource.
fn invoke(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name")
        .ok_or_else(|| RuntimeError::runtime("The parameter Name is required."))?;
    let method = bound_text(cx, "Method")
        .ok_or_else(|| RuntimeError::runtime("The parameter Method is required."))?;
    let kind = canonical_kind(&name)
        .ok_or_else(|| RuntimeError::runtime(format!("The resource {name} is not available.")))?;
    let given = match cx.bound().get("Property") {
        Some(Value::Hashtable(table)) => table.entries(),
        _ => Vec::new(),
    };
    let ip = interp_of(cx)?;
    let props = given
        .iter()
        .map(|(key, value)| (ip.text_of(key), ip.mof_value(value)))
        .collect();
    let resource = Resource {
        kind: kind.to_owned(),
        name: "Invoke".to_owned(),
        props,
    };
    let pairs = match method.to_ascii_lowercase().as_str() {
        "get" => {
            let table = PsHashtable::new(true);
            for (key, value) in ip.dsc_get(&resource).map_err(failure)? {
                table.insert(Value::from(key.as_str()), value);
            }
            vec![("Properties".to_owned(), Value::Hashtable(table))]
        }
        "test" => {
            let state = ip.dsc_test(&resource).map_err(failure)?;
            vec![("InDesiredState".to_owned(), Value::Bool(state))]
        }
        "set" => {
            ip.dsc_set(&resource).map_err(failure)?;
            vec![("RebootRequired".to_owned(), Value::Bool(false))]
        }
        other => {
            return Err(RuntimeError::runtime(format!(
                "The method {other} is not Get, Set or Test."
            )));
        }
    };
    cx.write_object(Interp::custom_object(pairs))
}

/// The instance of `Start-DscConfiguration`.
fn make_start() -> Box<dyn CmdletInstance> {
    Box::new(Phases {
        begin: None,
        process: Some(start),
        end: None,
    })
}

/// The instance of `Test-DscConfiguration`.
fn make_test() -> Box<dyn CmdletInstance> {
    Box::new(Phases {
        begin: None,
        process: Some(test),
        end: None,
    })
}

/// The instance of `Get-DscConfiguration`.
fn make_get_configuration() -> Box<dyn CmdletInstance> {
    Box::new(Phases {
        begin: None,
        process: Some(get_configuration),
        end: None,
    })
}

/// The instance of `Get-DscResource`.
fn make_get_resource() -> Box<dyn CmdletInstance> {
    Box::new(Phases {
        begin: None,
        process: Some(get_resource),
        end: None,
    })
}

/// The instance of `Invoke-DscResource`.
fn make_invoke() -> Box<dyn CmdletInstance> {
    Box::new(Phases {
        begin: None,
        process: Some(invoke),
        end: None,
    })
}

/// Registers the cmdlets of desired state configuration.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    let cmdlets: [(_, fn() -> Box<dyn CmdletInstance>); 5] = [
        (
            info(
                "Start-DscConfiguration",
                MODULE_NAME,
                &[],
                vec![
                    ParameterSpec::new("Path", "string").position(0).mandatory(),
                    ParameterSpec::switch("Wait"),
                    ParameterSpec::switch("Force"),
                ],
                "Applies the configuration documents of a path to this computer.",
            ),
            make_start,
        ),
        (
            info(
                "Test-DscConfiguration",
                MODULE_NAME,
                &[],
                vec![ParameterSpec::new("Path", "string").position(0)],
                "Tests whether the resources are in the desired state.",
            ),
            make_test,
        ),
        (
            info(
                "Get-DscConfiguration",
                MODULE_NAME,
                &[],
                vec![ParameterSpec::new("Path", "string").position(0)],
                "Gets the current state of the resources of a configuration.",
            ),
            make_get_configuration,
        ),
        (
            info(
                "Get-DscResource",
                MODULE_NAME,
                &[],
                vec![ParameterSpec::new("Name", "string[]").position(0)],
                "Gets the desired state configuration resources.",
            ),
            make_get_resource,
        ),
        (
            info(
                "Invoke-DscResource",
                MODULE_NAME,
                &[],
                vec![
                    ParameterSpec::new("Name", "string").mandatory(),
                    ParameterSpec::new("ModuleName", "string"),
                    ParameterSpec::new("Method", "string")
                        .mandatory()
                        .one_of(&["Get", "Set", "Test"]),
                    ParameterSpec::new("Property", "hashtable").mandatory(),
                ],
                "Runs a method of a desired state configuration resource.",
            ),
            make_invoke,
        ),
    ];
    for (declaration, make) in cmdlets {
        registry.register(
            Arc::new(FnCmdlet {
                info: declaration,
                make,
            }),
            platform,
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
