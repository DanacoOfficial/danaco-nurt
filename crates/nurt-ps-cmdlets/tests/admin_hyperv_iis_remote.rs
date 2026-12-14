// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_hyperv_iis_remote
// Responsibility:   Tests of the Hyper-V, IIS and remote execution cmdlets.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `Hyper-V`, `IISAdministration`, `WebAdministration` and
//! remote execution cmdlets.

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
use nurt_ps_cmdlets::admin::iis::{get_item, parse_provider_path, set_item_property};
use nurt_ps_cmdlets::admin::remote::remote_script;
use nurt_ps_runtime::{Platform, Value};
use serde_json::json;

fn machines() -> Vec<serde_json::Value> {
    vec![
        json!({"properties": {"Name": "guid-1", "ElementName": "web01", "EnabledState": 2, "State": "running", "OnTimeInMilliseconds": 90000}}),
        json!({"properties": {"Name": "guid-2", "ElementName": "db01", "EnabledState": 3, "State": "off", "OnTimeInMilliseconds": 0}}),
    ]
}

fn vms() -> Harness {
    Harness::new().respond_with("vm.list", machines())
}

#[test]
fn get_vm_lists_machines() {
    let outcome = vms().run("Get-VM");
    assert_eq!(outcome.texts(), vec!["vm.list kind: machine"]);
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_vm_shapes_a_machine() {
    let outcome = vms().run("Get-VM");
    let vm = &outcome.outputs[0];
    assert_eq!(prop(vm, "Name"), "web01");
    assert_eq!(prop(vm, "State"), "Running");
    assert_eq!(prop(vm, "Status"), "Operating normally");
    assert_eq!(prop(vm, "Version"), "11.0");
    assert_eq!(prop(vm, "CPUUsage"), "0");
    assert_eq!(prop(vm, "MemoryAssigned"), "0");
    assert_eq!(first_type(vm), "Microsoft.HyperV.PowerShell.VirtualMachine");
    assert_eq!(prop(&outcome.outputs[1], "State"), "Off");
}

#[test]
fn get_vm_by_name_passes_the_pattern() {
    let outcome = vms().text("Name", "web*").run("Get-VM");
    assert_eq!(
        outcome.texts(),
        vec!["vm.list kind: machine name: \"web*\""]
    );
}

#[test]
fn get_vm_reports_an_unknown_name() {
    let outcome = Harness::new().text("Name", "missing").run("Get-VM");
    assert_eq!(outcome.errors.len(), 1);
    assert!(outcome.errors[0].message.contains("missing"));
}

#[test]
fn get_vm_remote_computer_is_unsupported() {
    let outcome = vms().text("ComputerName", "hv02").run("Get-VM");
    assert_eq!(outcome.code(), Some("E_PSRP_UNSUPPORTED"));
}

#[test]
fn get_vm_is_windows_only() {
    let outcome = vms().platform(Platform::Linux).run("Get-VM");
    assert!(outcome.message().contains("not registered"));
}

#[test]
fn get_vm_without_the_command_is_not_implemented() {
    let outcome = Harness::new()
        .fail("vm.list", unknown_command("vm.list"))
        .run("Get-VM");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("vm.list"));
}

#[test]
fn start_vm_starts() {
    let outcome = Harness::new().text("Name", "web01").run("Start-VM");
    assert_eq!(outcome.program(), "vm.power \"web01\" action: start");
    assert_eq!(
        outcome.asked,
        vec![("web01".to_owned(), "Start-VM".to_owned())]
    );
}

#[test]
fn start_vm_passthru_returns_the_machine() {
    let outcome = vms()
        .text("Name", "web01")
        .switch("Passthru")
        .run("Start-VM");
    assert_eq!(outcome.texts()[1], "vm.list kind: machine name: \"web01\"");
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn start_vm_accepts_a_machine_object() {
    let found = vms().run("Get-VM");
    let outcome = Harness::new()
        .arg("VM", found.outputs[1].clone())
        .run("Start-VM");
    assert_eq!(outcome.program(), "vm.power \"db01\" action: start");
}

#[test]
fn start_vm_takes_the_machine_from_the_pipeline() {
    let found = vms().run("Get-VM");
    let outcome = Harness::new()
        .input(found.outputs[0].clone())
        .run("Start-VM");
    assert_eq!(outcome.program(), "vm.power \"web01\" action: start");
}

#[test]
fn start_vm_starts_every_name() {
    let outcome = Harness::new().arg("Name", arr(&["a", "b"])).run("Start-VM");
    assert_eq!(
        outcome.texts(),
        vec![
            "vm.power \"a\" action: start",
            "vm.power \"b\" action: start"
        ]
    );
}

#[test]
fn start_vm_needs_a_machine() {
    let outcome = Harness::new().run("Start-VM");
    assert!(outcome.result.is_err());
}

#[test]
fn start_vm_under_what_if_is_a_preview() {
    let outcome = Harness::new()
        .text("Name", "web01")
        .what_if()
        .run("Start-VM");
    assert!(outcome.programs[0].1);
}

#[test]
fn stop_vm_shuts_down() {
    let outcome = Harness::new().text("Name", "web01").run("Stop-VM");
    assert_eq!(outcome.program(), "vm.power \"web01\" action: stop");
}

#[test]
fn stop_vm_turn_off_forces() {
    let outcome = Harness::new()
        .text("Name", "web01")
        .switch("TurnOff")
        .run("Stop-VM");
    assert_eq!(
        outcome.program(),
        "vm.power \"web01\" action: stop force: true"
    );
}

#[test]
fn stop_vm_save_saves_the_state() {
    let outcome = Harness::new()
        .text("Name", "web01")
        .switch("Save")
        .run("Stop-VM");
    assert_eq!(outcome.program(), "vm.power \"web01\" action: save");
}

#[test]
fn restart_vm_stops_and_starts_in_one_program() {
    let outcome = Harness::new().text("Name", "web01").run("Restart-VM");
    assert_eq!(
        outcome.program(),
        "vm.power \"web01\" action: stop\nvm.power \"web01\" action: start"
    );
}

#[test]
fn suspend_and_resume_vm() {
    let suspend = Harness::new().text("Name", "web01").run("Suspend-VM");
    assert_eq!(suspend.program(), "vm.power \"web01\" action: pause");
    let resume = Harness::new().text("Name", "web01").run("Resume-VM");
    assert_eq!(resume.program(), "vm.power \"web01\" action: resume");
}

#[test]
fn new_vm_creates_a_machine() {
    let outcome = vms()
        .text("Name", "web01")
        .arg("MemoryStartupBytes", Value::Int64(2_147_483_648))
        .arg("Generation", Value::Int32(2))
        .run("New-VM");
    assert_eq!(
        outcome.texts()[0],
        "vm.create kind: machine name: \"web01\" generation: 2 memory: 2gib"
    );
    assert_eq!(prop(&outcome.outputs[0], "Name"), "web01");
}

#[test]
fn new_vm_needs_a_name() {
    let outcome = Harness::new().run("New-VM");
    assert!(outcome.result.is_err());
}

#[test]
fn set_vm_changes_processors_and_memory() {
    let outcome = Harness::new()
        .text("Name", "web01")
        .arg("ProcessorCount", Value::Int64(4))
        .arg("MemoryStartupBytes", Value::Int64(4_294_967_296))
        .run("Set-VM");
    assert_eq!(
        outcome.program(),
        "vm.modify \"web01\" processors: 4 memory: 4gib"
    );
}

#[test]
fn set_vm_renames() {
    let outcome = Harness::new()
        .text("Name", "web01")
        .text("NewVMName", "web02")
        .run("Set-VM");
    assert_eq!(outcome.program(), "vm.modify \"web01\" new_name: \"web02\"");
}

#[test]
fn set_vm_processor_and_memory_cmdlets() {
    let processors = Harness::new()
        .text("VMName", "web01")
        .arg("Count", Value::Int64(2))
        .run("Set-VMProcessor");
    assert_eq!(processors.program(), "vm.modify \"web01\" processors: 2");
    let memory = Harness::new()
        .text("VMName", "web01")
        .arg("StartupBytes", Value::Int64(536_870_912))
        .run("Set-VMMemory");
    assert_eq!(memory.program(), "vm.modify \"web01\" memory: 512mib");
}

#[test]
fn remove_vm_removes() {
    let outcome = Harness::new().text("Name", "web01").run("Remove-VM");
    assert_eq!(outcome.program(), "vm.remove \"web01\"");
    assert_eq!(outcome.asked[0].1, "Remove-VM");
}

#[test]
fn checkpoint_vm_creates_a_checkpoint() {
    let outcome = Harness::new()
        .text("Name", "web01")
        .text("SnapshotName", "before")
        .run("Checkpoint-VM");
    assert_eq!(
        outcome.program(),
        "vm.checkpoint \"web01\" action: create checkpoint: \"before\""
    );
}

#[test]
fn checkpoint_vm_without_a_name() {
    let outcome = Harness::new().text("Name", "web01").run("Checkpoint-VM");
    assert_eq!(outcome.program(), "vm.checkpoint \"web01\" action: create");
}

#[test]
fn restore_vm_checkpoint_applies() {
    let outcome = Harness::new()
        .text("Name", "before")
        .text("VMName", "web01")
        .run("Restore-VMCheckpoint");
    assert_eq!(
        outcome.program(),
        "vm.checkpoint \"web01\" action: apply checkpoint: \"before\""
    );
}

#[test]
fn get_vm_snapshot_lists_checkpoints() {
    let outcome = Harness::new()
        .respond_with(
            "vm.list",
            vec![json!({"properties": {"ElementName": "before", "InstanceID": "Microsoft:x"}})],
        )
        .text("VMName", "web01")
        .run("Get-VMSnapshot");
    assert_eq!(
        outcome.program(),
        "vm.list kind: checkpoint name: \"web01\""
    );
    assert_eq!(prop(&outcome.outputs[0], "Name"), "before");
    assert_eq!(prop(&outcome.outputs[0], "VMName"), "web01");
}

#[test]
fn get_vm_switch_lists_switches() {
    let switches = vec![json!({"properties": {"ElementName": "Default Switch", "Name": "sw1"}})];
    let outcome = Harness::new()
        .respond_with("vm.list", switches)
        .run("Get-VMSwitch");
    assert_eq!(outcome.program(), "vm.list kind: switch");
    assert_eq!(prop(&outcome.outputs[0], "Name"), "Default Switch");
}

#[test]
fn get_vm_switch_filters_by_name() {
    let switches = vec![
        json!({"properties": {"ElementName": "Default Switch"}}),
        json!({"properties": {"ElementName": "Lab"}}),
    ];
    let outcome = Harness::new()
        .respond_with("vm.list", switches)
        .text("Name", "Lab")
        .run("Get-VMSwitch");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn new_vm_switch_sends_the_create_command() {
    let outcome = Harness::new()
        .text("Name", "Lab")
        .text("SwitchType", "Private")
        .run("New-VMSwitch");
    assert_eq!(
        outcome.program(),
        "vm.create kind: switch name: \"Lab\" switch_type: private"
    );
}

#[test]
fn new_vm_switch_without_the_option_is_not_implemented() {
    let outcome = Harness::new()
        .fail("vm.create", unknown_command("vm.create"))
        .text("Name", "Lab")
        .run("New-VMSwitch");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
}

#[test]
fn new_vhd_creates_a_disk() {
    let outcome = Harness::new()
        .text("Path", "D:\\vm\\a.vhdx")
        .arg("SizeBytes", Value::UInt64(42_949_672_960))
        .switch("Dynamic")
        .run("New-VHD");
    assert_eq!(
        outcome.program(),
        "vm.create kind: disk path: \"D:\\\\vm\\\\a.vhdx\" size: 40gib dynamic: true"
    );
}

#[test]
fn new_vhd_fixed() {
    let outcome = Harness::new()
        .text("Path", "D:\\vm\\b.vhdx")
        .arg("SizeBytes", Value::UInt64(1_073_741_824))
        .switch("Fixed")
        .run("New-VHD");
    assert!(outcome.program().ends_with("size: 1gib dynamic: false"));
}

#[test]
fn get_vm_hard_disk_drive_lists_disks() {
    let outcome = Harness::new()
        .respond_with(
            "vm.list",
            vec![json!({"properties": {"HostResource": "D:\\vm\\a.vhdx"}})],
        )
        .text("VMName", "web01")
        .run("Get-VMHardDiskDrive");
    assert_eq!(outcome.program(), "vm.list kind: disk name: \"web01\"");
    assert_eq!(prop(&outcome.outputs[0], "Path"), "D:\\vm\\a.vhdx");
}

#[test]
fn get_vhd_reads_a_disk() {
    let outcome = Harness::new()
        .respond_with(
            "vm.list",
            vec![json!({"properties": {"MaxInternalSize": 1000, "Type": 3}})],
        )
        .text("Path", "D:\\vm\\a.vhdx")
        .run("Get-VHD");
    assert_eq!(
        outcome.program(),
        "vm.list kind: disk name: \"D:\\\\vm\\\\a.vhdx\""
    );
    assert_eq!(prop(&outcome.outputs[0], "VhdType"), "Dynamic");
    assert_eq!(prop(&outcome.outputs[0], "Size"), "1000");
}

#[test]
fn add_vm_network_adapter_sends_the_create_command() {
    let outcome = Harness::new()
        .text("VMName", "web01")
        .text("SwitchName", "Lab")
        .run("Add-VMNetworkAdapter");
    assert_eq!(
        outcome.program(),
        "vm.create kind: adapter name: \"web01\" switch: \"Lab\""
    );
}

#[test]
fn export_and_import_vm_send_their_commands() {
    let export = Harness::new()
        .text("Name", "web01")
        .text("Path", "E:\\exp")
        .run("Export-VM");
    assert_eq!(export.program(), "vm.export \"web01\" to: \"E:\\\\exp\"");
    let import = Harness::new()
        .text("Path", "E:\\exp\\web01")
        .switch("Copy")
        .switch("GenerateNewId")
        .run("Import-VM");
    assert_eq!(
        import.program(),
        "vm.import \"E:\\\\exp\\\\web01\" copy: true new_id: true"
    );
}

fn sites() -> Vec<serde_json::Value> {
    vec![
        json!({"name": "Default Web Site", "id": 1, "state": "started", "physical_path": "C:\\inetpub\\wwwroot", "bindings": ["http *:80:", "https *:443:"], "app_pool": "DefaultAppPool"}),
        json!({"name": "Blog", "id": 2, "state": "stopped", "physical_path": "D:\\blog"}),
    ]
}

fn pools() -> Vec<serde_json::Value> {
    vec![
        json!({"name": "DefaultAppPool", "state": "started", "runtime_version": "v4.0", "pipeline_mode": "integrated"}),
    ]
}

#[test]
fn get_iis_site_lists_sites() {
    let outcome = Harness::new()
        .respond_with("iis.list", sites())
        .run("Get-IISSite");
    assert_eq!(outcome.program(), "iis.list kind: site");
    assert_eq!(outcome.outputs.len(), 2);
    let site = &outcome.outputs[0];
    assert_eq!(prop(site, "Name"), "Default Web Site");
    assert_eq!(prop(site, "ID"), "1");
    assert_eq!(prop(site, "State"), "Started");
    assert_eq!(prop(site, "PhysicalPath"), "C:\\inetpub\\wwwroot");
    assert_eq!(prop(site, "Bindings"), "http *:80:, https *:443:");
    assert_eq!(first_type(site), "Microsoft.Web.Administration.Site");
}

#[test]
fn get_iis_site_filters_by_name() {
    let outcome = Harness::new()
        .respond_with("iis.list", sites())
        .text("Name", "Bl*")
        .run("Get-IISSite");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_website_is_the_webadministration_form() {
    let outcome = Harness::new()
        .respond_with("iis.list", sites())
        .text("Name", "Blog")
        .run("Get-Website");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_iis_site_without_the_command_is_not_implemented() {
    let outcome = Harness::new()
        .fail("iis.list", unknown_command("iis.list"))
        .run("Get-IISSite");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("iis.list"));
}

#[test]
fn new_iis_site_rejects_a_malformed_binding() {
    let outcome = Harness::new()
        .text("Name", "Blog")
        .text("PhysicalPath", "D:\\blog")
        .text("BindingInformation", "nonsense")
        .run("New-IISSite");
    assert!(outcome.result.is_err());
    assert!(outcome.programs.is_empty());
}

#[test]
fn new_iis_site_rejects_another_protocol() {
    let outcome = Harness::new()
        .text("Name", "Blog")
        .text("PhysicalPath", "D:\\blog")
        .text("BindingInformation", "*:21:")
        .text("Protocol", "ftp")
        .run("New-IISSite");
    assert!(outcome.message().contains("ftp"));
}

#[test]
fn new_website_passes_pool_and_address() {
    let outcome = Harness::new()
        .text("Name", "Blog")
        .text("IPAddress", "192.0.2.5")
        .text("ApplicationPool", "BlogPool")
        .run("New-Website");
    assert_eq!(
        outcome.program(),
        "iis.site create \"Blog\" protocol: http address: \"192.0.2.5\" port: 80 pool: \"BlogPool\""
    );
}

#[test]
fn iis_cmdlets_are_windows_only() {
    let outcome = Harness::new().platform(Platform::Linux).run("Get-IISSite");
    assert!(outcome.message().contains("not registered"));
}

#[test]
fn new_iis_site_creates() {
    let outcome = Harness::new()
        .text("Name", "Blog")
        .text("PhysicalPath", "D:\\blog")
        .text("BindingInformation", "*:8080:")
        .text("Protocol", "http")
        .run("New-IISSite");
    assert_eq!(
        outcome.program(),
        "iis.site create \"Blog\" path: \"D:\\\\blog\" protocol: http port: 8080"
    );
}

#[test]
fn new_website_builds_the_binding_from_parts() {
    let outcome = Harness::new()
        .text("Name", "Blog")
        .text("PhysicalPath", "D:\\blog")
        .arg("Port", Value::Int32(8080))
        .text("HostHeader", "blog.example")
        .run("New-Website");
    assert_eq!(
        outcome.program(),
        "iis.site create \"Blog\" path: \"D:\\\\blog\" protocol: http port: 8080 host: \"blog.example\""
    );
}

#[test]
fn site_actions() {
    for (cmdlet, expected) in [
        ("Remove-IISSite", "iis.site remove \"Blog\""),
        ("Start-IISSite", "iis.state start \"Blog\" kind: site"),
        ("Stop-IISSite", "iis.state stop \"Blog\" kind: site"),
    ] {
        let outcome = Harness::new().text("Name", "Blog").run(cmdlet);
        assert_eq!(outcome.program(), expected, "{cmdlet}");
    }
}

#[test]
fn get_iis_app_pool_lists_pools() {
    let outcome = Harness::new()
        .respond_with("iis.list", pools())
        .run("Get-IISAppPool");
    assert_eq!(outcome.program(), "iis.list kind: pool");
    assert_eq!(prop(&outcome.outputs[0], "State"), "Started");
    assert_eq!(prop(&outcome.outputs[0], "ManagedRuntimeVersion"), "v4.0");
    assert_eq!(
        prop(&outcome.outputs[0], "ManagedPipelineMode"),
        "Integrated"
    );
}

#[test]
fn web_app_pool_actions() {
    for (cmdlet, action) in [
        ("Start-WebAppPool", "start"),
        ("Stop-WebAppPool", "stop"),
        ("Restart-WebAppPool", "recycle"),
    ] {
        let outcome = Harness::new().text("Name", "DefaultAppPool").run(cmdlet);
        assert_eq!(
            outcome.program(),
            format!("iis.state {action} \"DefaultAppPool\" kind: pool"),
            "{cmdlet}"
        );
    }
}

#[test]
fn new_web_binding_adds_a_binding() {
    let outcome = Harness::new()
        .text("Name", "Blog")
        .arg("Port", Value::Int32(443))
        .text("Protocol", "https")
        .text("HostHeader", "blog.example")
        .run("New-WebBinding");
    assert_eq!(
        outcome.program(),
        "iis.binding add \"Blog\" protocol: https port: 443 host: \"blog.example\""
    );
}

#[test]
fn new_iis_site_binding_adds_a_binding() {
    let outcome = Harness::new()
        .text("Name", "Blog")
        .text("BindingInformation", "*:8081:")
        .text("Protocol", "http")
        .run("New-IISSiteBinding");
    assert_eq!(
        outcome.program(),
        "iis.binding add \"Blog\" protocol: http port: 8081"
    );
}

#[test]
fn get_web_binding_filters_by_port() {
    let bindings = vec![
        json!({"protocol": "http", "binding_information": "*:80:"}),
        json!({"protocol": "https", "binding_information": "*:443:blog.example"}),
    ];
    let outcome = Harness::new()
        .respond_with("iis.list", bindings)
        .arg("Port", Value::Int32(443))
        .run("Get-WebBinding");
    assert_eq!(outcome.program(), "iis.list kind: binding");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "protocol"), "https");
    assert_eq!(
        prop(&outcome.outputs[0], "bindingInformation"),
        "*:443:blog.example"
    );
}

#[test]
fn provider_paths_are_parsed() {
    assert_eq!(
        parse_provider_path("IIS:\\Sites\\Default Web Site"),
        Some(("site", Some("Default Web Site".to_owned())))
    );
    assert_eq!(parse_provider_path("IIS:\\Sites"), Some(("site", None)));
    assert_eq!(
        parse_provider_path("iis:/AppPools/Pool1"),
        Some(("pool", Some("Pool1".to_owned())))
    );
    assert_eq!(parse_provider_path("IIS:\\SslBindings"), None);
    assert_eq!(parse_provider_path("C:\\Sites"), None);
}

#[test]
fn provider_get_item_reads_a_site() {
    let (result, programs) = Harness::new()
        .respond_with("iis.list", sites())
        .call(|cx| get_item(cx, "IIS:\\Sites\\Blog"));
    assert_eq!(
        programs,
        vec![("iis.list \"Blog\" kind: site".to_owned(), false)]
    );
    let items = result.unwrap_or_default();
    assert_eq!(items.len(), 2);
}

#[test]
fn provider_get_item_rejects_other_paths() {
    let (result, programs) = Harness::new().call(|cx| get_item(cx, "IIS:\\SslBindings"));
    assert!(result.is_err());
    assert!(programs.is_empty());
}

#[test]
fn provider_set_item_property_sets_a_configuration_value() {
    let (result, programs) = Harness::new().call(|cx| {
        set_item_property(
            cx,
            "IIS:\\Sites\\Blog",
            "physicalPath",
            &Value::from("E:\\blog"),
        )
    });
    assert!(result.is_ok());
    assert_eq!(
        programs,
        vec![(
            "iis.config \"site/Blog/physicalPath\" value: \"E:\\\\blog\"".to_owned(),
            false
        )]
    );
}

#[test]
fn provider_set_item_property_needs_an_item() {
    let (result, _) =
        Harness::new().call(|cx| set_item_property(cx, "IIS:\\Sites", "x", &Value::from("y")));
    assert!(result.is_err());
}

#[test]
fn provider_set_item_property_under_what_if_is_a_preview() {
    let (_, programs) = Harness::new().what_if().call(|cx| {
        set_item_property(
            cx,
            "IIS:\\AppPools\\Pool1",
            "managedRuntimeVersion",
            &Value::from("v4.0"),
        )
    });
    assert_eq!(programs.len(), 1);
    assert!(programs[0].1);
}

#[test]
fn remote_script_wraps_the_block() {
    assert_eq!(remote_script("  Get-Date  ", &[]), "& { Get-Date }");
}

#[test]
fn remote_script_quotes_arguments() {
    assert_eq!(
        remote_script("param($a,$b) $a", &["it's".to_owned(), "x".to_owned()]),
        "& { param($a,$b) $a } 'it''s' 'x'"
    );
}

#[test]
fn new_pssession_over_ssh_checks_the_connection() {
    let outcome = Harness::new()
        .text("HostName", "linux01")
        .text("UserName", "deploy")
        .arg("Port", Value::Int32(2222))
        .text("KeyFilePath", "/keys/id")
        .run("New-PSSession");
    assert_eq!(
        outcome.program(),
        "remote.run \"linux01\" command: [\"true\"] user: \"deploy\" key: \"/keys/id\" port: 2222"
    );
    let session = &outcome.outputs[0];
    assert_eq!(prop(session, "ComputerName"), "linux01");
    assert_eq!(prop(session, "UserName"), "deploy");
    assert_eq!(prop(session, "Transport"), "SSH");
    assert_eq!(prop(session, "State"), "Opened");
    assert_eq!(
        first_type(session),
        "System.Management.Automation.Runspaces.PSSession"
    );
}

#[test]
fn new_pssession_takes_the_user_from_the_host_name() {
    let outcome = Harness::new()
        .text("HostName", "ann@linux01")
        .run("New-PSSession");
    assert_eq!(
        outcome.program(),
        "remote.run \"linux01\" command: [\"true\"] user: \"ann\""
    );
}

#[test]
fn new_pssession_names_the_sessions() {
    let outcome = Harness::new()
        .arg("HostName", arr(&["a", "b"]))
        .arg("Name", arr(&["first", "second"]))
        .run("New-PSSession");
    assert_eq!(prop(&outcome.outputs[0], "Name"), "first");
    assert_eq!(prop(&outcome.outputs[1], "Name"), "second");
    assert_eq!(prop(&outcome.outputs[1], "Id"), "2");
}

#[test]
fn new_pssession_for_a_local_name_is_psrp() {
    let outcome = Harness::new()
        .text("ComputerName", "localhost")
        .run("New-PSSession");
    assert_eq!(outcome.code(), Some("E_PSRP_UNSUPPORTED"));
}

#[test]
fn new_pssession_needs_a_target() {
    let outcome = Harness::new().run("New-PSSession");
    assert!(outcome.result.is_err());
}

#[test]
fn new_pssession_without_the_command_is_not_implemented() {
    let outcome = Harness::new()
        .fail("remote.run", unknown_command("remote.run"))
        .text("HostName", "linux01")
        .run("New-PSSession");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("remote.run"));
}

#[test]
fn enter_pssession_opens_a_shell() {
    let outcome = Harness::new()
        .text("HostName", "linux01")
        .text("UserName", "ann")
        .run("Enter-PSSession");
    assert_eq!(outcome.program(), "remote.shell \"linux01\" user: \"ann\"");
}

#[test]
fn enter_pssession_from_a_session_object() {
    let session = Harness::new()
        .text("HostName", "linux01")
        .run("New-PSSession")
        .outputs
        .remove(0);
    let outcome = Harness::new()
        .arg("Session", session)
        .run("Enter-PSSession");
    assert_eq!(outcome.program(), "remote.shell \"linux01\"");
}

#[test]
fn remove_pssession_asks_and_runs_nothing() {
    let session = Harness::new()
        .text("HostName", "linux01")
        .run("New-PSSession")
        .outputs
        .remove(0);
    let outcome = Harness::new()
        .arg("Session", session)
        .run("Remove-PSSession");
    assert!(outcome.programs.is_empty());
    assert_eq!(outcome.asked[0].1, "Remove-PSSession");
}

#[test]
fn invoke_command_needs_a_script_block() {
    let outcome = Harness::new()
        .text("HostName", "linux01")
        .run("Invoke-Command");
    assert!(outcome.result.is_err());
    assert!(outcome.programs.is_empty());
}

#[test]
fn remote_cmdlets_exist_on_every_system() {
    for platform in [Platform::Windows, Platform::Linux, Platform::MacOs] {
        let outcome = Harness::new()
            .platform(platform)
            .text("HostName", "h")
            .run("New-PSSession");
        assert!(outcome.result.is_ok(), "{platform:?}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
