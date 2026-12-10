// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_cim_events_packages
// Responsibility:   Tests of the CimCmdlets, Get-WinEvent, Get-EventLog, PackageManagement and Get-HotFix cmdlets.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `CimCmdlets`, `Get-WinEvent`, `Get-EventLog`,
//! `PackageManagement` and `Get-HotFix` cmdlets.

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

use harness::{Harness, arr, first_type, prop, table, unknown_command};
use nurt_ps_runtime::value::DateTimeKind;
use nurt_ps_runtime::{Platform, PsDateTime, Value};
use serde_json::json;

fn os() -> Harness {
    Harness::new().respond("windows.cim", "cim_os.json")
}

#[test]
fn get_cim_instance_queries_a_class() {
    let outcome = os()
        .text("ClassName", "Win32_OperatingSystem")
        .run("Get-CimInstance");
    assert_eq!(
        outcome.texts(),
        vec!["windows.cim \"Win32_OperatingSystem\""]
    );
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_cim_instance_returns_the_properties_of_the_instance() {
    let outcome = os()
        .text("ClassName", "Win32_OperatingSystem")
        .run("Get-CimInstance");
    let instance = &outcome.outputs[0];
    assert_eq!(prop(instance, "Caption"), "Microsoft Windows 11 Pro");
    assert_eq!(prop(instance, "Version"), "10.0.26100");
    assert_eq!(prop(instance, "PSComputerName"), "$null");
}

#[test]
fn get_cim_instance_names_the_cim_class() {
    let outcome = os()
        .text("ClassName", "Win32_OperatingSystem")
        .run("Get-CimInstance");
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "Microsoft.Management.Infrastructure.CimInstance#root/cimv2/Win32_OperatingSystem"
    );
}

#[test]
fn get_cim_instance_passes_the_filter() {
    let outcome = os()
        .text("ClassName", "Win32_Service")
        .text("Filter", "State = 'Running'")
        .run("Get-CimInstance");
    assert_eq!(
        outcome.texts(),
        vec!["windows.cim \"Win32_Service\" where: \"State = 'Running'\""]
    );
}

#[test]
fn get_cim_instance_passes_the_namespace_and_normalizes_it() {
    let outcome = os()
        .text("ClassName", "MSFT_Disk")
        .text("Namespace", "root\\Microsoft\\Windows\\Storage")
        .run("Get-CimInstance");
    assert_eq!(
        outcome.texts(),
        vec!["windows.cim \"MSFT_Disk\" namespace: \"root/Microsoft/Windows/Storage\""]
    );
}

#[test]
fn get_cim_instance_passes_the_properties() {
    let outcome = os()
        .text("ClassName", "Win32_Process")
        .arg("Property", arr(&["ProcessId", "CommandLine"]))
        .run("Get-CimInstance");
    assert_eq!(
        outcome.texts(),
        vec!["windows.cim \"Win32_Process\" properties: [\"ProcessId\", \"CommandLine\"]"]
    );
}

#[test]
fn get_cim_instance_translates_a_wql_query() {
    let outcome = os()
        .text(
            "Query",
            "SELECT ProcessId, Name FROM Win32_Process WHERE Name = 'svchost.exe'",
        )
        .run("Get-CimInstance");
    assert_eq!(
        outcome.texts(),
        vec![
            "windows.cim \"Win32_Process\" where: \"Name = 'svchost.exe'\" properties: [\"ProcessId\", \"Name\"]"
        ]
    );
}

#[test]
fn get_cim_instance_translates_a_query_without_a_condition() {
    let outcome = os()
        .text("Query", "select * from Win32_BIOS")
        .run("Get-CimInstance");
    assert_eq!(outcome.texts(), vec!["windows.cim \"Win32_BIOS\""]);
}

#[test]
fn get_cim_instance_refuses_a_query_it_cannot_translate() {
    let outcome = os()
        .text("Query", "ASSOCIATORS OF {Win32_Process.Handle=4}")
        .run("Get-CimInstance");
    assert!(outcome.result.is_err());
    assert!(outcome.programs.is_empty());
}

#[test]
fn get_cim_instance_refuses_class_and_query_together() {
    let outcome = os()
        .text("ClassName", "A")
        .text("Query", "SELECT * FROM B")
        .run("Get-CimInstance");
    assert!(outcome.result.is_err());
}

#[test]
fn get_cim_instance_needs_a_class() {
    let outcome = os().run("Get-CimInstance");
    assert!(outcome.result.is_err());
}

#[test]
fn get_cim_instance_remote_computer_is_unsupported() {
    let outcome = os()
        .text("ClassName", "Win32_BIOS")
        .text("ComputerName", "server01")
        .run("Get-CimInstance");
    assert_eq!(outcome.code(), Some("E_PSRP_UNSUPPORTED"));
    assert!(outcome.programs.is_empty());
}

#[test]
fn get_cim_instance_local_computer_names_are_accepted() {
    for name in [".", "localhost", "WS01"] {
        let outcome = os()
            .text("ClassName", "Win32_BIOS")
            .text("ComputerName", name)
            .run("Get-CimInstance");
        assert!(outcome.result.is_ok(), "{name}");
    }
}

#[test]
fn get_cim_instance_is_not_registered_on_linux() {
    let outcome = os()
        .platform(Platform::Linux)
        .text("ClassName", "Win32_BIOS")
        .run("Get-CimInstance");
    assert!(outcome.result.is_err());
    assert!(outcome.message().contains("not registered"));
}

#[test]
fn get_wmi_object_is_a_compatibility_alias() {
    let outcome = os()
        .text("Class", "Win32_OperatingSystem")
        .run("Get-WmiObject");
    assert_eq!(
        outcome.texts(),
        vec!["windows.cim \"Win32_OperatingSystem\""]
    );
    assert_eq!(
        prop(&outcome.outputs[0], "Caption"),
        "Microsoft Windows 11 Pro"
    );
}

#[test]
fn get_wmi_object_takes_a_filter_and_a_namespace() {
    let outcome = os()
        .text("Class", "Win32_Service")
        .text("Filter", "Name = 'Spooler'")
        .text("Namespace", "root\\cimv2")
        .run("Get-WmiObject");
    assert_eq!(
        outcome.texts(),
        vec!["windows.cim \"Win32_Service\" where: \"Name = 'Spooler'\""]
    );
}

#[test]
fn invoke_cim_method_calls_a_static_method() {
    let outcome = Harness::new()
        .respond_with("windows.cim", vec![json!({"return_value": 0})])
        .text("ClassName", "Win32_Process")
        .text("MethodName", "Create")
        .arg(
            "Arguments",
            table(vec![("CommandLine", Value::from("notepad.exe"))]),
        )
        .run("Invoke-CimMethod");
    assert_eq!(
        outcome.program(),
        "windows.cim \"Win32_Process\" invoke: \"Create\" arguments: {\"CommandLine\": \"notepad.exe\"}"
    );
    assert_eq!(prop(&outcome.outputs[0], "ReturnValue"), "0");
    assert_eq!(outcome.asked[0].1, "Invoke-CimMethod");
}

#[test]
fn invoke_cim_method_renders_integers_and_booleans() {
    let outcome = Harness::new()
        .text("ClassName", "Win32_Process")
        .text("MethodName", "Terminate")
        .arg(
            "Arguments",
            table(vec![
                ("Reason", Value::Int32(1)),
                ("Force", Value::Bool(true)),
            ]),
        )
        .run("Invoke-CimMethod");
    assert!(
        outcome
            .program()
            .ends_with("arguments: {\"Reason\": 1, \"Force\": true}")
    );
}

#[test]
fn invoke_cim_method_on_an_instance_selects_it() {
    let instance = Harness::new()
        .respond_with(
            "windows.cim",
            vec![json!({"class": "Win32_Service", "properties": {"Name": "Spooler"}})],
        )
        .text("ClassName", "Win32_Service")
        .run("Get-CimInstance");
    let outcome = Harness::new()
        .arg("InputObject", instance.outputs[0].clone())
        .text("MethodName", "StopService")
        .run("Invoke-CimMethod");
    assert_eq!(
        outcome.program(),
        "windows.cim \"Win32_Service\" where: \"Name = 'Spooler'\" invoke: \"StopService\""
    );
}

#[test]
fn invoke_cim_method_under_what_if_runs_a_preview() {
    let outcome = Harness::new()
        .text("ClassName", "Win32_Process")
        .text("MethodName", "Create")
        .what_if()
        .run("Invoke-CimMethod");
    assert!(outcome.programs[0].1);
    assert!(outcome.outputs.is_empty());
}

#[test]
fn invoke_cim_method_needs_a_class_or_an_instance() {
    let outcome = Harness::new()
        .text("MethodName", "Create")
        .run("Invoke-CimMethod");
    assert!(outcome.result.is_err());
}

#[test]
fn get_cim_class_queries_the_meta_class() {
    let outcome = Harness::new()
        .respond_with(
            "windows.cim",
            vec![json!({"__CLASS": "Win32_Process", "__SUPERCLASS": "CIM_Process"})],
        )
        .text("ClassName", "Win32_Process")
        .run("Get-CimClass");
    assert_eq!(
        outcome.program(),
        "windows.cim \"meta_class\" where: \"__CLASS = 'Win32_Process'\""
    );
    assert_eq!(prop(&outcome.outputs[0], "CimClassName"), "Win32_Process");
    assert_eq!(
        prop(&outcome.outputs[0], "CimSuperClassName"),
        "CIM_Process"
    );
}

#[test]
fn get_cim_class_filters_by_wildcard() {
    let outcome = Harness::new()
        .respond_with(
            "windows.cim",
            vec![
                json!({"__CLASS": "Win32_Process"}),
                json!({"__CLASS": "Win32_Service"}),
                json!({"__CLASS": "CIM_Process"}),
            ],
        )
        .text("ClassName", "Win32_*")
        .run("Get-CimClass");
    assert_eq!(outcome.program(), "windows.cim \"meta_class\"");
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn new_cim_session_for_the_local_computer() {
    let outcome = Harness::new()
        .text("ComputerName", "localhost")
        .run("New-CimSession");
    assert!(outcome.programs.is_empty());
    assert_eq!(prop(&outcome.outputs[0], "ComputerName"), "localhost");
    assert_eq!(prop(&outcome.outputs[0], "Protocol"), "Local");
}

#[test]
fn new_cim_session_for_a_remote_computer_is_unsupported() {
    let outcome = Harness::new()
        .text("ComputerName", "server01")
        .run("New-CimSession");
    assert_eq!(outcome.code(), Some("E_PSRP_UNSUPPORTED"));
    assert!(outcome.message().contains("server01"));
}

#[test]
fn get_cim_instance_accepts_a_local_session() {
    let session = Harness::new()
        .text("ComputerName", "localhost")
        .run("New-CimSession")
        .outputs
        .remove(0);
    let ok = os()
        .text("ClassName", "Win32_BIOS")
        .arg("CimSession", session)
        .run("Get-CimInstance");
    assert!(ok.result.is_ok());
}

fn events() -> Harness {
    Harness::new().respond("logs", "logs.json")
}

#[test]
fn get_win_event_reads_a_log() {
    let outcome = events().text("LogName", "System").run("Get-WinEvent");
    assert_eq!(outcome.texts(), vec!["logs unit: \"System\""]);
    assert_eq!(outcome.outputs.len(), 3);
}

#[test]
fn get_win_event_shapes_an_event() {
    let outcome = events().text("LogName", "System").run("Get-WinEvent");
    let event = &outcome.outputs[0];
    assert_eq!(prop(event, "Id"), "7034");
    assert_eq!(prop(event, "ProviderName"), "Service Control Manager");
    assert_eq!(prop(event, "LogName"), "System");
    assert_eq!(prop(event, "LevelDisplayName"), "Error");
    assert_eq!(prop(event, "Level"), "2");
    assert_eq!(
        prop(event, "Message"),
        "The Spooler service terminated unexpectedly."
    );
    assert_eq!(
        first_type(event),
        "System.Diagnostics.Eventing.Reader.EventLogRecord"
    );
}

#[test]
fn get_win_event_converts_the_time_to_a_date() {
    let outcome = events().text("LogName", "System").run("Get-WinEvent");
    let Value::Object(object) = &outcome.outputs[0] else {
        panic!("not an object");
    };
    let Some(nurt_ps_runtime::PsMember::NoteProperty { value, .. }) = object.member("TimeCreated")
    else {
        panic!("no TimeCreated");
    };
    let expected = PsDateTime::new(
        nurt_ps_runtime::value::UNIX_EPOCH_TICKS + 1_796_292_000 * 10_000_000,
        DateTimeKind::Utc,
    );
    assert_eq!(value, Value::DateTime(expected));
}

#[test]
fn get_win_event_filters_by_provider() {
    let outcome = events()
        .text("ProviderName", "Application Error")
        .run("Get-WinEvent");
    assert_eq!(outcome.texts(), vec!["logs source: \"Application Error\""]);
}

#[test]
fn get_win_event_filters_by_id() {
    let outcome = events()
        .text("LogName", "System")
        .arg("Id", Value::Int32(1))
        .run("Get-WinEvent");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(
        prop(&outcome.outputs[0], "ProviderName"),
        "Microsoft-Windows-Kernel-General"
    );
}

#[test]
fn get_win_event_passes_the_least_severe_level() {
    let outcome = events()
        .text("LogName", "System")
        .arg(
            "Level",
            Value::array(vec![Value::Int32(1), Value::Int32(2)]),
        )
        .run("Get-WinEvent");
    assert_eq!(outcome.texts(), vec!["logs unit: \"System\" level: error"]);
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_win_event_passes_times_and_a_limit() {
    let start = PsDateTime::new(
        nurt_ps_runtime::value::UNIX_EPOCH_TICKS + 1_796_083_200 * 10_000_000,
        DateTimeKind::Utc,
    );
    let outcome = events()
        .text("LogName", "Application")
        .arg("StartTime", Value::DateTime(start))
        .arg("MaxEvents", Value::Int32(5))
        .run("Get-WinEvent");
    assert_eq!(
        outcome.texts(),
        vec!["logs unit: \"Application\" since: \"2026-12-01T00:00:00Z\" limit: 5"]
    );
}

#[test]
fn get_win_event_reads_a_filter_hashtable() {
    let outcome = events()
        .arg(
            "FilterHashtable",
            table(vec![
                ("LogName", Value::from("System")),
                ("ProviderName", Value::from("Service Control Manager")),
                ("Id", Value::Int32(7034)),
            ]),
        )
        .run("Get-WinEvent");
    assert_eq!(
        outcome.texts(),
        vec!["logs unit: \"System\" source: \"Service Control Manager\""]
    );
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_win_event_reads_each_log_of_a_list() {
    let outcome = events()
        .arg("LogName", arr(&["System", "Application"]))
        .run("Get-WinEvent");
    assert_eq!(outcome.programs.len(), 2);
}

#[test]
fn get_win_event_without_a_log_reads_the_default_logs() {
    let outcome = events().run("Get-WinEvent");
    assert_eq!(outcome.texts(), vec!["logs"]);
}

#[test]
fn get_win_event_works_on_linux() {
    let outcome = events()
        .platform(Platform::Linux)
        .text("LogName", "ssh")
        .run("Get-WinEvent");
    assert_eq!(outcome.outputs.len(), 3);
}

#[test]
fn get_event_log_maps_entry_types() {
    let outcome = events().text("LogName", "System").run("Get-EventLog");
    assert_eq!(outcome.texts(), vec!["logs unit: \"System\""]);
    assert_eq!(prop(&outcome.outputs[0], "EntryType"), "Error");
    assert_eq!(prop(&outcome.outputs[1], "EntryType"), "Information");
    assert_eq!(prop(&outcome.outputs[2], "EntryType"), "Warning");
    assert_eq!(
        prop(&outcome.outputs[0], "Source"),
        "Service Control Manager"
    );
    assert_eq!(prop(&outcome.outputs[0], "InstanceID"), "7034");
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "System.Diagnostics.EventLogEntry"
    );
}

#[test]
fn get_event_log_newest_sets_the_limit() {
    let outcome = events()
        .text("LogName", "System")
        .arg("Newest", Value::Int32(10))
        .run("Get-EventLog");
    assert_eq!(outcome.texts(), vec!["logs unit: \"System\" limit: 10"]);
}

#[test]
fn get_event_log_filters_entry_types() {
    let outcome = events()
        .text("LogName", "System")
        .text("EntryType", "Warning")
        .run("Get-EventLog");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "Source"), "Application Error");
}

#[test]
fn get_event_log_filters_by_source_and_message() {
    let outcome = events()
        .text("LogName", "System")
        .text("Source", "Service Control Manager")
        .text("Message", "*Spooler*")
        .run("Get-EventLog");
    assert_eq!(
        outcome.texts(),
        vec!["logs unit: \"System\" source: \"Service Control Manager\""]
    );
    assert_eq!(outcome.outputs.len(), 1);
}

fn packages() -> Harness {
    Harness::new().respond("package.", "packages.json")
}

#[test]
fn get_package_lists_installed_packages() {
    let outcome = packages().run("Get-Package");
    assert_eq!(outcome.texts(), vec!["package.list"]);
    assert_eq!(outcome.outputs.len(), 2);
    let package = &outcome.outputs[0];
    assert_eq!(prop(package, "Name"), "git");
    assert_eq!(prop(package, "Version"), "2.45.0");
    assert_eq!(prop(package, "ProviderName"), "winget");
    assert_eq!(prop(package, "Status"), "Installed");
    assert_eq!(
        first_type(package),
        "Microsoft.PackageManagement.Packaging.SoftwareIdentity"
    );
}

#[test]
fn get_package_filters_by_name() {
    let outcome = packages().text("Name", "7*").run("Get-Package");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_package_passes_a_known_provider_as_the_manager() {
    let outcome = packages().text("ProviderName", "winget").run("Get-Package");
    assert_eq!(outcome.texts(), vec!["package.list manager: winget"]);
}

#[test]
fn get_package_ignores_a_powershell_provider() {
    let outcome = packages().text("ProviderName", "NuGet").run("Get-Package");
    assert_eq!(outcome.texts(), vec!["package.list"]);
}

#[test]
fn get_package_filters_by_version() {
    let outcome = packages()
        .text("RequiredVersion", "24.08")
        .run("Get-Package");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "Name"), "7zip");
}

#[test]
fn find_package_searches_the_repositories() {
    let outcome = packages().text("Name", "git").run("Find-Package");
    assert_eq!(outcome.texts(), vec!["package.search \"git\""]);
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn find_package_needs_a_name() {
    let outcome = packages().run("Find-Package");
    assert!(outcome.result.is_err());
}

#[test]
fn install_package_installs_names() {
    let outcome = Harness::new()
        .arg("Name", arr(&["git", "7zip"]))
        .run("Install-Package");
    assert_eq!(outcome.program(), "package.install [\"git\", \"7zip\"]");
    assert_eq!(outcome.outputs.len(), 2);
    assert_eq!(prop(&outcome.outputs[0], "Status"), "Installed");
}

#[test]
fn install_package_passes_version_and_manager() {
    let outcome = Harness::new()
        .text("Name", "git")
        .text("RequiredVersion", "2.45.0")
        .text("ProviderName", "choco")
        .run("Install-Package");
    assert_eq!(
        outcome.program(),
        "package.install [\"git\"] version: \"2.45.0\" manager: choco"
    );
    assert_eq!(prop(&outcome.outputs[0], "Version"), "2.45.0");
}

#[test]
fn install_package_under_what_if_is_a_preview() {
    let outcome = Harness::new()
        .text("Name", "git")
        .what_if()
        .run("Install-Package");
    assert!(outcome.programs[0].1);
    assert!(outcome.outputs.is_empty());
}

#[test]
fn uninstall_package_removes_names() {
    let outcome = Harness::new()
        .text("Name", "git")
        .text("ProviderName", "apt")
        .run("Uninstall-Package");
    assert_eq!(outcome.program(), "package.remove [\"git\"] manager: apt");
    assert_eq!(
        outcome.asked,
        vec![("git".to_owned(), "Uninstall-Package".to_owned())]
    );
}

#[test]
fn package_cmdlets_exist_on_linux() {
    let outcome = Harness::new()
        .platform(Platform::Linux)
        .text("Name", "curl")
        .run("Install-Package");
    assert!(outcome.result.is_ok());
}

#[test]
fn get_hot_fix_reads_quick_fixes() {
    let outcome = Harness::new()
        .respond("windows.cim", "hotfix.json")
        .run("Get-HotFix");
    assert_eq!(
        outcome.texts(),
        vec!["windows.cim \"Win32_QuickFixEngineering\""]
    );
    let fix = &outcome.outputs[0];
    assert_eq!(prop(fix, "HotFixID"), "KB5034123");
    assert_eq!(prop(fix, "Description"), "Security Update");
    assert_eq!(prop(fix, "Source"), "WS01");
    assert_eq!(prop(fix, "InstalledBy"), "NT AUTHORITY\\SYSTEM");
}

#[test]
fn get_hot_fix_filters_by_id() {
    let hit = Harness::new()
        .respond("windows.cim", "hotfix.json")
        .text("Id", "KB5034123")
        .run("Get-HotFix");
    assert_eq!(hit.outputs.len(), 1);
    let miss = Harness::new()
        .respond("windows.cim", "hotfix.json")
        .text("Id", "KB1")
        .run("Get-HotFix");
    assert!(miss.outputs.is_empty());
}

#[test]
fn get_hot_fix_is_windows_only() {
    let outcome = Harness::new().platform(Platform::Linux).run("Get-HotFix");
    assert!(outcome.message().contains("not registered"));
}

#[test]
fn engine_without_windows_cim_reports_the_command() {
    let outcome = Harness::new()
        .fail("windows.cim", unknown_command("windows.cim"))
        .text("ClassName", "Win32_BIOS")
        .run("Get-CimInstance");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("windows.cim"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
