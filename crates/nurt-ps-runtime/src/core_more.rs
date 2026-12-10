// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::core_more
// Responsibility:   Cmdlets of jobs, modules and objects: Start-Job, Import-Module, Get-Member.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The remaining cmdlets of the language core: jobs (`Start-Job`,
//! `Receive-Job`, `Wait-Job`, `Get-Job`, `Remove-Job`, `Stop-Job`,
//! `Start-ThreadJob`), modules (`Import-Module`, `Remove-Module`,
//! `Get-Module`, `Export-ModuleMember`, `New-Module`) and objects
//! (`Get-Member`, `Add-Member`).

use std::sync::Arc;

use crate::cmdlet::{CmdletContext, CmdletInstance, ParameterSpec};
use crate::context::Platform;
use crate::corelib::{
    FnCmdlet, Handler, Phases, bound_list, bound_text, bound_texts, flag, info, interp_of,
};
use crate::error::{ErrorCategory, RuntimeError};
use crate::interp::Flow;
use crate::jobs::{JobInstance, JobState};
use crate::module::ModuleSpec;
use crate::modules::ImportOptions;
use crate::psobject::{PsMember, PsObject};
use crate::registry::CommandRegistry;
use crate::value::Value;

fn p(name: &'static str, type_name: &'static str) -> ParameterSpec {
    ParameterSpec::new(name, type_name)
}

fn sw(name: &'static str) -> ParameterSpec {
    ParameterSpec::switch(name)
}

fn flow_error(flow: Flow) -> RuntimeError {
    flow.into_error()
}

fn only_process(handler: Handler) -> Box<dyn CmdletInstance> {
    Box::new(Phases {
        begin: None,
        process: Some(handler),
        end: None,
    })
}

fn add(
    registry: &mut CommandRegistry,
    platform: Platform,
    declared: crate::cmdlet::CmdletInfo,
    make: fn() -> Box<dyn CmdletInstance>,
) {
    registry.register(
        Arc::new(FnCmdlet {
            info: declared,
            make,
        }),
        platform,
    );
}

// ---------------------------------------------------------------- jobs

fn job_values(cx: &mut dyn CmdletContext) -> Vec<Value> {
    let mut values = bound_list(cx, "Job");
    if let Some(item) = cx.input() {
        values.push(item.clone());
    }
    values
}

fn start_job(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name");
    let args = bound_list(cx, "ArgumentList");
    let text = match cx.bound().get("ScriptBlock").cloned() {
        Some(Value::ScriptBlock(block)) => crate::convert::script_block_text(&block),
        _ => match bound_text(cx, "FilePath") {
            Some(path) => format!("& '{}'", path.replace('\'', "''")),
            None => {
                return Err(RuntimeError::runtime(
                    "Start-Job needs a script block or a file path.",
                ));
            }
        },
    };
    let ip = interp_of(cx)?;
    let job = ip
        .start_process_job(&text, args, name)
        .map_err(flow_error)?;
    cx.write_object(job)
}

fn start_thread_job(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = bound_text(cx, "Name");
    let args = bound_list(cx, "ArgumentList");
    let Some(Value::ScriptBlock(block)) = cx.bound().get("ScriptBlock").cloned() else {
        return Err(RuntimeError::runtime(
            "Start-ThreadJob needs a script block.",
        ));
    };
    let ip = interp_of(cx)?;
    let job = ip.start_thread_job(&block, args, name);
    cx.write_object(job)
}

fn get_job(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let ids = bound_list(cx, "Id");
    let names = bound_list(cx, "Name");
    let states = bound_texts(cx, "State");
    let ip = interp_of(cx)?;
    let jobs = ip.select_jobs(&[], &ids, &names);
    let mut values = Vec::new();
    for job in jobs {
        let state = job.state.lock().name_text();
        if !states.is_empty() && !states.iter().any(|s| s.eq_ignore_ascii_case(&state)) {
            continue;
        }
        values.push(Value::Instance(Arc::new(JobInstance { job })));
    }
    for value in values {
        cx.write_object(value)?;
    }
    Ok(())
}

fn receive_job(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let values = job_values(cx);
    let names = bound_list(cx, "Name");
    let ids = bound_list(cx, "Id");
    let keep = flag(cx, "Keep");
    let wait = flag(cx, "Wait");
    let auto_remove = flag(cx, "AutoRemoveJob");
    let ip = interp_of(cx)?;
    let jobs = ip.select_jobs(&values, &ids, &names);
    let mut outputs = Vec::new();
    let mut errors = Vec::new();
    let mut messages = Vec::new();
    for job in &jobs {
        if wait {
            ip.wait_job(job, None);
        }
        let mut result = job.result.lock();
        let start = if keep { 0 } else { result.delivered };
        outputs.extend(result.output.iter().skip(start).cloned());
        errors.extend(result.errors.iter().skip(result.error_delivered).cloned());
        messages.append(&mut result.messages);
        if !keep {
            result.delivered = result.output.len();
            result.error_delivered = result.errors.len();
        }
        drop(result);
        if auto_remove && *job.state.lock() != JobState::Running {
            ip.remove_job(job);
        }
    }
    for (stream, text) in messages {
        ip.host.write(stream, &text);
    }
    for value in errors {
        if let Some(error) = crate::errors::error_of_value(&value) {
            cx.write_error(error)?;
        }
    }
    for value in outputs {
        cx.write_object(value)?;
    }
    Ok(())
}

fn wait_job(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let values = job_values(cx);
    let names = bound_list(cx, "Name");
    let ids = bound_list(cx, "Id");
    let timeout = cx
        .bound()
        .get("Timeout")
        .and_then(crate::convert::int_of)
        .filter(|n| *n >= 0)
        .map(|n| num_traits::AsPrimitive::<u64>::as_(n) * 1000);
    let any = flag(cx, "Any");
    let ip = interp_of(cx)?;
    let jobs = ip.select_jobs(&values, &ids, &names);
    let mut finished = Vec::new();
    if any {
        let start = std::time::Instant::now();
        'outer: loop {
            for job in &jobs {
                if *job.state.lock() != JobState::Running {
                    finished.push(job.clone());
                    break 'outer;
                }
            }
            if jobs.is_empty()
                || timeout.is_some_and(|t| {
                    num_traits::AsPrimitive::<u64>::as_(start.elapsed().as_millis()) >= t
                })
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    } else {
        for job in &jobs {
            if ip.wait_job(job, timeout) {
                finished.push(job.clone());
            }
        }
    }
    for job in finished {
        cx.write_object(Value::Instance(Arc::new(JobInstance { job })))?;
    }
    Ok(())
}

fn stop_job(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let values = job_values(cx);
    let names = bound_list(cx, "Name");
    let ids = bound_list(cx, "Id");
    let pass_through = flag(cx, "PassThru");
    let ip = interp_of(cx)?;
    let jobs = ip.select_jobs(&values, &ids, &names);
    for job in &jobs {
        ip.stop_job(job);
    }
    if pass_through {
        for job in jobs {
            cx.write_object(Value::Instance(Arc::new(JobInstance { job })))?;
        }
    }
    Ok(())
}

fn remove_job(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let values = job_values(cx);
    let names = bound_list(cx, "Name");
    let ids = bound_list(cx, "Id");
    let force = flag(cx, "Force");
    let ip = interp_of(cx)?;
    let jobs = ip.select_jobs(&values, &ids, &names);
    let mut refused = Vec::new();
    for job in jobs {
        if *job.state.lock() == JobState::Running {
            if force {
                ip.stop_job(&job);
            } else {
                refused.push(job.name.clone());
                continue;
            }
        }
        ip.remove_job(&job);
    }
    for name in refused {
        let error = RuntimeError::new(
            "System.InvalidOperationException",
            format!("The job '{name}' cannot be removed because the job is not in a finished state. Use the Force parameter to remove the job."),
        )
        .with_id("JobStillRunning")
        .with_category(ErrorCategory::InvalidOperation);
        cx.write_error(error)?;
    }
    Ok(())
}

impl JobState {
    pub(crate) fn name_text(self) -> String {
        match self {
            JobState::Running => "Running",
            JobState::Completed => "Completed",
            JobState::Failed => "Failed",
            JobState::Stopped => "Stopped",
        }
        .to_owned()
    }
}

// ---------------------------------------------------------------- modules

fn import_module(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let mut names = bound_texts(cx, "Name");
    names.extend(bound_texts(cx, "FullyQualifiedName"));
    if let Some(item) = cx.input() {
        let item = item.clone();
        names.push(cx.to_text(&item));
    }
    let options = ImportOptions {
        force: flag(cx, "Force"),
        global: flag(cx, "Global"),
        prefix: bound_text(cx, "Prefix"),
        functions: bound_texts(cx, "Function"),
        variables: bound_texts(cx, "Variable"),
        aliases: bound_texts(cx, "Alias"),
        cmdlets: bound_texts(cx, "Cmdlet"),
    };
    let minimum = bound_text(cx, "MinimumVersion");
    let maximum = bound_text(cx, "MaximumVersion");
    let required = bound_text(cx, "RequiredVersion");
    let pass_through = flag(cx, "PassThru");
    for name in names {
        let spec = ModuleSpec {
            name: name.clone(),
            required_version: required.clone(),
            minimum_version: minimum.clone(),
            maximum_version: maximum.clone(),
            guid: None,
        };
        let ip = interp_of(cx)?;
        let outcome = ip.import_module(&spec, &options);
        match outcome {
            Ok(info) => {
                if pass_through {
                    let functions = {
                        let modules = ip.shared.modules.lock();
                        modules
                            .iter()
                            .find(|m| m.info.name.eq_ignore_ascii_case(&info.name))
                            .map(|m| m.functions.clone())
                            .unwrap_or_default()
                    };
                    let object = ip.module_object(&info, &functions);
                    cx.write_object(object)?;
                }
            }
            Err(Flow::Error(error)) => {
                let mut error = *error;
                if error.target.is_none() {
                    error.target = Some(Value::from(name.as_str()));
                }
                cx.write_error(error)?;
            }
            Err(other) => return Err(flow_error(other)),
        }
    }
    Ok(())
}

fn remove_module(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let mut names = bound_texts(cx, "Name");
    if let Some(item) = cx.input() {
        let item = item.clone();
        let text = match &item {
            Value::Object(object) => match object.member("Name") {
                Some(PsMember::NoteProperty { value, .. }) => cx.to_text(&value),
                _ => cx.to_text(&item),
            },
            other => cx.to_text(other),
        };
        names.push(text);
    }
    for name in names {
        let ip = interp_of(cx)?;
        let loaded: Vec<String> = ip
            .shared
            .modules
            .lock()
            .iter()
            .map(|m| m.info.name.clone())
            .filter(|n| crate::operators::wildcard_match(&name, n, true))
            .collect();
        if loaded.is_empty() {
            let error = RuntimeError::new(
                "System.Management.Automation.RuntimeException",
                format!("No modules were removed. Verify that the specification of modules to remove '{name}' is correct and try again."),
            )
            .with_id("Modules_NoModulesRemoved")
            .with_category(ErrorCategory::ResourceUnavailable);
            cx.write_error(error)?;
            continue;
        }
        let ip = interp_of(cx)?;
        for module in loaded {
            ip.remove_module_named(&module);
        }
    }
    Ok(())
}

fn get_module(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let patterns = bound_texts(cx, "Name");
    let list_available = flag(cx, "ListAvailable");
    let ip = interp_of(cx)?;
    let mut objects = Vec::new();
    if list_available {
        if let Some(loader) = ip.shared.module_loader.clone() {
            let path = ip.env_get("PSModulePath").unwrap_or_default();
            for info in loader.list_available(&path, &patterns) {
                let functions = info.declared_commands.clone().unwrap_or_default();
                objects.push(ip.module_object(&info, &functions));
            }
        }
    } else {
        let loaded: Vec<crate::interp::LoadedModule> = ip.shared.modules.lock().clone();
        for module in loaded {
            if !patterns.is_empty()
                && !patterns
                    .iter()
                    .any(|p| crate::operators::wildcard_match(p, &module.info.name, true))
            {
                continue;
            }
            objects.push(ip.module_object(&module.info, &module.functions));
        }
    }
    for object in objects {
        cx.write_object(object)?;
    }
    Ok(())
}

fn export_module_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let mut functions = bound_texts(cx, "Function");
    functions.extend(bound_texts(cx, "Cmdlet"));
    let variables = bound_texts(cx, "Variable");
    let aliases = bound_texts(cx, "Alias");
    let ip = interp_of(cx)?;
    match ip.export_members(functions, variables, aliases) {
        Ok(()) => Ok(()),
        Err(Flow::Error(error)) => cx.write_error(*error),
        Err(other) => Err(flow_error(other)),
    }
}

fn new_module(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name =
        bound_text(cx, "Name").unwrap_or_else(|| format!("__DynamicModule_{}", std::process::id()));
    let Some(Value::ScriptBlock(block)) = cx.bound().get("ScriptBlock").cloned() else {
        return Err(RuntimeError::runtime("New-Module needs a script block."));
    };
    let args = bound_list(cx, "ArgumentList");
    let as_object = flag(cx, "AsCustomObject");
    let return_result = flag(cx, "ReturnResult");
    let ip = interp_of(cx)?;
    if return_result {
        let output = ip
            .invoke_script_block_values(&block, None, args)
            .map_err(flow_error)?;
        for value in output {
            cx.write_object(value)?;
        }
        return Ok(());
    }
    let options = ImportOptions {
        global: false,
        ..ImportOptions::default()
    };
    let info = ip
        .new_dynamic_module(&name, &block, args, &options)
        .map_err(flow_error)?;
    let functions = {
        let modules = ip.shared.modules.lock();
        modules
            .iter()
            .find(|m| m.info.name == info.name)
            .map(|m| m.functions.clone())
            .unwrap_or_default()
    };
    if as_object {
        let object = PsObject::custom();
        for function in &functions {
            if let Some(def) = ip.find_function(function) {
                object.set_member(PsMember::ScriptMethod {
                    name: function.clone(),
                    script: def.block,
                });
            }
        }
        return cx.write_object(Value::Object(Arc::new(object)));
    }
    let module = ip.module_object(&info, &functions);
    cx.write_object(module)
}

// ---------------------------------------------------------------- objects

const STANDARD_METHODS: &[(&str, &str)] = &[
    ("Equals", "bool Equals(System.Object obj)"),
    ("GetHashCode", "int GetHashCode()"),
    ("GetType", "type GetType()"),
    ("ToString", "string ToString()"),
];

fn get_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let items: Vec<Value> = match cx.input() {
        Some(item) => vec![item.clone()],
        None => bound_list(cx, "InputObject"),
    };
    let patterns = bound_texts(cx, "Name");
    let kinds: Vec<String> = bound_texts(cx, "MemberType")
        .iter()
        .flat_map(|text| {
            text.split(',')
                .map(|s| s.trim().to_ascii_lowercase())
                .collect::<Vec<_>>()
        })
        .collect();
    let want_static = flag(cx, "Static");
    let mut rows: Vec<(String, String, String, String)> = Vec::new();
    for item in items {
        let ip = interp_of(cx)?;
        let (type_name, members): (String, Vec<(String, crate::types::MemberInfo)>) = if want_static
        {
            match &item {
                Value::Type(ty) => (
                    ty.full_name().to_owned(),
                    ty.static_members()
                        .into_iter()
                        .map(|m| (m.kind.name().to_owned(), m))
                        .collect(),
                ),
                other => {
                    let ty = ip.type_of(other);
                    (
                        ty.as_ref()
                            .map(|t| t.full_name().to_owned())
                            .unwrap_or_default(),
                        ty.map(|t| t.static_members())
                            .unwrap_or_default()
                            .into_iter()
                            .map(|m| (m.kind.name().to_owned(), m))
                            .collect(),
                    )
                }
            }
        } else {
            let type_name = match &item {
                Value::Object(object) if object.is_custom() => {
                    object.type_names().first().cloned().unwrap_or_default()
                }
                other => other.type_name().unwrap_or_default(),
            };
            let mut members = crate::members::member_infos(ip, &item);
            for (name, definition) in STANDARD_METHODS {
                if !members
                    .iter()
                    .any(|(_, m)| m.name.eq_ignore_ascii_case(name))
                {
                    members.push((
                        "Method".to_owned(),
                        crate::types::MemberInfo::method(name, definition),
                    ));
                }
            }
            (type_name, members)
        };
        if rows.iter().any(|(t, _, _, _)| *t == type_name) {
            continue;
        }
        for (kind, member) in members {
            rows.push((
                type_name.clone(),
                member.name.clone(),
                kind,
                member.definition.clone(),
            ));
        }
    }
    rows.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| crate::value::fold_case(&a.1).cmp(&crate::value::fold_case(&b.1)))
    });
    for (type_name, name, kind, definition) in rows {
        if !patterns.is_empty()
            && !patterns
                .iter()
                .any(|p| crate::operators::wildcard_match(p, &name, true))
        {
            continue;
        }
        if !kinds.is_empty() {
            let lower = kind.to_ascii_lowercase();
            let accepted = kinds.iter().any(|k| {
                k == "all"
                    || *k == lower
                    || (k == "properties" && (lower.contains("property")))
                    || (k == "methods" && lower == "method")
            });
            if !accepted {
                continue;
            }
        }
        let object = PsObject::custom();
        object.insert_type_name("Microsoft.PowerShell.Commands.MemberDefinition");
        object.set_note("TypeName", Value::from(type_name));
        object.set_note("Name", Value::from(name));
        object.set_note("MemberType", Value::from(kind));
        object.set_note("Definition", Value::from(definition));
        cx.write_object(Value::Object(Arc::new(object)))?;
    }
    Ok(())
}

/// Builds the member that `Add-Member -MemberType` describes from the bound
/// parameters `Name`, `Value` and `SecondValue`.
///
/// `PropertySet` takes the names of the referenced properties as `Value`, a
/// single name or an array of names.
fn typed_member(cx: &mut dyn CmdletContext, kind: &str) -> Result<PsMember, RuntimeError> {
    let name = bound_text(cx, "Name").unwrap_or_default();
    let value = cx.bound().get("Value").cloned();
    let second = cx.bound().get("SecondValue").cloned();
    let block = |v: &Option<Value>| match v {
        Some(Value::ScriptBlock(block)) => Some(block.clone()),
        _ => None,
    };
    match kind.to_ascii_lowercase().as_str() {
        "noteproperty" => Ok(PsMember::NoteProperty {
            name,
            value: value.unwrap_or(Value::Null),
        }),
        "scriptproperty" => Ok(PsMember::ScriptProperty {
            name,
            getter: block(&value),
            setter: block(&second),
        }),
        "scriptmethod" => match block(&value) {
            Some(script) => Ok(PsMember::ScriptMethod { name, script }),
            None => Err(RuntimeError::runtime(
                "A ScriptMethod needs a script block as its value.",
            )),
        },
        "aliasproperty" => {
            let target = value.as_ref().map(|v| cx.to_text(v)).unwrap_or_default();
            let conversion_type = second.as_ref().map(|v| cx.to_text(v));
            Ok(PsMember::AliasProperty {
                name,
                target,
                conversion_type,
            })
        }
        "propertyset" => {
            let items = match value {
                Some(Value::Array(array)) => array.to_vec(),
                Some(Value::Null) | None => Vec::new(),
                Some(single) => vec![single],
            };
            let properties = items.iter().map(|item| cx.to_text(item)).collect();
            Ok(PsMember::PropertySet { name, properties })
        }
        other => Err(RuntimeError::runtime(format!(
            "The member type '{other}' is not supported by Danaco Nurt."
        ))),
    }
}

/// Collects the `NoteProperty` members that the parameters
/// `NotePropertyMembers` and `NotePropertyName` with `NotePropertyValue`
/// describe.
fn note_members(cx: &mut dyn CmdletContext) -> Vec<PsMember> {
    let mut members: Vec<PsMember> = Vec::new();
    if let Some(Value::Hashtable(table)) = cx.bound().get("NotePropertyMembers").cloned() {
        for (key, value) in table.entries() {
            members.push(PsMember::NoteProperty {
                name: cx.to_text(&key),
                value,
            });
        }
    }
    if let Some(name) = bound_text(cx, "NotePropertyName") {
        let value = cx
            .bound()
            .get("NotePropertyValue")
            .cloned()
            .unwrap_or(Value::Null);
        members.push(PsMember::NoteProperty { name, value });
    }
    members
}

/// Runs `Add-Member`: adds the members that the parameters describe to the
/// input object, replaces an existing member only with `-Force`, and writes
/// the object with `-PassThru`; a duplicate name is a non-terminating error.
fn add_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let target = match cx.input() {
        Some(item) => item.clone(),
        None => cx
            .bound()
            .get("InputObject")
            .cloned()
            .unwrap_or(Value::Null),
    };
    let force = flag(cx, "Force");
    let pass_through = flag(cx, "PassThru");
    let object = match &target {
        Value::Object(object) => object.clone(),
        other => {
            let names = other.type_name().into_iter().collect();
            Arc::new(PsObject::wrap(other.clone(), names))
        }
    };
    let mut members = note_members(cx);
    if let Some(kind) = bound_text(cx, "MemberType") {
        members.push(typed_member(cx, &kind)?);
    }
    if let Some(type_name) = bound_text(cx, "TypeName") {
        object.insert_type_name(&type_name);
    }
    for member in members {
        let name = member.name().to_owned();
        if force {
            object.set_member(member);
        } else if !object.add_member(member) {
            let error = RuntimeError::new(
                "System.InvalidOperationException",
                format!("Cannot add a member with the name \"{name}\" because a member with that name already exists. To overwrite the member anyway, add the Force parameter to your command."),
            )
            .with_id("MemberAlreadyExists")
            .with_category(ErrorCategory::InvalidOperation);
            return cx.write_error(error);
        }
    }
    if (pass_through || !matches!(target, Value::Object(_))) && pass_through {
        return cx.write_object(Value::Object(object));
    }
    Ok(())
}

/// Registers the jobs, modules and object cmdlets.
pub(crate) fn register_more(registry: &mut CommandRegistry, platform: Platform) {
    register_more_start_job(registry, platform);
    register_more_start_threadjob(registry, platform);
    register_more_import_module(registry, platform);
    register_more_remove_module(registry, platform);
    register_more_export_modulemember(registry, platform);
    register_more_get_member(registry, platform);
}

/// Performs the step of `register_more` that covers `Start-Job`.
fn register_more_start_job(registry: &mut CommandRegistry, platform: Platform) {
    const CORE: &str = "Microsoft.PowerShell.Core";
    add(
        registry,
        platform,
        info(
            "Start-Job",
            CORE,
            &["sajb"],
            vec![
                p("ScriptBlock", "scriptblock")
                    .position(0)
                    .mandatory()
                    .sets(&["ComputerName"]),
                p("FilePath", "string")
                    .mandatory()
                    .sets(&["FilePathComputerName"]),
                p("Name", "string"),
                p("ArgumentList", "object[]"),
                p("InitializationScript", "scriptblock"),
                p("WorkingDirectory", "string"),
                p("InputObject", "object").from_pipeline(),
            ],
            "Starts a PowerShell background job.",
        ),
        || only_process(start_job),
    );
}

/// Performs the step of `register_more` that covers `Start-ThreadJob`.
fn register_more_start_threadjob(registry: &mut CommandRegistry, platform: Platform) {
    const CORE: &str = "Microsoft.PowerShell.Core";
    add(
        registry,
        platform,
        info(
            "Start-ThreadJob",
            "ThreadJob",
            &[],
            vec![
                p("ScriptBlock", "scriptblock").position(0).mandatory(),
                p("Name", "string"),
                p("ArgumentList", "object[]"),
                p("InputObject", "object").from_pipeline(),
                p("ThrottleLimit", "int"),
                p("InitializationScript", "scriptblock"),
            ],
            "Creates background jobs similar to the Start-Job cmdlet.",
        ),
        || only_process(start_thread_job),
    );
    let job_selectors = || {
        vec![
            p("Job", "object[]").position(0).from_pipeline(),
            p("Name", "string[]"),
            p("Id", "int[]"),
        ]
    };
    let mut receive = job_selectors();
    receive.extend([sw("Keep"), sw("Wait"), sw("AutoRemoveJob")]);
    add(
        registry,
        platform,
        info(
            "Receive-Job",
            CORE,
            &["rcjb"],
            receive,
            "Gets the results of the PowerShell background jobs in the current session.",
        ),
        || only_process(receive_job),
    );
    let mut wait = job_selectors();
    wait.extend([sw("Any"), p("Timeout", "int"), sw("Force")]);
    add(
        registry,
        platform,
        info(
            "Wait-Job",
            CORE,
            &["wjb"],
            wait,
            "Waits until one or all of the PowerShell jobs running in the session are in a terminating state.",
        ),
        || only_process(wait_job),
    );
    add(
        registry,
        platform,
        info(
            "Get-Job",
            CORE,
            &["gjb"],
            vec![
                p("Name", "string[]").position(0),
                p("Id", "int[]"),
                p("State", "string"),
                p("HasMoreData", "bool"),
            ],
            "Gets PowerShell background jobs that are running in the current session.",
        ),
        || only_process(get_job),
    );
    let mut remove = job_selectors();
    remove.push(sw("Force"));
    add(
        registry,
        platform,
        info(
            "Remove-Job",
            CORE,
            &["rjb"],
            remove,
            "Deletes a PowerShell background job.",
        ),
        || only_process(remove_job),
    );
    let mut stop = job_selectors();
    stop.push(sw("PassThru"));
    add(
        registry,
        platform,
        info(
            "Stop-Job",
            CORE,
            &["spjb"],
            stop,
            "Stops a PowerShell background job.",
        ),
        || only_process(stop_job),
    );
}

/// Performs the step of `register_more` that covers `Import-Module`.
fn register_more_import_module(registry: &mut CommandRegistry, platform: Platform) {
    const CORE: &str = "Microsoft.PowerShell.Core";
    add(
        registry,
        platform,
        info(
            "Import-Module",
            CORE,
            &["ipmo"],
            vec![
                p("Name", "string[]").position(0).from_pipeline(),
                p("FullyQualifiedName", "object[]"),
                sw("Global"),
                p("Prefix", "string"),
                p("Function", "string[]"),
                p("Cmdlet", "string[]"),
                p("Variable", "string[]"),
                p("Alias", "string[]"),
                sw("Force"),
                sw("PassThru"),
                p("MinimumVersion", "string"),
                p("MaximumVersion", "string"),
                p("RequiredVersion", "string"),
                sw("DisableNameChecking"),
                p("ArgumentList", "object[]"),
                p("Scope", "string"),
            ],
            "Adds modules to the current session.",
        ),
        || only_process(import_module),
    );
}

/// Performs the step of `register_more` that covers `Remove-Module`.
fn register_more_remove_module(registry: &mut CommandRegistry, platform: Platform) {
    const CORE: &str = "Microsoft.PowerShell.Core";
    add(
        registry,
        platform,
        info(
            "Remove-Module",
            CORE,
            &["rmo"],
            vec![
                p("Name", "string[]")
                    .position(0)
                    .from_pipeline()
                    .from_property(),
                sw("Force"),
            ],
            "Removes modules from the current session.",
        ),
        || only_process(remove_module),
    );
    add(
        registry,
        platform,
        info(
            "Get-Module",
            CORE,
            &["gmo"],
            vec![
                p("Name", "string[]").position(0),
                sw("ListAvailable"),
                sw("All"),
                sw("Refresh"),
                p("PSEdition", "string"),
            ],
            "Lists the modules that are imported in the current session or that can be imported from the PSModulePath.",
        ),
        || only_process(get_module),
    );
}

/// Performs the step of `register_more` that covers `Export-ModuleMember`.
fn register_more_export_modulemember(registry: &mut CommandRegistry, platform: Platform) {
    const CORE: &str = "Microsoft.PowerShell.Core";
    add(
        registry,
        platform,
        info(
            "Export-ModuleMember",
            CORE,
            &[],
            vec![
                p("Function", "string[]").position(0),
                p("Cmdlet", "string[]"),
                p("Variable", "string[]"),
                p("Alias", "string[]"),
            ],
            "Specifies the module members that are exported.",
        ),
        || only_process(export_module_member),
    );
    add(
        registry,
        platform,
        info(
            "New-Module",
            CORE,
            &[],
            vec![
                p("Name", "string").position(0),
                p("ScriptBlock", "scriptblock").position(1).mandatory(),
                p("Function", "string[]"),
                p("Cmdlet", "string[]"),
                sw("ReturnResult"),
                sw("AsCustomObject"),
                p("ArgumentList", "object[]"),
            ],
            "Creates a new dynamic module that exists only in memory.",
        ),
        || only_process(new_module),
    );
}

/// Performs the step of `register_more` that covers `Get-Member`.
fn register_more_get_member(registry: &mut CommandRegistry, platform: Platform) {
    const UTILITY: &str = "Microsoft.PowerShell.Utility";
    add(
        registry,
        platform,
        info(
            "Get-Member",
            UTILITY,
            &["gm"],
            vec![
                p("InputObject", "object").from_pipeline(),
                p("Name", "string[]").position(0),
                p("MemberType", "string[]"),
                p("View", "string"),
                sw("Static"),
                sw("Force"),
            ],
            "Gets the properties and methods of objects.",
        ),
        || only_process(get_member),
    );
    add(
        registry,
        platform,
        info(
            "Add-Member",
            UTILITY,
            &[],
            vec![
                p("InputObject", "object").from_pipeline(),
                p("MemberType", "string").position(0).sets(&["TypeNameSet"]),
                p("Name", "string").position(1),
                p("Value", "object").position(2),
                p("SecondValue", "object").position(3),
                p("TypeName", "string"),
                sw("Force"),
                sw("PassThru"),
                p("NotePropertyName", "string"),
                p("NotePropertyValue", "object"),
                p("NotePropertyMembers", "hashtable"),
            ],
            "Adds custom properties and methods to an instance of a PowerShell object.",
        ),
        || only_process(add_member),
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
