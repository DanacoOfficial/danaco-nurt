// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_scheduled_tasks
// Responsibility:   Tests of the ScheduledTasks cmdlets: the Nurt programs they build and the objects they return.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `ScheduledTasks` cmdlets.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

#[path = "admin_harness/mod.rs"]
mod harness;

use harness::{Harness, arr, first_type, prop, unknown_command};
use nurt_ps_runtime::{Platform, PsTimeSpan, Value};

const TASK_TYPE: &str = "Microsoft.Management.Infrastructure.CimInstance#Root/Microsoft/Windows/TaskScheduler/MSFT_ScheduledTask";

fn listed() -> Harness {
    Harness::new().respond("schedule.list", "schedule_list.json")
}

#[test]
fn get_scheduled_task_lists_every_schedule() {
    let outcome = listed().run("Get-ScheduledTask");
    assert!(outcome.result.is_ok());
    assert_eq!(
        outcome.texts(),
        vec![
            "schedule.list",
            "windows.cim \"MSFT_ScheduledTask\" namespace: \"Root/Microsoft/Windows/TaskScheduler\""
        ]
    );
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_scheduled_task_lists_the_tasks_of_windows() {
    let outcome = listed()
        .respond_with(
            "windows.cim",
            vec![serde_json::json!({
                "class": "MSFT_ScheduledTask",
                "properties": {
                    "TaskName": "Scheduled Start",
                    "TaskPath": "\\Microsoft\\Windows\\WindowsUpdate\\",
                    "State": 3
                }
            })],
        )
        .run("Get-ScheduledTask");
    assert_eq!(outcome.outputs.len(), 3);
    assert_eq!(prop(&outcome.outputs[2], "TaskName"), "Scheduled Start");
    assert_eq!(
        prop(&outcome.outputs[2], "TaskPath"),
        "\\Microsoft\\Windows\\WindowsUpdate\\"
    );
    assert_eq!(prop(&outcome.outputs[2], "State"), "Ready");
    assert_eq!(first_type(&outcome.outputs[2]), TASK_TYPE);
}

#[test]
fn get_scheduled_task_names_the_cim_class() {
    let outcome = listed().run("Get-ScheduledTask");
    assert_eq!(first_type(&outcome.outputs[0]), TASK_TYPE);
}

#[test]
fn get_scheduled_task_maps_active_to_ready() {
    let outcome = listed().run("Get-ScheduledTask");
    assert_eq!(prop(&outcome.outputs[0], "TaskName"), "backup");
    assert_eq!(prop(&outcome.outputs[0], "State"), "Ready");
    assert_eq!(prop(&outcome.outputs[0], "TaskPath"), "\\");
}

#[test]
fn get_scheduled_task_maps_paused_to_disabled() {
    let outcome = listed().run("Get-ScheduledTask");
    assert_eq!(prop(&outcome.outputs[1], "State"), "Disabled");
}

#[test]
fn get_scheduled_task_carries_actions_and_triggers() {
    let outcome = listed().run("Get-ScheduledTask");
    assert!(prop(&outcome.outputs[0], "Actions").contains("tar"));
    assert_eq!(
        prop(&outcome.outputs[0], "Triggers"),
        "System.Management.Automation.PSCustomObject"
    );
}

#[test]
fn get_scheduled_task_filters_by_wildcard() {
    let outcome = listed().text("TaskName", "back*").run("Get-ScheduledTask");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "TaskName"), "backup");
}

#[test]
fn get_scheduled_task_ignores_case_of_names() {
    let outcome = listed().text("TaskName", "INBOX").run("Get-ScheduledTask");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_scheduled_task_reports_a_missing_name() {
    let outcome = listed()
        .text("TaskName", "missing")
        .run("Get-ScheduledTask");
    assert!(outcome.outputs.is_empty());
    assert_eq!(outcome.errors.len(), 1);
    assert!(outcome.errors[0].message.contains("TaskName"));
}

#[test]
fn get_scheduled_task_without_gateway_is_not_implemented() {
    let outcome = Harness::new().no_gateway().run("Get-ScheduledTask");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("schedule.list"));
}

#[test]
fn get_scheduled_task_exists_on_every_system() {
    let outcome = listed().platform(Platform::Linux).run("Get-ScheduledTask");
    assert_eq!(outcome.outputs.len(), 2);
    assert_eq!(outcome.texts(), vec!["schedule.list"]);
}

#[test]
fn get_scheduled_task_info_returns_run_times() {
    let outcome = listed()
        .text("TaskName", "backup")
        .run("Get-ScheduledTaskInfo");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(
        prop(&outcome.outputs[0], "NextRunTime"),
        "2026-12-04T02:00:00Z"
    );
    assert_eq!(
        prop(&outcome.outputs[0], "LastRunTime"),
        "2026-12-03T02:00:00Z"
    );
    assert_eq!(prop(&outcome.outputs[0], "LastTaskResult"), "ok");
}

#[test]
fn get_scheduled_task_info_needs_a_name() {
    let outcome = listed().run("Get-ScheduledTaskInfo");
    assert!(outcome.result.is_err());
}

#[test]
fn disable_scheduled_task_pauses_by_identifier() {
    let outcome = listed()
        .text("TaskName", "backup")
        .run("Disable-ScheduledTask");
    assert_eq!(
        outcome.texts(),
        vec!["schedule.list", "schedule.pause \"s1\""]
    );
    assert_eq!(
        outcome.asked,
        vec![("backup".to_owned(), "Disable-ScheduledTask".to_owned())]
    );
}

#[test]
fn enable_scheduled_task_resumes_by_identifier() {
    let outcome = listed()
        .text("TaskName", "inbox")
        .run("Enable-ScheduledTask");
    assert_eq!(outcome.texts()[1], "schedule.resume \"s2\"");
}

#[test]
fn start_scheduled_task_runs_by_identifier() {
    let outcome = listed()
        .text("TaskName", "backup")
        .run("Start-ScheduledTask");
    assert_eq!(outcome.texts()[1], "schedule.run \"s1\"");
}

#[test]
fn unregister_scheduled_task_removes_by_identifier() {
    let outcome = listed()
        .text("TaskName", "backup")
        .run("Unregister-ScheduledTask");
    assert_eq!(outcome.texts()[1], "schedule.remove \"s1\"");
}

#[test]
fn unregister_scheduled_task_handles_a_wildcard() {
    let outcome = listed()
        .text("TaskName", "*")
        .run("Unregister-ScheduledTask");
    assert_eq!(
        outcome.texts(),
        vec![
            "schedule.list",
            "schedule.remove \"s1\"",
            "schedule.remove \"s2\""
        ]
    );
}

#[test]
fn unregister_scheduled_task_under_what_if_runs_a_preview() {
    let outcome = listed()
        .text("TaskName", "backup")
        .what_if()
        .run("Unregister-ScheduledTask");
    assert_eq!(
        outcome.programs,
        vec![
            ("schedule.list".to_owned(), false),
            ("schedule.remove \"s1\"".to_owned(), true)
        ]
    );
}

#[test]
fn unregister_scheduled_task_accepts_a_task_object() {
    let tasks = listed().run("Get-ScheduledTask");
    let outcome = listed()
        .arg("InputObject", tasks.outputs[1].clone())
        .run("Unregister-ScheduledTask");
    assert_eq!(outcome.texts()[1], "schedule.remove \"s2\"");
}

#[test]
fn start_scheduled_task_reports_unknown_task() {
    let outcome = listed()
        .text("TaskName", "nothing")
        .run("Start-ScheduledTask");
    assert_eq!(outcome.programs.len(), 1);
    assert_eq!(outcome.errors.len(), 1);
}

#[test]
fn new_scheduled_task_action_builds_an_exec_action() {
    let outcome = Harness::new()
        .text("Execute", "powershell.exe")
        .text("Argument", "-File C:\\a.ps1")
        .run("New-ScheduledTaskAction");
    assert!(outcome.programs.is_empty());
    assert_eq!(prop(&outcome.outputs[0], "Execute"), "powershell.exe");
    assert_eq!(prop(&outcome.outputs[0], "Arguments"), "-File C:\\a.ps1");
    assert!(first_type(&outcome.outputs[0]).ends_with("MSFT_TaskExecAction"));
}

#[test]
fn new_scheduled_task_trigger_daily_has_an_interval() {
    let outcome = Harness::new()
        .switch("Daily")
        .text("At", "03:00")
        .run("New-ScheduledTaskTrigger");
    assert_eq!(prop(&outcome.outputs[0], "DaysInterval"), "1");
    assert_eq!(prop(&outcome.outputs[0], "StartBoundary"), "03:00");
    assert!(first_type(&outcome.outputs[0]).ends_with("MSFT_TaskDailyTrigger"));
}

#[test]
fn new_scheduled_task_trigger_requires_exactly_one_kind() {
    let none = Harness::new().run("New-ScheduledTaskTrigger");
    assert!(none.result.is_err());
    let two = Harness::new()
        .switch("Daily")
        .switch("Weekly")
        .run("New-ScheduledTaskTrigger");
    assert!(two.result.is_err());
}

#[test]
fn new_scheduled_task_principal_keeps_user_and_run_level() {
    let outcome = Harness::new()
        .text("UserId", "SYSTEM")
        .text("RunLevel", "Highest")
        .run("New-ScheduledTaskPrincipal");
    assert_eq!(prop(&outcome.outputs[0], "UserId"), "SYSTEM");
    assert_eq!(prop(&outcome.outputs[0], "RunLevel"), "Highest");
    assert_eq!(prop(&outcome.outputs[0], "LogonType"), "None");
}

#[test]
fn new_scheduled_task_settings_set_defaults() {
    let outcome = Harness::new().run("New-ScheduledTaskSettingsSet");
    assert_eq!(prop(&outcome.outputs[0], "Enabled"), "true");
    assert_eq!(prop(&outcome.outputs[0], "MultipleInstances"), "IgnoreNew");
    assert_eq!(prop(&outcome.outputs[0], "ExecutionTimeLimit"), "PT72H");
    assert_eq!(
        prop(&outcome.outputs[0], "DisallowStartIfOnBatteries"),
        "true"
    );
}

#[test]
fn new_scheduled_task_settings_set_takes_a_time_limit() {
    let outcome = Harness::new()
        .arg(
            "ExecutionTimeLimit",
            Value::TimeSpan(PsTimeSpan::from_seconds(5_400)),
        )
        .run("New-ScheduledTaskSettingsSet");
    assert_eq!(prop(&outcome.outputs[0], "ExecutionTimeLimit"), "PT1H30M");
}

fn action() -> Value {
    Harness::new()
        .text("Execute", "powershell.exe")
        .text("Argument", "-File C:\\a.ps1")
        .run("New-ScheduledTaskAction")
        .outputs
        .remove(0)
}

fn trigger(kind: &str, at: &str) -> Value {
    Harness::new()
        .switch(kind)
        .text("At", at)
        .run("New-ScheduledTaskTrigger")
        .outputs
        .remove(0)
}

#[test]
fn register_folds_action_and_daily_trigger_into_one_schedule() {
    let outcome = Harness::new()
        .text("TaskName", "Backup")
        .arg("Action", action())
        .arg("Trigger", trigger("Daily", "03:00"))
        .run("Register-ScheduledTask");
    assert_eq!(
        outcome.program(),
        "schedule.create \"Backup\" cron: \"0 3 * * *\" action: (run [\"powershell.exe\", \"-File\", \"C:\\\\a.ps1\"])"
    );
    assert_eq!(
        outcome.asked,
        vec![("Backup".to_owned(), "Register-ScheduledTask".to_owned())]
    );
}

#[test]
fn register_translates_a_weekly_trigger_to_cron_days() {
    let weekly = Harness::new()
        .switch("Weekly")
        .text("At", "09:30")
        .texts("DaysOfWeek", &["Monday", "Friday"])
        .run("New-ScheduledTaskTrigger")
        .outputs
        .remove(0);
    let outcome = Harness::new()
        .text("TaskName", "Weekly")
        .arg("Action", action())
        .arg("Trigger", weekly)
        .run("Register-ScheduledTask");
    assert!(outcome.program().contains("cron: \"30 9 * * mon,fri\""));
}

#[test]
fn register_translates_a_once_trigger_to_a_time() {
    let outcome = Harness::new()
        .text("TaskName", "Once")
        .arg("Action", action())
        .arg("Trigger", trigger("Once", "2026-12-24T18:00:00+01:00"))
        .run("Register-ScheduledTask");
    assert!(
        outcome
            .program()
            .contains("at: \"2026-12-24T18:00:00+01:00\"")
    );
}

#[test]
fn register_translates_repetition_to_an_interval() {
    let repeating = Harness::new()
        .switch("Once")
        .text("At", "2026-12-24T18:00:00Z")
        .arg(
            "RepetitionInterval",
            Value::TimeSpan(PsTimeSpan::from_seconds(600)),
        )
        .run("New-ScheduledTaskTrigger")
        .outputs
        .remove(0);
    let outcome = Harness::new()
        .text("TaskName", "Repeat")
        .arg("Action", action())
        .arg("Trigger", repeating)
        .run("Register-ScheduledTask");
    assert!(outcome.program().contains(" every: 600s "));
}

#[test]
fn register_passes_settings() {
    let settings = Harness::new()
        .text("MultipleInstances", "Queue")
        .arg(
            "ExecutionTimeLimit",
            Value::TimeSpan(PsTimeSpan::from_seconds(3_600)),
        )
        .switch("StartWhenAvailable")
        .run("New-ScheduledTaskSettingsSet")
        .outputs
        .remove(0);
    let outcome = Harness::new()
        .text("TaskName", "Settings")
        .arg("Action", action())
        .arg("Trigger", trigger("Daily", "03:00"))
        .arg("Settings", settings)
        .run("Register-ScheduledTask");
    assert!(
        outcome
            .program()
            .ends_with(" overlap: queue timeout: 3600s on_missed: run_once")
    );
}

#[test]
fn register_creates_a_paused_schedule_for_disabled_settings() {
    let settings = Harness::new()
        .switch("Disable")
        .run("New-ScheduledTaskSettingsSet")
        .outputs
        .remove(0);
    let outcome = Harness::new()
        .text("TaskName", "Paused")
        .arg("Action", action())
        .arg("Trigger", trigger("Daily", "03:00"))
        .arg("Settings", settings)
        .run("Register-ScheduledTask");
    assert!(outcome.program().ends_with(" enabled: false"));
}

#[test]
fn register_needs_one_trigger() {
    let outcome = Harness::new()
        .text("TaskName", "NoTrigger")
        .arg("Action", action())
        .run("Register-ScheduledTask");
    assert!(outcome.result.is_err());
    assert!(outcome.programs.is_empty());
}

#[test]
fn register_refuses_two_actions() {
    let outcome = Harness::new()
        .text("TaskName", "Two")
        .arg("Action", Value::array(vec![action(), action()]))
        .arg("Trigger", trigger("Daily", "03:00"))
        .run("Register-ScheduledTask");
    assert!(outcome.result.is_err());
}

#[test]
fn register_refuses_a_logon_trigger() {
    let outcome = Harness::new()
        .text("TaskName", "Logon")
        .arg("Action", action())
        .arg(
            "Trigger",
            Harness::new()
                .switch("AtLogOn")
                .run("New-ScheduledTaskTrigger")
                .outputs
                .remove(0),
        )
        .run("Register-ScheduledTask");
    assert!(outcome.result.is_err());
}

#[test]
fn register_under_what_if_runs_a_preview_and_writes_nothing() {
    let outcome = Harness::new()
        .text("TaskName", "Preview")
        .arg("Action", action())
        .arg("Trigger", trigger("Daily", "03:00"))
        .what_if()
        .run("Register-ScheduledTask");
    assert_eq!(outcome.programs.len(), 1);
    assert!(outcome.programs[0].1);
    assert!(outcome.outputs.is_empty());
}

#[test]
fn register_returns_the_task_the_engine_reports() {
    let outcome = Harness::new()
        .respond("schedule.create", "schedule_list.json")
        .text("TaskName", "Backup")
        .arg("Action", action())
        .arg("Trigger", trigger("Daily", "03:00"))
        .run("Register-ScheduledTask");
    assert_eq!(outcome.outputs.len(), 2);
    assert_eq!(first_type(&outcome.outputs[0]), TASK_TYPE);
}

#[test]
fn register_reports_a_missing_create_command() {
    let outcome = Harness::new()
        .fail("schedule.create", unknown_command("schedule.create"))
        .text("TaskName", "Backup")
        .arg("Action", action())
        .arg("Trigger", trigger("Daily", "03:00"))
        .run("Register-ScheduledTask");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("schedule.create"));
}

#[test]
fn trigger_every_other_day_becomes_a_step() {
    let daily = Harness::new()
        .switch("Daily")
        .text("At", "04:15")
        .arg("DaysInterval", Value::Int32(2))
        .run("New-ScheduledTaskTrigger")
        .outputs
        .remove(0);
    let outcome = Harness::new()
        .text("TaskName", "Step")
        .arg("Action", action())
        .arg("Trigger", daily)
        .run("Register-ScheduledTask");
    assert!(outcome.program().contains("cron: \"15 4 */2 * *\""));
}

#[test]
fn scheduled_task_cmdlets_exist_on_macos() {
    let outcome = listed()
        .platform(Platform::MacOs)
        .run("Get-ScheduledTaskInfo");
    assert!(outcome.result.is_err());
    assert!(outcome.message().contains("task name"));
}

#[test]
fn array_of_names_selects_several_tasks() {
    let outcome = listed()
        .arg("TaskName", arr(&["backup", "inbox"]))
        .run("Get-ScheduledTask");
    assert_eq!(outcome.outputs.len(), 2);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
