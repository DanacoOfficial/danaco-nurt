// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::scheduled_tasks
// Responsibility:   The cmdlets of the ScheduledTasks module on the schedule.* commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of the `ScheduledTasks` module on the `schedule.*` commands.
//!
//! `New-ScheduledTaskAction`, `New-ScheduledTaskTrigger`,
//! `New-ScheduledTaskPrincipal` and `New-ScheduledTaskSettingsSet` build
//! objects in the interpreter; `Register-ScheduledTask` folds them into one
//! `schedule.create`. The identifier of a schedule of Nurt is `s1`, `s2`, …;
//! the name of a task is the `label` of the schedule, so the cmdlets that act
//! on a task by name read `schedule.list` first and act on the identifier.
//! On Windows `Get-ScheduledTask` also lists the tasks of the Task Scheduler
//! of the system through `windows.cim` (`MSFT_ScheduledTask`).

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Field, Kind, Prog, add_all, change, civil_from_ticks, duration_seconds, elements, emit,
    emit_matching, execute, f, flag, flat, int, invalid_parameters, iso_duration, iso_time, list,
    object_cim, p, property, raw, record_text, records, shape_cim, split_command_line, sw, text,
    type_names_of, value_text,
};

const NAMESPACE: &str = "Root/Microsoft/Windows/TaskScheduler";

const TASK_STATES: &[(&str, &str)] = &[
    ("active", "Ready"),
    ("paused", "Disabled"),
    ("completed", "Ready"),
    ("expired", "Disabled"),
    ("running", "Running"),
];

const TASK_FIELDS: &[Field] = &[
    f("TaskName", &["label", "name", "id"], Kind::Text),
    f("TaskPath", &[], Kind::Const("\\")),
    f("State", &["state"], Kind::Map(TASK_STATES)),
    f("Actions", &["action"], Kind::Raw),
    f("Triggers", &["trigger"], Kind::Raw),
    f("Description", &["description"], Kind::Text),
];

/// The `State` of `MSFT_ScheduledTask` (enumeration `StateEnum`).
const SYSTEM_TASK_STATES: &[(&str, &str)] = &[
    ("0", "Unknown"),
    ("1", "Disabled"),
    ("2", "Queued"),
    ("3", "Ready"),
    ("4", "Running"),
];

/// The task of the Task Scheduler of Windows, as `windows.cim` reports it.
const SYSTEM_TASK_FIELDS: &[Field] = &[
    f("TaskName", &["TaskName"], Kind::Text),
    f("TaskPath", &["TaskPath"], Kind::Text),
    f("State", &["State"], Kind::Map(SYSTEM_TASK_STATES)),
    f("Actions", &["Actions"], Kind::Raw),
    f("Triggers", &["Triggers"], Kind::Raw),
    f("Description", &["Description"], Kind::Text),
];

const INFO_FIELDS: &[Field] = &[
    f("LastRunTime", &["last_run"], Kind::Text),
    f("LastTaskResult", &["last_result"], Kind::Raw),
    f("NextRunTime", &["next_run"], Kind::Text),
    f("NumberOfMissedRuns", &[], Kind::Const("0")),
    f("TaskName", &["label", "name", "id"], Kind::Text),
    f("TaskPath", &[], Kind::Const("\\")),
];

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "ScheduledTasks";
    let by_name = || {
        vec![
            p("TaskName", "string[]").position(0).from_property(),
            p("TaskPath", "string[]").position(1).from_property(),
            p("InputObject", "object").from_pipeline(),
        ]
    };
    let defs = vec![
        Def::new(
            "Get-ScheduledTask",
            MODULE,
            "Gets the task definitions registered on the computer.",
            get_scheduled_task,
        )
        .params(vec![
            p("TaskName", "string[]").position(0).from_property(),
            p("TaskPath", "string[]").position(1).from_property(),
        ])
        .output(&["Microsoft.Management.Infrastructure.CimInstance#MSFT_ScheduledTask"]),
        Def::new(
            "Get-ScheduledTaskInfo",
            MODULE,
            "Gets the run information of a scheduled task.",
            get_scheduled_task_info,
        )
        .params(by_name()),
        Def::new(
            "Register-ScheduledTask",
            MODULE,
            "Registers a scheduled task definition on a local computer.",
            register_scheduled_task,
        )
        .params(vec![
            p("TaskName", "string").position(0).mandatory(),
            p("Action", "object[]").position(1).from_property(),
            p("Trigger", "object[]").position(2).from_property(),
            p("Settings", "object").from_property(),
            p("Principal", "object").from_property(),
            p("Description", "string"),
            p("TaskPath", "string"),
            p("User", "string"),
            p("RunLevel", "string"),
            sw("Force"),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Unregister-ScheduledTask",
            MODULE,
            "Unregisters a scheduled task.",
            unregister_scheduled_task,
        )
        .params(vec![
            p("TaskName", "string[]").position(0).from_property(),
            p("TaskPath", "string[]").position(1).from_property(),
            p("InputObject", "object").from_pipeline(),
        ])
        .changes(ConfirmImpact::High),
        Def::new(
            "Start-ScheduledTask",
            MODULE,
            "Starts one or more instances of a scheduled task.",
            start_scheduled_task,
        )
        .params(by_name())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Enable-ScheduledTask",
            MODULE,
            "Enables a scheduled task.",
            enable_scheduled_task,
        )
        .params(by_name())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Disable-ScheduledTask",
            MODULE,
            "Disables a scheduled task.",
            disable_scheduled_task,
        )
        .params(by_name())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "New-ScheduledTaskAction",
            MODULE,
            "Creates a scheduled task action.",
            new_scheduled_task_action,
        )
        .params(vec![
            p("Execute", "string").position(0).mandatory(),
            p("Argument", "string").position(1),
            p("WorkingDirectory", "string").position(2),
        ]),
        Def::new(
            "New-ScheduledTaskTrigger",
            MODULE,
            "Creates a scheduled task trigger object.",
            new_scheduled_task_trigger,
        )
        .params(vec![
            sw("Once"),
            sw("Daily"),
            sw("Weekly"),
            sw("AtLogOn"),
            sw("AtStartup"),
            p("At", "object").position(0),
            p("DaysInterval", "int"),
            p("WeeksInterval", "int"),
            p("DaysOfWeek", "string[]"),
            p("RepetitionInterval", "timespan"),
            p("RepetitionDuration", "timespan"),
            p("User", "string"),
        ]),
        Def::new(
            "New-ScheduledTaskPrincipal",
            MODULE,
            "Creates an object that contains a scheduled task principal.",
            new_scheduled_task_principal,
        )
        .params(vec![
            p("UserId", "string").position(0),
            p("GroupId", "string"),
            p("LogonType", "string"),
            p("RunLevel", "string"),
        ]),
        Def::new(
            "New-ScheduledTaskSettingsSet",
            MODULE,
            "Creates a new scheduled task settings object.",
            new_scheduled_task_settings,
        )
        .params(vec![
            sw("AllowStartIfOnBatteries"),
            sw("DontStopIfGoingOnBatteries"),
            sw("StartWhenAvailable"),
            sw("Disable"),
            sw("Hidden"),
            p("MultipleInstances", "string"),
            p("ExecutionTimeLimit", "timespan"),
            p("RestartCount", "int"),
            p("RestartInterval", "timespan"),
        ]),
    ];
    add_all(registry, platform, defs);
}

/// Implements the Get-ScheduledTask cmdlet.
fn get_scheduled_task(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let patterns = list(cx, "TaskName");
    let result = execute(
        cx,
        "schedule.list",
        &Prog::new("schedule.list").build(),
        false,
    )?;
    let mut items: Vec<(String, Value)> = records(&result)
        .iter()
        .map(|record| {
            (
                record_text(record, &["label", "name", "id"]),
                shape_cim(record, TASK_FIELDS, NAMESPACE, "MSFT_ScheduledTask"),
            )
        })
        .collect();
    if is_windows(cx) {
        let program = Prog::new("windows.cim")
            .pos("MSFT_ScheduledTask")
            .str("namespace", NAMESPACE)
            .build();
        let system = execute(cx, "windows.cim", &program, false)?;
        items.extend(records(&system).iter().map(|record| {
            let shaped = flat(record);
            (
                record_text(&shaped, &["TaskName"]),
                shape_cim(&shaped, SYSTEM_TASK_FIELDS, NAMESPACE, "MSFT_ScheduledTask"),
            )
        }));
    }
    emit_matching(cx, &patterns, "TaskName", "MSFT_ScheduledTask", items)
}

/// Returns whether the context runs on Windows.
fn is_windows(cx: &dyn CmdletContext) -> bool {
    use nurt_ps_runtime::CallContext;
    cx.platform() == Platform::Windows
}

/// Implements the Get-ScheduledTaskInfo cmdlet.
fn get_scheduled_task_info(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let selected = select_schedules(cx)?;
    let mut out = Vec::new();
    for (_, record) in selected {
        out.push(shape_cim(&record, INFO_FIELDS, NAMESPACE, "MSFT_TaskInfo"));
    }
    emit(cx, out)
}

/// The schedules named by `-TaskName` or `-InputObject`, as their label and
/// record, read with `schedule.list`.
fn select_schedules(
    cx: &mut dyn CmdletContext,
) -> Result<Vec<(String, serde_json::Value)>, RuntimeError> {
    let mut patterns = list(cx, "TaskName");
    if let Some(input) = raw(cx, "InputObject") {
        for item in elements(&input) {
            if let Some(name) = property(&item, "TaskName") {
                patterns.push(value_text(cx, &name));
            }
        }
    }
    if patterns.is_empty() {
        return Err(invalid_parameters(
            "A task name or a task object is required.",
        ));
    }
    let result = execute(
        cx,
        "schedule.list",
        &Prog::new("schedule.list").build(),
        false,
    )?;
    let mut selected = Vec::new();
    for record in records(&result) {
        let label = record_text(record, &["label", "name", "id"]);
        if patterns
            .iter()
            .any(|pattern| super::support::wildcard(pattern, &label))
        {
            selected.push((label, record.clone()));
        }
    }
    for pattern in &patterns {
        let found = selected
            .iter()
            .any(|(label, _)| super::support::wildcard(pattern, label));
        if !found && !super::support::has_wildcard(pattern) {
            cx.write_error(super::support::not_found(
                "MSFT_ScheduledTask",
                "TaskName",
                pattern,
            ))?;
        }
    }
    Ok(selected)
}

/// Runs the action on the selected scheduled tasks.
fn act_on_schedules(
    cx: &mut dyn CmdletContext,
    command: &str,
    action: &str,
) -> Result<(), RuntimeError> {
    let selected = select_schedules(cx)?;
    for (label, record) in selected {
        let id = record_text(&record, &["id"]);
        let program = Prog::new(command).pos(&id).build();
        change(cx, &label, action, command, &program)?;
    }
    Ok(())
}

/// Implements the Unregister-ScheduledTask cmdlet.
fn unregister_scheduled_task(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    act_on_schedules(cx, "schedule.remove", "Unregister-ScheduledTask")
}

/// Implements the Start-ScheduledTask cmdlet.
fn start_scheduled_task(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    act_on_schedules(cx, "schedule.run", "Start-ScheduledTask")
}

/// Implements the Enable-ScheduledTask cmdlet.
fn enable_scheduled_task(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    act_on_schedules(cx, "schedule.resume", "Enable-ScheduledTask")
}

/// Implements the Disable-ScheduledTask cmdlet.
fn disable_scheduled_task(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    act_on_schedules(cx, "schedule.pause", "Disable-ScheduledTask")
}

/// Implements the New-ScheduledTaskAction cmdlet.
fn new_scheduled_task_action(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let execute_text = text(cx, "Execute").unwrap_or_default();
    let arguments = text(cx, "Argument").map_or(Value::Null, Value::from);
    let directory = text(cx, "WorkingDirectory").map_or(Value::Null, Value::from);
    let action = object_cim(
        vec![
            ("Id", Value::Null),
            ("Arguments", arguments),
            ("Execute", Value::from(execute_text)),
            ("WorkingDirectory", directory),
            ("PSComputerName", Value::Null),
        ],
        NAMESPACE,
        "MSFT_TaskExecAction",
    );
    emit(cx, vec![action])
}

/// Implements the New-ScheduledTaskTrigger cmdlet.
fn new_scheduled_task_trigger(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let kinds = [
        ("Once", "MSFT_TaskTimeTrigger"),
        ("Daily", "MSFT_TaskDailyTrigger"),
        ("Weekly", "MSFT_TaskWeeklyTrigger"),
        ("AtLogOn", "MSFT_TaskLogonTrigger"),
        ("AtStartup", "MSFT_TaskBootTrigger"),
    ];
    let mut selected: Vec<(&str, &str)> = Vec::new();
    for (name, class) in kinds {
        if flag(cx, name) {
            selected.push((name, class));
        }
    }
    let &[(kind, class)] = selected.as_slice() else {
        return Err(invalid_parameters(
            "Exactly one of -Once, -Daily, -Weekly, -AtLogOn and -AtStartup is required.",
        ));
    };
    let at = match raw(cx, "At") {
        Some(Value::DateTime(date)) => Value::from(iso_time(date)),
        Some(other) => Value::from(value_text(cx, &other)),
        None => Value::Null,
    };
    let days_interval = int(cx, "DaysInterval").unwrap_or(1);
    let weeks_interval = int(cx, "WeeksInterval").unwrap_or(1);
    let mut properties = vec![
        ("Enabled", Value::Bool(true)),
        ("EndBoundary", Value::Null),
        ("ExecutionTimeLimit", Value::Null),
        ("Id", Value::Null),
        ("StartBoundary", at),
    ];
    match kind {
        "Daily" => properties.push(("DaysInterval", Value::Int64(days_interval))),
        "Weekly" => {
            properties.push(("DaysOfWeek", Value::array(days_of_week(cx))));
            properties.push(("WeeksInterval", Value::Int64(weeks_interval)));
        }
        _ => {}
    }
    if let Some(interval) = raw(cx, "RepetitionInterval") {
        let seconds = duration_seconds(&interval).unwrap_or(0);
        let duration = raw(cx, "RepetitionDuration")
            .and_then(|value| duration_seconds(&value))
            .map_or(Value::Null, |value| Value::from(iso_duration(value)));
        let repetition = object_cim(
            vec![
                ("Interval", Value::from(iso_duration(seconds))),
                ("Duration", duration),
            ],
            NAMESPACE,
            "MSFT_TaskRepetitionPattern",
        );
        properties.push(("Repetition", repetition));
    }
    emit(cx, vec![object_cim(properties, NAMESPACE, class)])
}

/// Returns the days of the week from the parameter.
fn days_of_week(cx: &mut dyn CmdletContext) -> Vec<Value> {
    list(cx, "DaysOfWeek")
        .into_iter()
        .map(|day| Value::from(super::support::title_case(&day)))
        .collect()
}

/// Implements the New-ScheduledTaskPrincipal cmdlet.
fn new_scheduled_task_principal(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let user = text(cx, "UserId").map_or(Value::Null, Value::from);
    let group = text(cx, "GroupId").map_or(Value::Null, Value::from);
    let logon = text(cx, "LogonType").unwrap_or_else(|| "None".to_owned());
    let run_level = text(cx, "RunLevel").unwrap_or_else(|| "Limited".to_owned());
    let principal = object_cim(
        vec![
            ("Id", Value::Null),
            ("UserId", user),
            ("GroupId", group),
            ("LogonType", Value::from(logon)),
            ("RunLevel", Value::from(run_level)),
        ],
        NAMESPACE,
        "MSFT_TaskPrincipal",
    );
    emit(cx, vec![principal])
}

/// Implements the New-ScheduledTaskSettingsSet cmdlet.
fn new_scheduled_task_settings(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let limit = raw(cx, "ExecutionTimeLimit")
        .and_then(|value| duration_seconds(&value))
        .unwrap_or(72 * 3_600);
    let instances = text(cx, "MultipleInstances").unwrap_or_else(|| "IgnoreNew".to_owned());
    let settings = object_cim(
        vec![
            ("AllowDemandStart", Value::Bool(true)),
            ("AllowHardTerminate", Value::Bool(true)),
            (
                "DisallowStartIfOnBatteries",
                Value::Bool(!flag(cx, "AllowStartIfOnBatteries")),
            ),
            (
                "StopIfGoingOnBatteries",
                Value::Bool(!flag(cx, "DontStopIfGoingOnBatteries")),
            ),
            (
                "StartWhenAvailable",
                Value::Bool(flag(cx, "StartWhenAvailable")),
            ),
            ("Enabled", Value::Bool(!flag(cx, "Disable"))),
            ("Hidden", Value::Bool(flag(cx, "Hidden"))),
            ("ExecutionTimeLimit", Value::from(iso_duration(limit))),
            ("MultipleInstances", Value::from(instances)),
        ],
        NAMESPACE,
        "MSFT_TaskSettings",
    );
    emit(cx, vec![settings])
}

/// `HH:MM` of an `-At` value: a date or a text that holds a time of day.
fn time_of_day(value: &Value) -> Option<(i64, i64)> {
    match value {
        Value::DateTime(date) => {
            let (_, _, _, hour, minute, _) = civil_from_ticks(date.ticks);
            Some((hour, minute))
        }
        Value::String(raw_text) => {
            let whole: &str = raw_text;
            let after_t = whole.split_once('T').map_or(whole, |(_, time)| time);
            let mut parts = after_t.trim().split([':', ' ']);
            let hour = parts.next()?.trim().parse::<i64>().ok()?;
            let minute = parts.next()?.trim().parse::<i64>().ok()?;
            Some((hour, minute))
        }
        _ => None,
    }
}

/// Returns the text of the instant value.
fn at_instant(value: &Value, cx: &mut dyn CmdletContext) -> String {
    match value {
        Value::DateTime(date) => iso_time(*date),
        other => value_text(cx, other),
    }
}

/// Returns the cron abbreviation of the weekday name.
fn weekday_cron(day: &str) -> Option<&'static str> {
    match day.to_ascii_lowercase().as_str() {
        "monday" | "mon" => Some("mon"),
        "tuesday" | "tue" => Some("tue"),
        "wednesday" | "wed" => Some("wed"),
        "thursday" | "thu" => Some("thu"),
        "friday" | "fri" => Some("fri"),
        "saturday" | "sat" => Some("sat"),
        "sunday" | "sun" => Some("sun"),
        _ => None,
    }
}

/// The trigger parameters of `schedule.create` for a trigger object.
fn trigger_arguments(
    cx: &mut dyn CmdletContext,
    trigger: &Value,
    program: Prog,
) -> Result<Prog, RuntimeError> {
    let names = type_names_of(trigger);
    let is = |class: &str| names.iter().any(|name| name.ends_with(class));
    let at = property(trigger, "StartBoundary").unwrap_or(Value::Null);
    let repetition = property(trigger, "Repetition");
    if is("MSFT_TaskTimeTrigger") {
        if let Some(pattern) = repetition {
            let seconds = property(&pattern, "Interval")
                .and_then(|value| duration_seconds(&value))
                .unwrap_or(0);
            if seconds > 0 {
                return Ok(program.word("every", &format!("{seconds}s")));
            }
        }
        if at.is_null() {
            return Err(invalid_parameters("A -Once trigger needs -At."));
        }
        let instant = at_instant(&at, cx);
        return Ok(program.str("at", &instant));
    }
    let (hour, minute) = time_of_day(&at).ok_or_else(|| {
        invalid_parameters("A -Daily or -Weekly trigger needs -At with a time of day.")
    })?;
    if is("MSFT_TaskDailyTrigger") {
        let interval = property(trigger, "DaysInterval")
            .and_then(|value| super::support::as_i64(&value))
            .unwrap_or(1);
        let day_field = if interval > 1 {
            format!("*/{interval}")
        } else {
            "*".to_owned()
        };
        return Ok(program.str("cron", &format!("{minute} {hour} {day_field} * *")));
    }
    if is("MSFT_TaskWeeklyTrigger") {
        let weeks = property(trigger, "WeeksInterval")
            .and_then(|value| super::support::as_i64(&value))
            .unwrap_or(1);
        if weeks > 1 {
            return Err(invalid_parameters(
                "A weekly trigger that repeats every second week or less often has no counterpart in a cron expression.",
            ));
        }
        let mut days = Vec::new();
        if let Some(value) = property(trigger, "DaysOfWeek") {
            for day in elements(&value) {
                let name = value_text(cx, &day);
                match weekday_cron(&name) {
                    Some(short) => days.push(short),
                    None => {
                        return Err(invalid_parameters(format!(
                            "'{name}' is not a day of the week."
                        )));
                    }
                }
            }
        }
        let day_field = if days.is_empty() {
            "*".to_owned()
        } else {
            days.join(",")
        };
        return Ok(program.str("cron", &format!("{minute} {hour} * * {day_field}")));
    }
    Err(invalid_parameters(
        "Only -Once, -Daily and -Weekly triggers have a counterpart in the schedules of Nurt.",
    ))
}

/// Implements the Register-ScheduledTask cmdlet.
fn register_scheduled_task(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "TaskName").unwrap_or_default();
    let actions = raw(cx, "Action")
        .map(|value| elements(&value))
        .unwrap_or_default();
    let triggers = raw(cx, "Trigger")
        .map(|value| elements(&value))
        .unwrap_or_default();
    let [action] = actions.as_slice() else {
        return Err(invalid_parameters(
            "Exactly one -Action is supported: a schedule of Nurt runs one pipeline.",
        ));
    };
    let [trigger] = triggers.as_slice() else {
        return Err(invalid_parameters(
            "Exactly one -Trigger is supported: a schedule of Nurt has one trigger.",
        ));
    };
    let execute_text = property(action, "Execute")
        .map(|value| value_text(cx, &value))
        .ok_or_else(|| invalid_parameters("The action has no Execute property."))?;
    let mut argv = vec![execute_text];
    if let Some(arguments) = property(action, "Arguments").filter(|value| !value.is_null()) {
        argv.extend(split_command_line(&value_text(cx, &arguments)));
    }
    let literals: Vec<String> = argv.iter().map(|part| nurt_string(part)).collect();
    let mut pipeline = format!("(run [{}]", literals.join(", "));
    if let Some(directory) = property(action, "WorkingDirectory").filter(|value| !value.is_null()) {
        let directory = value_text(cx, &directory);
        pipeline.push_str(&format!(" cwd: {}", nurt_string(&directory)));
    }
    pipeline.push(')');
    let mut program = Prog::new("schedule.create").pos(&name);
    program = trigger_arguments(cx, trigger, program)?;
    program = program.word("action", &pipeline);
    if let Some(settings) = raw(cx, "Settings") {
        if let Some(instances) = property(&settings, "MultipleInstances") {
            let mode = match value_text(cx, &instances).to_ascii_lowercase().as_str() {
                "queue" => Some("queue"),
                "parallel" => Some("parallel"),
                "ignorenew" => Some("skip"),
                _ => None,
            };
            if let Some(mode) = mode {
                program = program.word("overlap", mode);
            }
        }
        if let Some(limit) = property(&settings, "ExecutionTimeLimit")
            .and_then(|value| duration_seconds(&value))
            .filter(|seconds| *seconds > 0)
        {
            program = program.word("timeout", &format!("{limit}s"));
        }
        if matches!(
            property(&settings, "StartWhenAvailable"),
            Some(Value::Bool(true))
        ) {
            program = program.word("on_missed", "run_once");
        }
        if matches!(property(&settings, "Enabled"), Some(Value::Bool(false))) {
            program = program.bool("enabled", false);
        }
    }
    let built = program.build();
    if let Some(result) = change(
        cx,
        &name,
        "Register-ScheduledTask",
        "schedule.create",
        &built,
    )? {
        let objects: Vec<Value> = records(&result)
            .iter()
            .map(|record| shape_cim(record, TASK_FIELDS, NAMESPACE, "MSFT_ScheduledTask"))
            .collect();
        emit(cx, objects)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
