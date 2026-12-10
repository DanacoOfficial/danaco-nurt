// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::management::registry_process_and_service
// Responsibility:   Tests of the management cmdlets for the registry, processes and services.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn new_item_property_is_for_the_registry_only() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-ItemProperty",
        vec![
            ("Path", text("/tmp/a")),
            ("Name", text("x")),
            ("Value", text("y")),
        ],
        vec![],
    );
    assert_eq!(
        failure_of(&out).exception_type,
        "System.NotSupportedException"
    );
}

#[test]
pub(super) fn remove_item_property_removes_registry_values() {
    let out = run_in(
        windows(),
        &registry(),
        "Remove-ItemProperty",
        vec![("Path", text(KEY)), ("Name", texts(&["A", "B"]))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"remove "registry:/HKCU/Software/Example/A""#,
            r#"remove "registry:/HKCU/Software/Example/B""#
        ]
    );
}

#[test]
pub(super) fn registry_keys_are_listed_sorted_by_name() {
    let context = windows();
    gw(&context).answer(
        "list",
        vec![
            json!({"path": "registry:/HKCU/Software/B", "name": "B", "type": "directory"}),
            json!({"path": "registry:/HKCU/Software/A", "name": "A", "type": "directory"}),
            json!({"path": "registry:/HKCU/Software", "name": "v", "type": "string", "value": "x"}),
        ],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("HKCU:\\Software"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"list "registry:/HKCU/Software""#]);
    assert_eq!(names_of(&mut out, "PSChildName"), vec!["A", "B"]);
    let first = out.output[0].clone();
    assert_eq!(
        property(&mut out.context, &first, "Name"),
        "HKEY_CURRENT_USER\\Software\\A"
    );
    assert_eq!(type_name(&first), "Microsoft.Win32.RegistryKey");
}

#[test]
pub(super) fn registry_keys_are_created_and_removed() {
    let out = run_in(
        windows(),
        &registry(),
        "New-Item",
        vec![("Path", text("HKCU:\\Software\\New"))],
        vec![],
    );
    assert_eq!(
        out.programs()[0],
        r#"create "registry:/HKCU/Software/New" type: directory"#
    );
    let context = windows();
    gw(&context).answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("HKCU:\\Software\\Old"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"remove "registry:/HKCU/Software/Old""#]
    );
}

#[test]
pub(super) fn test_path_on_the_registry() {
    let context = windows();
    gw(&context).answer("info", vec![json!({"exists": true, "type": "directory"})]);
    let out = run_in(
        context,
        &registry(),
        "Test-Path",
        vec![
            ("Path", text("HKCU:\\Software\\X")),
            ("PathType", text("Container")),
        ],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"info "registry:/HKCU/Software/X""#]);
    assert_eq!(out.output, vec![Value::Bool(true)]);
}

// ---------------------------------------------------------------- processes

pub(super) fn process_record() -> serde_json::Value {
    json!({
        "pid": 42, "parent_pid": 1, "name": "pwsh", "command": ["pwsh", "-NoProfile"],
        "user": "u", "memory": 1_048_576, "started": "2026-12-03T10:00:00Z",
        "state": "running", "executable": "/usr/bin/pwsh"
    })
}

pub(super) fn process_context() -> FakeContext {
    let context = FakeContext::new();
    gw(&context).answer("processes", vec![process_record()]);
    context
}

#[test]
pub(super) fn get_process_lists_processes() {
    let mut out = run_in(
        process_context(),
        &registry(),
        "Get-Process",
        vec![],
        vec![],
    );
    assert_eq!(out.programs(), vec!["processes"]);
    let value = out.output[0].clone();
    assert_eq!(type_name(&value), "System.Diagnostics.Process");
    for (name, expected) in [
        ("Id", "42"),
        ("ProcessName", "pwsh"),
        ("Name", "pwsh"),
        ("CommandLine", "pwsh -NoProfile"),
        ("WorkingSet64", "1048576"),
        ("Path", "/usr/bin/pwsh"),
        ("UserName", "u"),
        ("ParentProcessId", "1"),
    ] {
        assert_eq!(property(&mut out.context, &value, name), expected, "{name}");
    }
}

#[test]
pub(super) fn get_process_by_name_and_id() {
    let out = run_in(
        process_context(),
        &registry(),
        "Get-Process",
        vec![("Name", text("pwsh"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"processes name: "pwsh""#]);
    assert_eq!(out.output.len(), 1);
    let out = run_in(
        process_context(),
        &registry(),
        "Get-Process",
        vec![("Id", Value::Int32(42))],
        vec![],
    );
    assert_eq!(out.programs(), vec!["processes pid: 42"]);
    assert_eq!(out.output.len(), 1);
}

#[test]
pub(super) fn get_process_with_a_wildcard_filters_the_list() {
    let out = run_in(
        process_context(),
        &registry(),
        "Get-Process",
        vec![("Name", text("pw*"))],
        vec![],
    );
    assert_eq!(out.programs(), vec!["processes"]);
    assert_eq!(out.output.len(), 1);
    let out = run_in(
        process_context(),
        &registry(),
        "Get-Process",
        vec![("Name", text("zz*"))],
        vec![],
    );
    assert!(out.output.is_empty());
    assert_eq!(out.errors.len(), 1);
}

#[test]
pub(super) fn get_process_reports_unknown_names_and_ids() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-Process",
        vec![("Name", text("nope"))],
        vec![],
    );
    assert_eq!(
        out.errors[0].message,
        "Cannot find a process with the name \"nope\". Verify the process name and call the cmdlet again."
    );
    assert_eq!(
        out.errors[0].error_id,
        "NoProcessFoundForGivenName,Microsoft.PowerShell.Commands.GetProcessCommand"
    );
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-Process",
        vec![("Id", Value::Int32(99))],
        vec![],
    );
    assert_eq!(
        out.errors[0].message,
        "Cannot find a process with the process identifier 99."
    );
}

#[test]
pub(super) fn stop_process_by_id() {
    let out = run_in(
        process_context(),
        &registry(),
        "Stop-Process",
        vec![("Id", Value::Int32(42))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            "processes pid: 42",
            "processes pid: 42 |> stop signal: kill"
        ]
    );
    assert_eq!(
        out.context.asked,
        vec![("pwsh (42)".to_owned(), "Stop-Process".to_owned())]
    );
    assert!(out.output.is_empty());
}

#[test]
pub(super) fn stop_process_by_name_and_pass_thru() {
    let out = run_in(
        process_context(),
        &registry(),
        "Stop-Process",
        vec![("Name", text("pwsh")), ("PassThru", on())],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"processes name: "pwsh""#,
            "processes pid: 42 |> stop signal: kill"
        ]
    );
    assert_eq!(out.output.len(), 1);
}

#[test]
pub(super) fn stop_process_from_a_process_object() {
    let out = run_in(
        process_context(),
        &registry(),
        "Stop-Process",
        vec![("InputObject", object(vec![("Id", Value::Int32(42))]))],
        vec![],
    );
    assert_eq!(out.programs()[1], "processes pid: 42 |> stop signal: kill");
}

#[test]
pub(super) fn stop_process_what_if_runs_a_preview() {
    let mut context = process_context();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Stop-Process",
        vec![("Id", Value::Int32(42))],
        vec![],
    );
    assert!(!out.calls()[0].preview);
    assert!(out.calls()[1].preview);
}

#[test]
pub(super) fn wait_process_times_out() {
    let out = run_in(
        process_context(),
        &registry(),
        "Wait-Process",
        vec![("Id", Value::Int32(42)), ("Timeout", Value::Int32(0))],
        vec![],
    );
    assert_eq!(failure_of(&out).exception_type, "System.TimeoutException");
}

#[test]
pub(super) fn start_process_runs_in_the_background() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Start-Process",
        vec![
            ("FilePath", text("git")),
            ("ArgumentList", text("status -s")),
            ("WorkingDirectory", text("/repo")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"run ["git", "status", "-s"] cwd: "/repo" background: true"#]
    );
}

#[test]
pub(super) fn start_process_wait_and_arguments_as_a_list() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Start-Process",
        vec![
            ("FilePath", text("make")),
            ("ArgumentList", texts(&["-j", "4"])),
            ("Wait", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"run ["make", "-j", "4"] wait: forever"#]
    );
}

#[test]
pub(super) fn start_process_verb_environment_and_input() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Start-Process",
        vec![
            ("FilePath", text("svc")),
            ("Verb", text("RunAs")),
            ("Environment", object_table(vec![("A", "1")])),
            ("UseNewEnvironment", on()),
            ("RedirectStandardInput", text("/tmp/in.txt")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"run ["svc"] env: {"A": "1"} inherit_env: none stdin: "/tmp/in.txt" background: true privilege: elevated"#
        ]
    );
}

pub(super) fn object_table(entries: Vec<(&str, &str)>) -> Value {
    let table = nurt_ps_runtime::PsHashtable::new(false);
    for (key, value) in entries {
        table.insert(Value::from(key), Value::from(value));
    }
    Value::Hashtable(table)
}

#[test]
pub(super) fn start_process_redirects_the_output_to_files() {
    let context = FakeContext::new();
    gw(&context).answer_exec("run", 0, "out\n", "err\n");
    let out = run_in(
        context,
        &registry(),
        "Start-Process",
        vec![
            ("FilePath", text("git")),
            ("ArgumentList", texts(&["log"])),
            ("RedirectStandardOutput", text("/tmp/o.txt")),
            ("RedirectStandardError", text("/tmp/e.txt")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"run ["git", "log"] wait: forever"#,
            r#"write "/tmp/o.txt" "out\n" mode: overwrite"#,
            r#"write "/tmp/e.txt" "err\n" mode: overwrite"#,
        ]
    );
}

#[test]
pub(super) fn start_process_pass_thru_describes_the_process() {
    let context = FakeContext::new();
    gw(&context).answer_exec("run", 3, "", "");
    let mut out = run_in(
        context,
        &registry(),
        "Start-Process",
        vec![
            ("FilePath", text("/usr/bin/tool")),
            ("Wait", on()),
            ("PassThru", on()),
        ],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Id"), "4242");
    assert_eq!(property(&mut out.context, &value, "ProcessName"), "tool");
    assert_eq!(property(&mut out.context, &value, "ExitCode"), "3");
}

// ---------------------------------------------------------------- services

pub(super) fn service_context() -> FakeContext {
    let context = FakeContext::new();
    gw(&context).answer(
        "services",
        vec![
            json!({"name": "cron", "state": "running", "start_type": "automatic",
                    "display_name": "Cron", "manager": "systemd", "pid": 7}),
        ],
    );
    context
}

#[test]
pub(super) fn get_service_describes_services_like_servicecontroller() {
    let mut out = run_in(
        service_context(),
        &registry(),
        "Get-Service",
        vec![("Name", text("cron"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"services name: "cron""#]);
    let value = out.output[0].clone();
    assert_eq!(type_name(&value), "System.ServiceProcess.ServiceController");
    for (name, expected) in [
        ("Name", "cron"),
        ("ServiceName", "cron"),
        ("DisplayName", "Cron"),
        ("Status", "Running"),
        ("StartType", "Automatic"),
        ("CanStop", "True"),
    ] {
        assert_eq!(property(&mut out.context, &value, name), expected, "{name}");
    }
}

#[test]
pub(super) fn get_service_without_a_name_and_with_a_wildcard() {
    let out = run_in(
        service_context(),
        &registry(),
        "Get-Service",
        vec![],
        vec![],
    );
    assert_eq!(out.programs(), vec!["services"]);
    assert_eq!(out.output.len(), 1);
    let out = run_in(
        service_context(),
        &registry(),
        "Get-Service",
        vec![("Name", text("cr*"))],
        vec![],
    );
    assert_eq!(out.programs(), vec!["services"]);
    assert_eq!(out.output.len(), 1);
}

#[test]
pub(super) fn get_service_reports_an_unknown_name() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-Service",
        vec![("Name", text("nope"))],
        vec![],
    );
    assert_eq!(
        out.errors[0].message,
        "Cannot find any service with service name 'nope'."
    );
    assert_eq!(
        out.errors[0].exception_type,
        "Microsoft.PowerShell.Commands.ServiceCommandException"
    );
}

#[test]
pub(super) fn start_stop_and_restart_service_run_the_stages() {
    for (cmdlet, stage) in [
        ("Start-Service", "start"),
        ("Stop-Service", "stop"),
        ("Restart-Service", "restart"),
    ] {
        let out = run_in(
            service_context(),
            &registry(),
            cmdlet,
            vec![("Name", text("cron"))],
            vec![],
        );
        assert_eq!(
            out.programs(),
            vec![
                r#"services name: "cron""#.to_owned(),
                format!(r#"services name: "cron" |> {stage}"#)
            ],
            "{cmdlet}"
        );
        assert_eq!(
            out.context.asked,
            vec![("Cron (cron)".to_owned(), cmdlet.to_owned())]
        );
    }
}

#[test]
pub(super) fn service_change_what_if_runs_a_preview_and_pass_thru_describes() {
    let mut context = service_context();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Stop-Service",
        vec![("Name", text("cron")), ("PassThru", on())],
        vec![],
    );
    assert!(out.calls()[1].preview);
    assert!(out.output.is_empty());
    let out = run_in(
        service_context(),
        &registry(),
        "Start-Service",
        vec![("Name", text("cron")), ("PassThru", on())],
        vec![],
    );
    assert_eq!(out.programs().len(), 3);
    assert_eq!(out.output.len(), 1);
}

#[test]
pub(super) fn start_service_from_a_service_object() {
    let out = run_in(
        service_context(),
        &registry(),
        "Start-Service",
        vec![("InputObject", object(vec![("Name", text("cron"))]))],
        vec![],
    );
    assert_eq!(out.programs()[1], r#"services name: "cron" |> start"#);
}

#[test]
pub(super) fn set_service_maps_the_startup_type_and_status() {
    let run = |parameters: Vec<(&str, Value)>| -> Outcome {
        let mut all = vec![("Name", text("cron"))];
        all.extend(parameters);
        run_in(FakeContext::new(), &registry(), "Set-Service", all, vec![])
    };
    assert_eq!(
        run(vec![("StartupType", text("Disabled"))]).programs(),
        vec![r#"services name: "cron" |> disable"#]
    );
    assert_eq!(
        run(vec![
            ("StartupType", text("Automatic")),
            ("Status", text("Running"))
        ])
        .programs(),
        vec![
            r#"services name: "cron" |> enable"#,
            r#"services name: "cron" |> start"#
        ]
    );
    assert_eq!(
        run(vec![("Status", text("Stopped"))]).programs(),
        vec![r#"services name: "cron" |> stop"#]
    );
    assert!(run(vec![("StartupType", text("Manual"))]).failure.is_some());
    assert!(run(vec![("Status", text("Paused"))]).failure.is_some());
    assert!(run(vec![("Description", text("x"))]).failure.is_some());
}

#[test]
pub(super) fn services_without_an_engine_command_report_it() {
    for cmdlet in [
        "Suspend-Service",
        "Resume-Service",
        "New-Service",
        "Remove-Service",
    ] {
        let out = run_in(
            FakeContext::new(),
            &registry(),
            cmdlet,
            vec![("Name", text("cron")), ("BinaryPathName", text("/bin/x"))],
            vec![],
        );
        assert_eq!(
            failure_of(&out).nurt_code,
            Some("E_NOT_IMPLEMENTED"),
            "{cmdlet}"
        );
    }
}

// ---------------------------------------------------------------- the computer

#[test]
pub(super) fn restart_and_stop_computer_run_the_power_commands() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Restart-Computer",
        vec![],
        vec![],
    );
    assert_eq!(out.programs(), vec!["power.restart"]);
    assert_eq!(
        out.context.asked,
        vec![("localhost".to_owned(), "Restart-Computer".to_owned())]
    );
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Restart-Computer",
        vec![("Delay", Value::Int32(60))],
        vec![],
    );
    assert_eq!(out.programs(), vec!["power.restart delay: 60s"]);
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Stop-Computer",
        vec![],
        vec![],
    );
    assert_eq!(out.programs(), vec!["power.shutdown"]);
}

#[test]
pub(super) fn power_what_if_runs_a_preview_and_remote_names_are_refused() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(context, &registry(), "Stop-Computer", vec![], vec![]);
    assert!(out.calls()[0].preview);
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Restart-Computer",
        vec![("ComputerName", text("other"))],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
pub(super) fn time_zone_cmdlets() {
    let context = FakeContext::new();
    gw(&context).answer("host", vec![json!({"timezone": "Europe/Warsaw"})]);
    let mut out = run_in(context, &registry(), "Get-TimeZone", vec![], vec![]);
    assert_eq!(out.programs(), vec!["host"]);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Id"), "Europe/Warsaw");
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Set-TimeZone",
        vec![("Id", text("Europe/London"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"clock.timezone_set "Europe/London""#]
    );
}

#[test]
pub(super) fn get_computer_info_reads_the_host_record() {
    let context = FakeContext::new();
    gw(&context).answer(
        "host",
        vec![
            json!({"hostname": "box", "os": "linux", "os_version": "13", "architecture": "x86_64",
                    "cpus": 8, "memory_total": 1024, "user": "u", "timezone": "UTC"}),
        ],
    );
    let mut out = run_in(context, &registry(), "Get-ComputerInfo", vec![], vec![]);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "CsName"), "box");
    assert_eq!(property(&mut out.context, &value, "OsName"), "Linux");
    assert_eq!(
        property(&mut out.context, &value, "OsArchitecture"),
        "x86_64"
    );
    assert_eq!(
        property(&mut out.context, &value, "CsNumberOfLogicalProcessors"),
        "8"
    );
    let context = FakeContext::new();
    gw(&context).answer("host", vec![json!({"hostname": "box", "os": "linux"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-ComputerInfo",
        vec![("Property", text("CsName"))],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "CsName"), "box");
    assert_eq!(property(&mut out.context, &value, "OsName"), "<missing>");
}

#[test]
pub(super) fn clipboard_cmdlets_report_that_the_engine_has_no_command() {
    for cmdlet in ["Get-Clipboard", "Set-Clipboard"] {
        let out = run_in(
            FakeContext::new(),
            &registry(),
            cmdlet,
            vec![("Value", text("x"))],
            vec![],
        );
        assert_eq!(
            failure_of(&out).nurt_code,
            Some("E_NOT_IMPLEMENTED"),
            "{cmdlet}"
        );
    }
}

#[test]
pub(super) fn test_connection_pings_and_reports_each_reply() {
    let context = FakeContext::new();
    gw(&context).answer(
        "network.ping",
        vec![json!({"host": "example.org", "address": "93.184.216.34", "sent": 4, "received": 3, "rtt_avg": 10.4})],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Test-Connection",
        vec![("TargetName", text("example.org"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"network.ping "example.org" count: 4 timeout: 2s"#]
    );
    assert_eq!(
        names_of(&mut out, "Status"),
        vec!["Success", "Success", "Success", "TimedOut"]
    );
    let first = out.output[0].clone();
    assert_eq!(
        property(&mut out.context, &first, "Destination"),
        "example.org"
    );
    assert_eq!(
        property(&mut out.context, &first, "Address"),
        "93.184.216.34"
    );
    assert_eq!(property(&mut out.context, &first, "Latency"), "10");
}

#[test]
pub(super) fn test_connection_options() {
    let context = FakeContext::new();
    gw(&context).answer("network.ping", vec![json!({"sent": 2, "received": 2})]);
    let out = run_in(
        context,
        &registry(),
        "Test-Connection",
        vec![
            ("TargetName", text("h")),
            ("Count", Value::Int32(2)),
            ("TimeoutSeconds", Value::Int32(1)),
            ("Quiet", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"network.ping "h" count: 2 timeout: 1s"#]
    );
    assert_eq!(out.output, vec![Value::Bool(true)]);
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Test-Connection",
        vec![("TargetName", text("h")), ("Quiet", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Bool(false)]);
}

#[test]
pub(super) fn resolve_dns_name_reads_the_records() {
    let context = FakeContext::new();
    gw(&context).answer(
        "network.resolve",
        vec![json!({"name": "example.org", "type": "A", "value": "93.184.216.34", "ttl": 300_000})],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Resolve-DnsName",
        vec![("Name", text("example.org"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"network.resolve "example.org" type: a"#]
    );
    let value = out.output[0].clone();
    assert_eq!(
        property(&mut out.context, &value, "IPAddress"),
        "93.184.216.34"
    );
    assert_eq!(property(&mut out.context, &value, "Type"), "A");
    assert_eq!(property(&mut out.context, &value, "TTL"), "300");
    assert_eq!(property(&mut out.context, &value, "Name"), "example.org");
}

#[test]
pub(super) fn resolve_dns_name_type_server_and_errors() {
    let context = FakeContext::new();
    gw(&context).answer(
        "network.resolve",
        vec![json!({"name": "x", "type": "MX", "value": "10 mail.x", "ttl": 60_000})],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Resolve-DnsName",
        vec![
            ("Name", text("x")),
            ("Type", text("MX")),
            ("Server", text("8.8.8.8")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"network.resolve "x" type: mx server: "8.8.8.8""#]
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "NameExchange"), "mail.x");
    assert_eq!(property(&mut out.context, &value, "Preference"), "10");
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Resolve-DnsName",
        vec![("Name", text("nope.invalid"))],
        vec![],
    );
    assert_eq!(out.errors.len(), 1);
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Resolve-DnsName",
        vec![("Name", text("x")), ("Type", text("SRV"))],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
pub(super) fn test_net_connection_pings_and_refuses_ports() {
    let context = FakeContext::new();
    gw(&context).answer(
        "network.ping",
        vec![json!({"sent": 1, "received": 1, "address": "1.2.3.4", "rtt_avg": 5.0})],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Test-NetConnection",
        vec![("ComputerName", text("example.org"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"network.ping "example.org" count: 1"#]
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "PingSucceeded"), "True");
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Test-NetConnection",
        vec![
            ("ComputerName", text("example.org")),
            ("Port", Value::Int32(443)),
        ],
        vec![],
    );
    assert_eq!(failure_of(&out).nurt_code, Some("E_NOT_IMPLEMENTED"));
    let context = FakeContext::new();
    gw(&context).answer("network.ping", vec![json!({"sent": 1, "received": 0})]);
    let out = run_in(
        context,
        &registry(),
        "Test-NetConnection",
        vec![
            ("ComputerName", text("h")),
            ("InformationLevel", text("Quiet")),
        ],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Bool(false)]);
}

#[test]
pub(super) fn invoke_item_opens_with_the_default_program() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Invoke-Item",
        vec![("Path", text("/tmp/a.pdf"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"run ["xdg-open", "/tmp/a.pdf"] background: true"#]
    );
    assert_eq!(
        out.context.asked,
        vec![("/tmp/a.pdf".to_owned(), "Invoke Item".to_owned())]
    );
    let mut context = FakeContext::new();
    context.os = Platform::MacOs;
    let out = run_in(
        context,
        &registry(),
        "Invoke-Item",
        vec![("Path", text("/tmp/a.pdf"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"run ["open", "/tmp/a.pdf"] background: true"#]
    );
}

// ---------------------------------------------------------------- registration

#[test]
pub(super) fn every_management_cmdlet_is_registered_with_its_aliases() {
    let registry = registry();
    for name in [
        "Get-ChildItem",
        "Get-Item",
        "Get-ItemProperty",
        "Get-ItemPropertyValue",
        "Set-ItemProperty",
        "New-ItemProperty",
        "Remove-ItemProperty",
        "Test-Path",
        "Copy-Item",
        "Move-Item",
        "Remove-Item",
        "Rename-Item",
        "New-Item",
        "Clear-Item",
        "Invoke-Item",
        "Resolve-Path",
        "Convert-Path",
        "Split-Path",
        "Join-Path",
        "Get-Process",
        "Stop-Process",
        "Wait-Process",
        "Start-Process",
        "Get-Service",
        "Start-Service",
        "Stop-Service",
        "Restart-Service",
        "Suspend-Service",
        "Resume-Service",
        "Set-Service",
        "New-Service",
        "Remove-Service",
        "Get-ComputerInfo",
        "Restart-Computer",
        "Stop-Computer",
        "Get-TimeZone",
        "Set-TimeZone",
        "Get-Clipboard",
        "Set-Clipboard",
        "Test-Connection",
        "Resolve-DnsName",
        "Test-NetConnection",
        "Get-PSProvider",
    ] {
        assert!(registry.get(name).is_some(), "{name} is not registered");
    }
    assert_eq!(registry.alias_target("gci"), Some("Get-ChildItem"));
    assert_eq!(registry.alias_target("ri"), Some("Remove-Item"));
    assert_eq!(registry.alias_target("gps"), Some("Get-Process"));
    assert_eq!(registry.alias_target("saps"), Some("Start-Process"));
    assert_eq!(registry.alias_target("sasv"), Some("Start-Service"));
    assert_eq!(registry.alias_target("tnc"), Some("Test-NetConnection"));
    assert_eq!(registry.alias_target("ls"), None);
    assert_eq!(registry.alias_target("rm"), None);
    assert_eq!(registry.alias_target("ps"), None);
}

#[test]
pub(super) fn windows_only_aliases_of_the_management_cmdlets() {
    let mut windows = nurt_ps_runtime::CommandRegistry::new();
    nurt_ps_cmdlets::register(&mut windows, Platform::Windows);
    assert_eq!(windows.alias_target("ls"), Some("Get-ChildItem"));
    assert_eq!(windows.alias_target("rm"), Some("Remove-Item"));
    assert_eq!(windows.alias_target("ps"), Some("Get-Process"));
    assert_eq!(windows.alias_target("kill"), Some("Stop-Process"));
    assert_eq!(windows.alias_target("cp"), Some("Copy-Item"));
    assert_eq!(windows.alias_target("mv"), Some("Move-Item"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
