// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::management::processes
// Responsibility:   Process and service cmdlets: Get-Process, Stop-Process, Wait-Process, Start-Process and the service cmdlets.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Process and service cmdlets.
//!
//! `Get-Process` runs `processes`; `Stop-Process` runs
//! `processes pid: N |> stop signal: kill`; `Start-Process` runs `run` (in the
//! background unless `-Wait`); the service cmdlets run `services` and the
//! stages `start`, `stop`, `restart`, `enable` and `disable`. The engine has
//! no commands to suspend, create or remove a service, so the matching
//! cmdlets report that.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, HostStream, Platform, PsMember, RuntimeError,
    Value,
};

use crate::objects::{leaf_of, process_object, service_object};
use crate::program::Prog;
use crate::support::{
    Args, Flow, Run, Spec, bad_value, input_object, ji64, jstr, nothing, p, run_change, run_nurt,
    sw, unsupported,
};
use crate::utility::content::write_text;
use crate::values::{get_member, has_wildcard, num_i64, wildcard_match};

const MODULE: &str = "Microsoft.PowerShell.Management";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_get_process(registry, platform);
    register_wait_process(registry, platform);
    register_get_service(registry, platform);
    register_stop_service(registry, platform);
    register_resume_service(registry, platform);
    register_new_service(registry, platform);
}

/// Performs the step of `register` that covers `Get-Process`.
fn register_get_process(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-Process",
        MODULE,
        "Gets the processes that are running on the local computer.",
    )
    .aliases(&["gps", "ps"])
    .params(vec![
        p("Name", "string[]")
            .position(0)
            .from_property()
            .aliases(&["ProcessName"]),
        p("Id", "int[]").aliases(&["PID"]).from_property(),
        input_object(),
        sw("IncludeUserName"),
        sw("FileVersionInfo"),
        sw("Module"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), get_process_step, nothing)
    });

    Spec::new(
        "Stop-Process",
        MODULE,
        "Stops one or more running processes.",
    )
    .aliases(&["kill", "spps"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        p("Name", "string[]")
            .mandatory()
            .from_property()
            .aliases(&["ProcessName"])
            .sets(&["Name"]),
        p("Id", "int[]")
            .position(0)
            .mandatory()
            .from_property()
            .sets(&["Id"]),
        input_object().mandatory().sets(&["InputObject"]),
        sw("PassThru"),
        sw("Force"),
    ])
    .default_set("Id")
    .add(registry, platform, || {
        Flow::boxed((), stop_process_step, nothing)
    });
}

/// Performs the step of `register` that covers `Wait-Process`.
fn register_wait_process(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Wait-Process",
        MODULE,
        "Waits for the processes to be stopped before accepting more input.",
    )
    .params(vec![
        p("Name", "string[]")
            .position(0)
            .from_property()
            .aliases(&["ProcessName"]),
        p("Id", "int[]").from_property().aliases(&["PID"]),
        input_object(),
        p("Timeout", "int").position(1).aliases(&["TimeoutSec"]),
    ])
    .add(registry, platform, || {
        Flow::boxed((), wait_process_step, nothing)
    });

    Spec::new(
        "Start-Process",
        MODULE,
        "Starts one or more processes on the local computer.",
    )
    .aliases(&["saps", "start"])
    .params(vec![
        p("FilePath", "string")
            .position(0)
            .mandatory()
            .aliases(&["PSPath", "Path"]),
        p("ArgumentList", "string[]").position(1).aliases(&["Args"]),
        p("Credential", "object"),
        p("WorkingDirectory", "string"),
        sw("LoadUserProfile"),
        sw("NoNewWindow"),
        sw("PassThru"),
        p("RedirectStandardError", "string"),
        p("RedirectStandardInput", "string"),
        p("RedirectStandardOutput", "string"),
        sw("UseNewEnvironment"),
        p("Environment", "hashtable"),
        sw("Wait"),
        p("WindowStyle", "string"),
        p("Verb", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), start_process_step, nothing)
    });
}

/// Performs the step of `register` that covers `Get-Service`.
fn register_get_service(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("Get-Service", MODULE, "Gets the services on the computer.")
        .aliases(&["gsv"])
        .params(vec![
            p("Name", "string[]")
                .position(0)
                .from_pipeline()
                .from_property()
                .aliases(&["ServiceName"]),
            p("DependentServices", "switch").aliases(&["DS"]),
            p("RequiredServices", "switch").aliases(&["RS"]),
            p("DisplayName", "string[]"),
            p("Include", "string[]"),
            p("Exclude", "string[]"),
            input_object(),
        ])
        .add(registry, platform, || {
            Flow::boxed((), get_service_step, nothing)
        });

    Spec::new(
        "Start-Service",
        MODULE,
        "Starts one or more stopped services.",
    )
    .aliases(&["sasv"])
    .should_process(ConfirmImpact::Medium)
    .params(service_change_params())
    .add(registry, platform, || {
        Flow::boxed((), start_service_step, nothing)
    });
}

/// Performs the step of `register` that covers `Stop-Service`.
fn register_stop_service(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Stop-Service",
        MODULE,
        "Stops one or more running services.",
    )
    .aliases(&["spsv"])
    .should_process(ConfirmImpact::Medium)
    .params(service_change_params())
    .add(registry, platform, || {
        Flow::boxed((), stop_service_step, nothing)
    });

    Spec::new(
        "Restart-Service",
        MODULE,
        "Stops and then starts one or more services.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(service_change_params())
    .add(registry, platform, || {
        Flow::boxed((), restart_service_step, nothing)
    });

    Spec::new(
        "Suspend-Service",
        MODULE,
        "Suspends one or more running services.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(service_change_params())
    .add(registry, platform, || {
        Flow::boxed((), suspend_service_step, nothing)
    });
}

/// Performs the step of `register` that covers `Resume-Service`.
fn register_resume_service(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Resume-Service",
        MODULE,
        "Resumes one or more suspended services.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(service_change_params())
    .add(registry, platform, || {
        Flow::boxed((), resume_service_step, nothing)
    });

    Spec::new(
        "Set-Service",
        MODULE,
        "Starts, stops, and suspends a service, and changes its properties.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        p("Name", "string")
            .position(0)
            .mandatory()
            .from_property()
            .aliases(&["ServiceName", "SN"]),
        p("DisplayName", "string"),
        p("Description", "string"),
        p("StartupType", "string").aliases(&["StartMode"]).one_of(&[
            "Automatic",
            "Manual",
            "Disabled",
            "AutomaticDelayedStart",
            "Boot",
            "System",
        ]),
        p("Status", "string").one_of(&["Running", "Stopped", "Paused"]),
        sw("PassThru"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), set_service_step, nothing)
    });
}

/// Performs the step of `register` that covers `New-Service`.
fn register_new_service(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("New-Service", MODULE, "Creates a new Windows service.")
        .should_process(ConfirmImpact::Medium)
        .params(vec![
            p("Name", "string").position(0).mandatory(),
            p("BinaryPathName", "string").position(1).mandatory(),
            p("DisplayName", "string"),
            p("Description", "string"),
            p("StartupType", "string"),
            p("Credential", "object"),
            p("DependsOn", "string[]"),
        ])
        .add(registry, platform, || {
            Flow::boxed((), new_service_step, nothing)
        });

    Spec::new("Remove-Service", MODULE, "Removes a Windows service.")
        .should_process(ConfirmImpact::High)
        .params(vec![
            p("Name", "string").position(0).mandatory().from_property(),
            input_object(),
        ])
        .add(registry, platform, || {
            Flow::boxed((), remove_service_step, nothing)
        });
}

/// Returns the parameters of the cmdlets that change services.
fn service_change_params() -> Vec<nurt_ps_runtime::ParameterSpec> {
    vec![
        p("Name", "string[]")
            .position(0)
            .from_pipeline()
            .from_property()
            .aliases(&["ServiceName"]),
        p("DisplayName", "string[]"),
        p("InputObject", "object[]").from_pipeline(),
        sw("PassThru"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        sw("Force"),
        sw("NoWait"),
    ]
}

// ---------------------------------------------------------------- processes

/// Builds the error for the process that was not found.
fn not_found_process(text: &str, is_id: bool) -> RuntimeError {
    let message = if is_id {
        format!("Cannot find a process with the process identifier {text}.")
    } else {
        format!(
            "Cannot find a process with the name \"{text}\". Verify the process name and call the cmdlet again."
        )
    };
    RuntimeError::new(
        "Microsoft.PowerShell.Commands.ProcessCommandException",
        message,
    )
    .with_id(if is_id {
        "NoProcessFoundForGivenId,Microsoft.PowerShell.Commands.GetProcessCommand"
    } else {
        "NoProcessFoundForGivenName,Microsoft.PowerShell.Commands.GetProcessCommand"
    })
    .with_category(ErrorCategory::ObjectNotFound)
    .with_target(Value::from(text))
}

/// The process records for names and identifiers; reports the ones that
/// match nothing as non-terminating errors.
fn query_processes(
    cx: &mut dyn CmdletContext,
    names: &[String],
    ids: &[i64],
) -> Result<Vec<serde_json::Value>, RuntimeError> {
    let mut found: Vec<serde_json::Value> = Vec::new();
    let mut seen: Vec<i64> = Vec::new();
    let mut add = |records: Vec<serde_json::Value>, found: &mut Vec<serde_json::Value>| {
        let mut added = 0;
        for record in records {
            let pid = ji64(&record, "pid").unwrap_or(-1);
            if !seen.contains(&pid) {
                seen.push(pid);
                found.push(record);
            }
            added += 1;
        }
        added
    };
    if names.is_empty() && ids.is_empty() {
        let result = run_nurt(cx, &Prog::new("processes").text(), false)?;
        add(result.records, &mut found);
        return Ok(found);
    }
    for id in ids {
        let program = Prog::new("processes").opt_int("pid", *id);
        let result = run_nurt(cx, &program.text(), false)?;
        if add(result.records, &mut found) == 0 {
            cx.write_error(not_found_process(&id.to_string(), true))?;
        }
    }
    for name in names {
        let records = if has_wildcard(name) {
            run_nurt(cx, &Prog::new("processes").text(), false)?
                .records
                .into_iter()
                .filter(|record| wildcard_match(name, &jstr(record, "name").unwrap_or_default()))
                .collect()
        } else {
            run_nurt(cx, &Prog::new("processes").opt("name", name).text(), false)?
                .records
                .into_iter()
                .filter(|record| {
                    jstr(record, "name")
                        .map(|found| found.eq_ignore_ascii_case(name))
                        .unwrap_or(false)
                })
                .collect()
        };
        if add(records, &mut found) == 0 {
            cx.write_error(not_found_process(name, false))?;
        }
    }
    Ok(found)
}

/// Returns the identifiers of the processes selected by the arguments.
fn process_ids(cx: &mut dyn CmdletContext, args: &Args) -> Result<Vec<i64>, RuntimeError> {
    let mut ids: Vec<i64> = args.items("Id").iter().filter_map(num_i64).collect();
    for item in args.items("InputObject") {
        if let Some(value) = get_member(cx, &item, "Id")?
            && let Some(id) = num_i64(&value)
        {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// Implements the Get-Process cmdlet.
fn get_process_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let names = args.texts(cx, "Name");
    let ids = process_ids(cx, args)?;
    for record in query_processes(cx, &names, &ids)? {
        cx.write_object(process_object(&record))?;
    }
    Ok(())
}

/// Implements the Stop-Process cmdlet.
fn stop_process_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let names = args.texts(cx, "Name");
    let ids = process_ids(cx, args)?;
    for record in query_processes(cx, &names, &ids)? {
        let pid = ji64(&record, "pid").unwrap_or(0);
        let name = jstr(&record, "name").unwrap_or_default();
        let program = Prog::new("processes")
            .opt_int("pid", pid)
            .pipe(Prog::new("stop").opt_raw("signal", "kill"));
        let shown = format!("{name} ({pid})");
        let result = run_change(cx, &shown, "Stop-Process", &program.text())?;
        if result.is_some() && !cx.what_if() && args.flag("PassThru") {
            cx.write_object(process_object(&record))?;
        }
    }
    Ok(())
}

/// Implements the Wait-Process cmdlet.
fn wait_process_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let names = args.texts(cx, "Name");
    let ids = process_ids(cx, args)?;
    let limit = args.int("Timeout").filter(|seconds| *seconds >= 0);
    let mut waited_ms: i64 = 0;
    loop {
        let alive = query_processes(cx, &names, &ids)?;
        if alive.is_empty() || cx.stopping() {
            return Ok(());
        }
        if let Some(seconds) = limit
            && waited_ms >= seconds * 1000
        {
            return Err(RuntimeError::new(
                "System.TimeoutException",
                "The timeout expired before the processes exited.",
            )
            .with_id("ProcessNotTerminated,Microsoft.PowerShell.Commands.WaitProcessCommand")
            .with_category(ErrorCategory::OperationTimeout));
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
        waited_ms += 250;
    }
}

/// Splits one argument string into words, honouring double and single
/// quotes.
pub(crate) fn split_arguments(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for character in text.chars() {
        match quote {
            Some(open) => {
                if character == open {
                    quote = None;
                } else {
                    current.push(character);
                }
            }
            None => {
                if character == '"' || character == '\'' {
                    quote = Some(character);
                    started = true;
                } else if character.is_whitespace() {
                    if started || !current.is_empty() {
                        words.push(std::mem::take(&mut current));
                        started = false;
                    }
                } else {
                    current.push(character);
                }
            }
        }
    }
    if started || !current.is_empty() {
        words.push(current);
    }
    words
}

/// Implements the Start-Process cmdlet.
fn start_process_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let file = args.text(cx, "FilePath").unwrap_or_default();
    let mut command: Vec<String> = vec![file.clone()];
    let list = args.texts(cx, "ArgumentList");
    if let [single] = list.as_slice() {
        command.extend(split_arguments(single));
    } else {
        command.extend(list);
    }
    let redirect_out = args.text(cx, "RedirectStandardOutput");
    let redirect_err = args.text(cx, "RedirectStandardError");
    let redirect_in = args.text(cx, "RedirectStandardInput");
    let wait = args.flag("Wait") || redirect_out.is_some() || redirect_err.is_some();
    let mut program = Prog::new("run").args(&command);
    if let Some(directory) = args.text(cx, "WorkingDirectory") {
        let absolute = cx.resolve_path(&directory).to_string_lossy().into_owned();
        program = program.opt("cwd", &absolute);
    }
    if let Some(Value::Hashtable(table)) = args.value("Environment") {
        let mut entries: Vec<(String, String)> = Vec::new();
        for (key, stored) in table.entries() {
            let name = cx.to_text(&key);
            let text = cx.to_text(&stored);
            entries.push((name, text));
        }
        program = program.opt_map("env", &entries);
    }
    if args.flag("UseNewEnvironment") {
        program = program.opt_raw("inherit_env", "none");
    }
    if let Some(path) = redirect_in {
        let absolute = cx.resolve_path(&path).to_string_lossy().into_owned();
        program = program.opt("stdin", &absolute);
    }
    program = if wait {
        program.opt_raw("wait", "forever")
    } else {
        program.opt_bool("background", true)
    };
    let elevated = args
        .text(cx, "Verb")
        .is_some_and(|verb| verb.eq_ignore_ascii_case("RunAs"));
    if elevated {
        program = program.opt_raw("privilege", "elevated");
    }
    let result = run_nurt(cx, &program.text(), false)?;
    let record = result
        .records
        .first()
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let stdout = result.stdout.clone().unwrap_or_default();
    let stderr = result.stderr.clone().unwrap_or_default();
    if let Some(path) = redirect_out {
        let absolute = cx.resolve_path(&path).to_string_lossy().into_owned();
        write_text(
            cx,
            &absolute,
            &stdout,
            "overwrite",
            None,
            "Redirect Standard Output",
        )?;
    } else if args.flag("NoNewWindow") && wait && !stdout.is_empty() {
        cx.host().write(HostStream::Output, &stdout);
    }
    if let Some(path) = redirect_err {
        let absolute = cx.resolve_path(&path).to_string_lossy().into_owned();
        write_text(
            cx,
            &absolute,
            &stderr,
            "overwrite",
            None,
            "Redirect Standard Error",
        )?;
    } else if args.flag("NoNewWindow") && wait && !stderr.is_empty() {
        cx.host().write(HostStream::Error, &stderr);
    }
    if args.flag("PassThru") {
        let pid = ji64(&record, "pid").unwrap_or(0);
        let synthetic = serde_json::json!({
            "pid": pid,
            "name": leaf_of(&file),
            "state": if wait { "zombie" } else { "running" },
        });
        let object = process_object(&synthetic);
        if let (Value::Object(shared), Some(code)) = (&object, result.exit_code) {
            shared.set_member(PsMember::NoteProperty {
                name: "ExitCode".to_owned(),
                value: Value::Int32(code),
            });
        }
        cx.write_object(object)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- services

/// Builds the error for the service that was not found.
fn service_not_found(name: &str, display: bool) -> RuntimeError {
    let message = if display {
        format!("Cannot find any service with display name '{name}'.")
    } else {
        format!("Cannot find any service with service name '{name}'.")
    };
    RuntimeError::new(
        "Microsoft.PowerShell.Commands.ServiceCommandException",
        message,
    )
    .with_id("NoServiceFoundForGivenName,Microsoft.PowerShell.Commands.GetServiceCommand")
    .with_category(ErrorCategory::ObjectNotFound)
    .with_target(Value::from(name))
}

/// Returns the records of the services selected by the arguments.
fn query_services(
    cx: &mut dyn CmdletContext,
    args: &Args,
) -> Result<Vec<serde_json::Value>, RuntimeError> {
    let mut names = args.texts(cx, "Name");
    for item in args.items("InputObject") {
        match get_member(cx, &item, "Name")? {
            Some(value) => names.push(cx.to_text(&value)),
            None => names.push(cx.to_text(&item)),
        }
    }
    let displays = args.texts(cx, "DisplayName");
    let include = args.texts(cx, "Include");
    let exclude = args.texts(cx, "Exclude");
    let mut all: Option<Vec<serde_json::Value>> = None;
    let mut found: Vec<serde_json::Value> = Vec::new();
    let push = |record: serde_json::Value, found: &mut Vec<serde_json::Value>| {
        let name = jstr(&record, "name").unwrap_or_default();
        if !found
            .iter()
            .any(|existing| jstr(existing, "name").as_deref() == Some(name.as_str()))
        {
            found.push(record);
        }
    };
    if names.is_empty() && displays.is_empty() {
        let result = run_nurt(cx, &Prog::new("services").text(), false)?;
        for record in result.records {
            push(record, &mut found);
        }
    }
    for name in &names {
        if has_wildcard(name) {
            if all.is_none() {
                all = Some(run_nurt(cx, &Prog::new("services").text(), false)?.records);
            }
            let mut any = false;
            for record in all.clone().unwrap_or_default() {
                if wildcard_match(name, &jstr(&record, "name").unwrap_or_default()) {
                    any = true;
                    push(record, &mut found);
                }
            }
            if !any {
                cx.write_error(service_not_found(name, false))?;
            }
        } else {
            let result = run_nurt(cx, &Prog::new("services").opt("name", name).text(), false)?;
            let mut any = false;
            for record in result.records {
                if jstr(&record, "name")
                    .map(|found| found.eq_ignore_ascii_case(name))
                    .unwrap_or(false)
                {
                    any = true;
                    push(record, &mut found);
                }
            }
            if !any {
                cx.write_error(service_not_found(name, false))?;
            }
        }
    }
    for display in &displays {
        if all.is_none() {
            all = Some(run_nurt(cx, &Prog::new("services").text(), false)?.records);
        }
        let mut any = false;
        for record in all.clone().unwrap_or_default() {
            let shown = jstr(&record, "display_name")
                .unwrap_or_else(|| jstr(&record, "name").unwrap_or_default());
            if wildcard_match(display, &shown) {
                any = true;
                push(record, &mut found);
            }
        }
        if !any {
            cx.write_error(service_not_found(display, true))?;
        }
    }
    found.retain(|record| {
        let name = jstr(record, "name").unwrap_or_default();
        crate::management::common::passes(&name, &include, &exclude)
    });
    found.sort_by_key(|record| {
        jstr(record, "display_name")
            .unwrap_or_else(|| jstr(record, "name").unwrap_or_default())
            .to_lowercase()
    });
    Ok(found)
}

/// Implements the Get-Service cmdlet.
fn get_service_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    for record in query_services(cx, args)? {
        cx.write_object(service_object(&record))?;
    }
    Ok(())
}

/// Changes the state of the selected services.
fn change_services(cx: &mut dyn CmdletContext, args: &Args, stages: &[&str], action: &str) -> Run {
    for record in query_services(cx, args)? {
        let name = jstr(&record, "name").unwrap_or_default();
        let display = jstr(&record, "display_name").unwrap_or_else(|| name.clone());
        let mut program = Prog::new("services").opt("name", &name);
        for stage in stages {
            program = program.pipe(Prog::new(stage));
        }
        let shown = format!("{display} ({name})");
        let result = run_change(cx, &shown, action, &program.text())?;
        if result.is_some() && !cx.what_if() && args.flag("PassThru") {
            let again = run_nurt(cx, &Prog::new("services").opt("name", &name).text(), false)?;
            if let Some(updated) = again.records.into_iter().next() {
                cx.write_object(service_object(&updated))?;
            }
        }
    }
    Ok(())
}

/// Implements the Start-Service cmdlet.
fn start_service_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    change_services(cx, args, &["start"], "Start-Service")
}

/// Implements the Stop-Service cmdlet.
fn stop_service_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    change_services(cx, args, &["stop"], "Stop-Service")
}

/// Implements the Restart-Service cmdlet.
fn restart_service_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    change_services(cx, args, &["restart"], "Restart-Service")
}

/// Implements the Suspend-Service cmdlet.
fn suspend_service_step(_state: &mut (), _cx: &mut dyn CmdletContext, _args: &Args) -> Run {
    Err(unsupported(
        "Suspending a service (the engine has no command for it)",
    ))
}

/// Implements the Resume-Service cmdlet.
fn resume_service_step(_state: &mut (), _cx: &mut dyn CmdletContext, _args: &Args) -> Run {
    Err(unsupported(
        "Resuming a service (the engine has no command for it)",
    ))
}

/// Implements the New-Service cmdlet.
fn new_service_step(_state: &mut (), _cx: &mut dyn CmdletContext, _args: &Args) -> Run {
    Err(unsupported(
        "Creating a service (the engine has no command for it)",
    ))
}

/// Implements the Remove-Service cmdlet.
fn remove_service_step(_state: &mut (), _cx: &mut dyn CmdletContext, _args: &Args) -> Run {
    Err(unsupported(
        "Removing a service (the engine has no command for it)",
    ))
}

/// Implements the Set-Service cmdlet.
fn set_service_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if args.has("DisplayName") || args.has("Description") {
        return Err(unsupported(
            "Changing the display name or the description of a service",
        ));
    }
    let Some(name) = args.text(cx, "Name") else {
        return Ok(());
    };
    let mut stages: Vec<&str> = Vec::new();
    if let Some(startup) = args.text(cx, "StartupType") {
        match startup.to_ascii_lowercase().as_str() {
            "automatic" | "automaticdelayedstart" | "boot" | "system" => stages.push("enable"),
            "disabled" => stages.push("disable"),
            "manual" => {
                return Err(unsupported(
                    "The startup type Manual (the engine only enables or disables a service)",
                ));
            }
            other => return Err(bad_value("StartupType", other)),
        }
    }
    if let Some(status) = args.text(cx, "Status") {
        match status.to_ascii_lowercase().as_str() {
            "running" => stages.push("start"),
            "stopped" => stages.push("stop"),
            "paused" => {
                return Err(unsupported(
                    "Pausing a service (the engine has no command for it)",
                ));
            }
            other => return Err(bad_value("Status", other)),
        }
    }
    for stage in stages {
        let program = Prog::new("services")
            .opt("name", &name)
            .pipe(Prog::new(stage));
        run_change(cx, &name, "Set-Service", &program.text())?;
    }
    if args.flag("PassThru") && !cx.what_if() {
        let again = run_nurt(cx, &Prog::new("services").opt("name", &name).text(), false)?;
        if let Some(updated) = again.records.into_iter().next() {
            cx.write_object(service_object(&updated))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::split_arguments;

    /// Covers the case: argument strings split on blanks and quotes.
    #[test]
    fn argument_strings_split_on_blanks_and_quotes() {
        assert_eq!(split_arguments("a b  c"), vec!["a", "b", "c"]);
        assert_eq!(
            split_arguments("-m \"two words\" x"),
            vec!["-m", "two words", "x"]
        );
        assert_eq!(split_arguments("'a b' c"), vec!["a b", "c"]);
        assert!(split_arguments("   ").is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
