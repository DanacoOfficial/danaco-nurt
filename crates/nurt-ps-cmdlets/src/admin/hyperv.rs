// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::hyperv
// Responsibility:   The cmdlets of the Hyper-V module on the vm.* commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of the `Hyper-V` module on the commands `vm.list`,
//! `vm.power`, `vm.checkpoint`, `vm.create`, `vm.modify` and `vm.remove` of
//! package P9 (`crates/nurt-sys/src/hyperv`).
//!
//! `vm.list` returns the CIM objects of the virtualization provider
//! (`ElementName`, `EnabledState`, `State`, `OnTimeInMilliseconds`, `Name`);
//! the cmdlets turn them into the objects of the Hyper-V module. `-ComputerName`
//! of a remote computer reports `E_PSRP_UNSUPPORTED`. `Export-VM`,
//! `Import-VM`, `New-VMSwitch`, `Add-VMNetworkAdapter` and `Get-VHD` have no
//! command in P9 yet; the cmdlets send `vm.export`, `vm.import`,
//! `vm.create kind: switch`, `vm.create kind: adapter` and `vm.list kind:
//! disk` and report `E_NOT_IMPLEMENTED` when the engine does not know the
//! command.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Prog, add_all, as_i64, change, elements, emit, execute, flag, int, invalid_parameters,
    is_local_computer, list, object, p, property, psrp_unsupported, raw, records, size_literal, sw,
    text, value_text, wildcard,
};

const STATES: &[(i64, &str)] = &[
    (2, "Running"),
    (3, "Off"),
    (6, "Saved"),
    (9, "Paused"),
    (32770, "Starting"),
    (32774, "Stopping"),
    (32773, "Saving"),
    (32776, "Pausing"),
    (32777, "Resuming"),
    (10, "Reset"),
];

type Props = serde_json::Map<String, serde_json::Value>;

/// Returns the properties of the record.
fn props_of(record: &serde_json::Value) -> Option<&Props> {
    record
        .get("properties")
        .and_then(serde_json::Value::as_object)
        .or_else(|| record.as_object())
}

/// Returns the property with the name.
fn prop<'a>(map: &'a Props, name: &str) -> Option<&'a serde_json::Value> {
    map.iter()
        .find(|(key, value)| key.eq_ignore_ascii_case(name) && !value.is_null())
        .map(|(_, value)| value)
}

/// Returns the text of the property.
fn prop_text(map: &Props, name: &str) -> String {
    prop(map, name)
        .map(super::support::json_text)
        .unwrap_or_default()
}

/// Returns the integer value of the property.
fn prop_i64(map: &Props, name: &str) -> Option<i64> {
    prop(map, name).and_then(|value| match value {
        serde_json::Value::Number(number) => number.as_i64(),
        serde_json::Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    })
}

/// Returns the word of the state of the machine.
fn state_word(map: &Props) -> String {
    let named = prop_text(map, "State");
    if !named.is_empty() {
        return super::support::title_case(&named);
    }
    prop_i64(map, "EnabledState")
        .and_then(|code| STATES.iter().find(|(number, _)| *number == code))
        .map_or_else(|| "Other".to_owned(), |(_, word)| (*word).to_owned())
}

/// Builds the object of the virtual machine from the properties.
fn vm_object(map: &Props) -> Value {
    let uptime_ms = prop_i64(map, "OnTimeInMilliseconds").unwrap_or(0);
    object(
        vec![
            ("Name", Value::from(prop_text(map, "ElementName"))),
            ("Id", Value::from(prop_text(map, "Name"))),
            ("State", Value::from(state_word(map))),
            ("CPUUsage", Value::Int64(0)),
            ("MemoryAssigned", Value::Int64(0)),
            (
                "Uptime",
                Value::TimeSpan(nurt_ps_runtime::PsTimeSpan::from_ticks(uptime_ms * 10_000)),
            ),
            ("Status", Value::from("Operating normally")),
            ("Version", Value::from("11.0")),
        ],
        &[
            "Microsoft.HyperV.PowerShell.VirtualMachine",
            "Microsoft.HyperV.PowerShell.VMObject",
        ],
    )
}

/// Builds the object of the virtual switch from the properties.
fn switch_object(map: &Props) -> Value {
    object(
        vec![
            ("Name", Value::from(prop_text(map, "ElementName"))),
            ("Id", Value::from(prop_text(map, "Name"))),
            ("SwitchType", Value::from("Internal")),
            ("Notes", Value::from("")),
        ],
        &["Microsoft.HyperV.PowerShell.VMSwitch"],
    )
}

/// Builds the object of the checkpoint from the properties.
fn checkpoint_object(map: &Props, vm: &str) -> Value {
    object(
        vec![
            ("Name", Value::from(prop_text(map, "ElementName"))),
            ("Id", Value::from(prop_text(map, "InstanceID"))),
            ("VMName", Value::from(vm)),
            ("SnapshotType", Value::from("Standard")),
            ("CreationTime", Value::from(prop_text(map, "InstallDate"))),
        ],
        &["Microsoft.HyperV.PowerShell.VMSnapshot"],
    )
}

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "Hyper-V";
    let by_name = || {
        vec![
            p("Name", "string[]")
                .position(0)
                .from_property()
                .aliases(&["VMName"]),
            p("VM", "object[]").from_pipeline(),
            p("ComputerName", "string[]"),
        ]
    };
    let mut stop_params = by_name();
    stop_params.push(sw("TurnOff"));
    stop_params.push(sw("Force"));
    stop_params.push(sw("Save"));
    let mut power_with_passthru = by_name();
    power_with_passthru.push(sw("Passthru"));
    let defs = vec![
        Def::new(
            "Get-VM",
            MODULE,
            "Gets the virtual machines from one or more Hyper-V hosts.",
            get_vm,
        )
        .params(vec![
            p("Name", "string[]").position(0),
            p("ComputerName", "string[]"),
        ])
        .windows(),
        Def::new("Start-VM", MODULE, "Starts a virtual machine.", start_vm)
            .params(power_with_passthru.clone())
            .changes(ConfirmImpact::Medium)
            .windows(),
        Def::new(
            "Stop-VM",
            MODULE,
            "Shuts down, turns off, or saves a virtual machine.",
            stop_vm,
        )
        .params(stop_params)
        .changes(ConfirmImpact::High)
        .windows(),
        Def::new(
            "Restart-VM",
            MODULE,
            "Restarts a virtual machine.",
            restart_vm,
        )
        .params(power_with_passthru.clone())
        .changes(ConfirmImpact::High)
        .windows(),
        Def::new(
            "Suspend-VM",
            MODULE,
            "Suspends, or pauses, a virtual machine.",
            suspend_vm,
        )
        .params(power_with_passthru.clone())
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Resume-VM",
            MODULE,
            "Resumes a suspended (paused) virtual machine.",
            resume_vm,
        )
        .params(power_with_passthru)
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new("New-VM", MODULE, "Creates a new virtual machine.", new_vm)
            .params(vec![
                p("Name", "string").position(0),
                p("MemoryStartupBytes", "long").position(1),
                p("Generation", "int"),
                p("ComputerName", "string[]"),
            ])
            .changes(ConfirmImpact::Medium)
            .windows(),
        Def::new("Set-VM", MODULE, "Configures a virtual machine.", set_vm)
            .params(vec![
                p("Name", "string").position(0).from_property(),
                p("VM", "object").from_pipeline(),
                p("NewVMName", "string"),
                p("ProcessorCount", "long"),
                p("MemoryStartupBytes", "long"),
                sw("Passthru"),
            ])
            .changes(ConfirmImpact::Medium)
            .windows(),
        Def::new("Remove-VM", MODULE, "Deletes a virtual machine.", remove_vm)
            .params(by_name())
            .changes(ConfirmImpact::High)
            .windows(),
        Def::new(
            "Checkpoint-VM",
            MODULE,
            "Creates a checkpoint of a virtual machine.",
            checkpoint_vm,
        )
        .params(vec![
            p("Name", "string[]")
                .position(0)
                .from_property()
                .aliases(&["VMName"]),
            p("VM", "object[]").from_pipeline(),
            p("SnapshotName", "string").position(1),
            sw("Passthru"),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Restore-VMCheckpoint",
            MODULE,
            "Restores a virtual machine checkpoint.",
            restore_vm_checkpoint,
        )
        .params(vec![
            p("Name", "string")
                .position(0)
                .mandatory()
                .aliases(&["SnapshotName"]),
            p("VMName", "string").position(1).mandatory(),
        ])
        .changes(ConfirmImpact::High)
        .windows(),
        Def::new(
            "Get-VMSnapshot",
            MODULE,
            "Gets the checkpoints associated with a virtual machine or checkpoint.",
            get_vm_snapshot,
        )
        .params(vec![
            p("VMName", "string[]").position(0).mandatory(),
            p("Name", "string[]"),
        ])
        .windows(),
        Def::new(
            "Get-VMSwitch",
            MODULE,
            "Gets virtual switches from one or more virtual Hyper-V hosts.",
            get_vm_switch,
        )
        .params(vec![
            p("Name", "string[]").position(0),
            p("ComputerName", "string[]"),
        ])
        .windows(),
        Def::new(
            "New-VMSwitch",
            MODULE,
            "Creates a new virtual switch on one or more virtual machine hosts.",
            new_vm_switch,
        )
        .params(vec![
            p("Name", "string").position(0).mandatory(),
            p("SwitchType", "string").one_of(&["Internal", "Private", "External"]),
        ])
        .changes(ConfirmImpact::Low)
        .windows(),
        Def::new(
            "Get-VMHardDiskDrive",
            MODULE,
            "Gets the virtual hard disk drives attached to one or more virtual machines.",
            get_vm_hard_disk_drive,
        )
        .params(vec![p("VMName", "string[]").position(0).mandatory()])
        .windows(),
        Def::new(
            "New-VHD",
            MODULE,
            "Creates one or more new virtual hard disks.",
            new_vhd,
        )
        .params(vec![
            p("Path", "string").position(0).mandatory(),
            p("SizeBytes", "uint64").mandatory(),
            sw("Dynamic"),
            sw("Fixed"),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Get-VHD",
            MODULE,
            "Gets the virtual hard disk object associated with a virtual hard disk.",
            get_vhd,
        )
        .params(vec![p("Path", "string[]").position(0).mandatory()])
        .windows(),
        Def::new(
            "Add-VMNetworkAdapter",
            MODULE,
            "Adds a virtual network adapter to a virtual machine.",
            add_vm_network_adapter,
        )
        .params(vec![
            p("VMName", "string[]").position(0).mandatory(),
            p("SwitchName", "string"),
            p("Name", "string"),
        ])
        .changes(ConfirmImpact::Low)
        .windows(),
        Def::new(
            "Set-VMProcessor",
            MODULE,
            "Sets processor properties of a virtual machine.",
            set_vm_processor,
        )
        .params(vec![
            p("VMName", "string").position(0).mandatory(),
            p("Count", "long"),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Set-VMMemory",
            MODULE,
            "Configures the memory of a virtual machine.",
            set_vm_memory,
        )
        .params(vec![
            p("VMName", "string").position(0).mandatory(),
            p("StartupBytes", "long"),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Export-VM",
            MODULE,
            "Exports a virtual machine to disk.",
            export_vm,
        )
        .params(vec![
            p("Name", "string").position(0).mandatory(),
            p("Path", "string").position(1).mandatory(),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
        Def::new(
            "Import-VM",
            MODULE,
            "Imports a virtual machine from a file.",
            import_vm,
        )
        .params(vec![
            p("Path", "string").position(0).mandatory(),
            sw("Copy"),
            sw("GenerateNewId"),
        ])
        .changes(ConfirmImpact::Medium)
        .windows(),
    ];
    add_all(registry, platform, defs);
}

/// Rejects the remote parameters that the feature does not support.
fn reject_remote(cx: &mut dyn CmdletContext, feature: &str) -> Result<(), RuntimeError> {
    for computer in list(cx, "ComputerName") {
        if !is_local_computer(cx, &computer) {
            return Err(psrp_unsupported(&format!(
                "{feature} -ComputerName {computer}"
            )));
        }
    }
    Ok(())
}

/// Names of the machines selected by `-Name`, `-VMName` and `-VM`.
fn machine_names(cx: &mut dyn CmdletContext) -> Result<Vec<String>, RuntimeError> {
    let mut names = list(cx, "Name");
    names.extend(list(cx, "VMName"));
    if let Some(vm) = raw(cx, "VM") {
        for item in elements(&vm) {
            match property(&item, "Name") {
                Some(name) => names.push(value_text(cx, &name)),
                None => names.push(value_text(cx, &item)),
            }
        }
    }
    if names.is_empty() {
        let input = cx.input().cloned();
        if let Some(name) = input.as_ref().and_then(|value| property(value, "Name")) {
            names.push(value_text(cx, &name));
        }
    }
    if names.is_empty() {
        return Err(invalid_parameters("-Name, -VMName or -VM is required."));
    }
    Ok(names)
}

/// Returns the virtual machines whose names match the pattern.
fn list_machines(
    cx: &mut dyn CmdletContext,
    pattern: Option<&str>,
) -> Result<Vec<serde_json::Value>, RuntimeError> {
    let mut program = Prog::new("vm.list").word("kind", "machine");
    if let Some(pattern) = pattern {
        program = program.str("name", pattern);
    }
    let result = execute(cx, "vm.list", &program.build(), false)?;
    Ok(records(&result).to_vec())
}

/// Implements the Get-VM cmdlet.
fn get_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    reject_remote(cx, "Get-VM")?;
    let names = list(cx, "Name");
    let mut out = Vec::new();
    if names.is_empty() {
        for record in list_machines(cx, None)? {
            if let Some(map) = props_of(&record) {
                out.push(vm_object(map));
            }
        }
    } else {
        for pattern in &names {
            let mut found = false;
            for record in list_machines(cx, Some(pattern))? {
                if let Some(map) = props_of(&record) {
                    found = true;
                    out.push(vm_object(map));
                }
            }
            if !found && !super::support::has_wildcard(pattern) {
                cx.write_error(
                    RuntimeError::new(
                        "Microsoft.HyperV.PowerShell.VirtualizationException",
                        format!(
                            "Hyper-V was unable to find a virtual machine with name \"{pattern}\"."
                        ),
                    )
                    .with_id("InvalidParameter,Microsoft.HyperV.PowerShell.Commands.GetVM")
                    .with_category(nurt_ps_runtime::ErrorCategory::InvalidArgument)
                    .with_target(Value::from(pattern.as_str())),
                )?;
            }
        }
    }
    emit(cx, out)
}

/// Runs the power actions on the selected machines.
fn power(
    cx: &mut dyn CmdletContext,
    cmdlet: &str,
    actions: &[&str],
    force: bool,
) -> Result<(), RuntimeError> {
    reject_remote(cx, cmdlet)?;
    let names = machine_names(cx)?;
    let mut out = Vec::new();
    for name in names {
        let mut program = Prog::new("vm.power").pos(&name);
        let mut statements = Vec::new();
        for action in actions {
            let mut statement = Prog::new("vm.power").pos(&name).word("action", action);
            if force && *action == "stop" {
                statement = statement.bool("force", true);
            }
            statements.push(statement);
        }
        let mut iterator = statements.into_iter();
        if let Some(first) = iterator.next() {
            program = first;
            for next in iterator {
                program = program.then(&next);
            }
        }
        let built = program.build();
        if change(cx, &name, cmdlet, "vm.power", &built)?.is_some() && flag(cx, "Passthru") {
            for record in list_machines(cx, Some(&name))? {
                if let Some(map) = props_of(&record) {
                    out.push(vm_object(map));
                }
            }
        }
    }
    emit(cx, out)
}

/// Implements the Start-VM cmdlet.
fn start_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    power(cx, "Start-VM", &["start"], false)
}

/// Implements the Stop-VM cmdlet.
fn stop_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    if flag(cx, "Save") {
        return power(cx, "Stop-VM", &["save"], false);
    }
    let force = flag(cx, "TurnOff");
    power(cx, "Stop-VM", &["stop"], force)
}

/// Implements the Restart-VM cmdlet.
fn restart_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    power(cx, "Restart-VM", &["stop", "start"], false)
}

/// Implements the Suspend-VM cmdlet.
fn suspend_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    power(cx, "Suspend-VM", &["pause"], false)
}

/// Implements the Resume-VM cmdlet.
fn resume_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    power(cx, "Resume-VM", &["resume"], false)
}

/// Implements the New-VM cmdlet.
fn new_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    reject_remote(cx, "New-VM")?;
    let name = text(cx, "Name").ok_or_else(|| invalid_parameters("-Name is required."))?;
    let mut program = Prog::new("vm.create")
        .word("kind", "machine")
        .str("name", &name);
    if let Some(generation) = int(cx, "Generation") {
        program = program.int("generation", generation);
    }
    if let Some(bytes) = raw(cx, "MemoryStartupBytes").and_then(|value| as_i64(&value)) {
        program = program.word("memory", &size_literal(bytes));
    }
    let built = program.build();
    if change(cx, &name, "New-VM", "vm.create", &built)?.is_some() {
        for record in list_machines(cx, Some(&name))? {
            if let Some(map) = props_of(&record) {
                emit(cx, vec![vm_object(map)])?;
            }
        }
    }
    Ok(())
}

/// Changes the settings of the machine with the cmdlet.
fn modify(
    cx: &mut dyn CmdletContext,
    cmdlet: &str,
    name: &str,
    program: Prog,
) -> Result<(), RuntimeError> {
    let built = program.build();
    change(cx, name, cmdlet, "vm.modify", &built)?;
    Ok(())
}

/// Implements the Set-VM cmdlet.
fn set_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = machine_names(cx)?;
    let Some(name) = names.first().cloned() else {
        return Err(invalid_parameters("-Name, -VMName or -VM is required."));
    };
    let mut program = Prog::new("vm.modify").pos(&name);
    program = program.opt("new_name", text(cx, "NewVMName").as_deref());
    if let Some(count) = int(cx, "ProcessorCount") {
        program = program.int("processors", count);
    }
    if let Some(bytes) = raw(cx, "MemoryStartupBytes").and_then(|value| as_i64(&value)) {
        program = program.word("memory", &size_literal(bytes));
    }
    modify(cx, "Set-VM", &name, program)?;
    if flag(cx, "Passthru") {
        let final_name = text(cx, "NewVMName").unwrap_or(name);
        for record in list_machines(cx, Some(&final_name))? {
            if let Some(map) = props_of(&record) {
                emit(cx, vec![vm_object(map)])?;
            }
        }
    }
    Ok(())
}

/// Implements the Set-VMProcessor cmdlet.
fn set_vm_processor(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "VMName").unwrap_or_default();
    let count = int(cx, "Count").ok_or_else(|| invalid_parameters("-Count is required."))?;
    let program = Prog::new("vm.modify").pos(&name).int("processors", count);
    modify(cx, "Set-VMProcessor", &name, program)
}

/// Implements the Set-VMMemory cmdlet.
fn set_vm_memory(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "VMName").unwrap_or_default();
    let bytes = raw(cx, "StartupBytes")
        .and_then(|value| as_i64(&value))
        .ok_or_else(|| invalid_parameters("-StartupBytes is required."))?;
    let program = Prog::new("vm.modify")
        .pos(&name)
        .word("memory", &size_literal(bytes));
    modify(cx, "Set-VMMemory", &name, program)
}

/// Implements the Remove-VM cmdlet.
fn remove_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    reject_remote(cx, "Remove-VM")?;
    for name in machine_names(cx)? {
        let program = Prog::new("vm.remove").pos(&name).build();
        change(cx, &name, "Remove-VM", "vm.remove", &program)?;
    }
    Ok(())
}

/// Implements the Checkpoint-VM cmdlet.
fn checkpoint_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let snapshot = text(cx, "SnapshotName");
    for name in machine_names(cx)? {
        let mut program = Prog::new("vm.checkpoint")
            .pos(&name)
            .word("action", "create");
        program = program.opt("checkpoint", snapshot.as_deref());
        let built = program.build();
        if change(cx, &name, "Checkpoint-VM", "vm.checkpoint", &built)?.is_some()
            && flag(cx, "Passthru")
        {
            let record = serde_json::json!({ "ElementName": snapshot.clone().unwrap_or_default() });
            if let Some(map) = record.as_object() {
                emit(cx, vec![checkpoint_object(map, &name)])?;
            }
        }
    }
    Ok(())
}

/// Implements the Restore-VMCheckpoint cmdlet.
fn restore_vm_checkpoint(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let checkpoint = text(cx, "Name").unwrap_or_default();
    let vm = text(cx, "VMName").unwrap_or_default();
    let program = Prog::new("vm.checkpoint")
        .pos(&vm)
        .word("action", "apply")
        .str("checkpoint", &checkpoint)
        .build();
    change(cx, &vm, "Restore-VMCheckpoint", "vm.checkpoint", &program)?;
    Ok(())
}

/// Implements the Get-VMSnapshot cmdlet.
fn get_vm_snapshot(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let wanted = list(cx, "Name");
    let mut out = Vec::new();
    for vm in list(cx, "VMName") {
        let program = Prog::new("vm.list")
            .word("kind", "checkpoint")
            .str("name", &vm)
            .build();
        let result = execute(cx, "vm.list", &program, false)?;
        for record in records(&result) {
            if let Some(map) = props_of(record) {
                let element = prop_text(map, "ElementName");
                if super::support::matches_any(&wanted, &element) {
                    out.push(checkpoint_object(map, &vm));
                }
            }
        }
    }
    emit(cx, out)
}

/// Implements the Get-VMSwitch cmdlet.
fn get_vm_switch(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    reject_remote(cx, "Get-VMSwitch")?;
    let names = list(cx, "Name");
    let result = execute(
        cx,
        "vm.list",
        &Prog::new("vm.list").word("kind", "switch").build(),
        false,
    )?;
    let mut out = Vec::new();
    for record in records(&result) {
        if let Some(map) = props_of(record) {
            let element = prop_text(map, "ElementName");
            if names.is_empty() || names.iter().any(|pattern| wildcard(pattern, &element)) {
                out.push(switch_object(map));
            }
        }
    }
    emit(cx, out)
}

/// Implements the New-VMSwitch cmdlet.
fn new_vm_switch(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "Name").unwrap_or_default();
    let kind = text(cx, "SwitchType").unwrap_or_else(|| "Internal".to_owned());
    let program = Prog::new("vm.create")
        .word("kind", "switch")
        .str("name", &name)
        .word("switch_type", &kind.to_ascii_lowercase())
        .build();
    change(cx, &name, "New-VMSwitch", "vm.create", &program)?;
    Ok(())
}

/// Implements the Get-VMHardDiskDrive cmdlet.
fn get_vm_hard_disk_drive(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let mut out = Vec::new();
    for vm in list(cx, "VMName") {
        let program = Prog::new("vm.list")
            .word("kind", "disk")
            .str("name", &vm)
            .build();
        let result = execute(cx, "vm.list", &program, false)?;
        for record in records(&result) {
            if let Some(map) = props_of(record) {
                out.push(object(
                    vec![
                        ("VMName", Value::from(vm.as_str())),
                        ("Path", Value::from(prop_text(map, "HostResource"))),
                        ("ControllerType", Value::from("SCSI")),
                        ("Name", Value::from("Hard Drive")),
                    ],
                    &["Microsoft.HyperV.PowerShell.HardDiskDrive"],
                ));
            }
        }
    }
    emit(cx, out)
}

/// Implements the New-VHD cmdlet.
fn new_vhd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let path = text(cx, "Path").unwrap_or_default();
    let size = raw(cx, "SizeBytes")
        .and_then(|value| as_i64(&value))
        .ok_or_else(|| invalid_parameters("-SizeBytes is required."))?;
    let dynamic = !flag(cx, "Fixed");
    let program = Prog::new("vm.create")
        .word("kind", "disk")
        .str("path", &path)
        .word("size", &size_literal(size))
        .bool("dynamic", dynamic)
        .build();
    change(cx, &path, "New-VHD", "vm.create", &program)?;
    Ok(())
}

/// Implements the Get-VHD cmdlet.
fn get_vhd(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let mut out = Vec::new();
    for path in list(cx, "Path") {
        let program = Prog::new("vm.list")
            .word("kind", "disk")
            .str("name", &path)
            .build();
        let result = execute(cx, "vm.list", &program, false)?;
        for record in records(&result) {
            if let Some(map) = props_of(record) {
                out.push(object(
                    vec![
                        ("Path", Value::from(path.as_str())),
                        (
                            "Size",
                            prop_i64(map, "MaxInternalSize").map_or(Value::Null, Value::Int64),
                        ),
                        (
                            "VhdType",
                            Value::from(if prop_i64(map, "Type") == Some(2) {
                                "Fixed"
                            } else {
                                "Dynamic"
                            }),
                        ),
                    ],
                    &["Microsoft.Vhd.PowerShell.VirtualHardDisk"],
                ));
            }
        }
    }
    emit(cx, out)
}

/// Implements the Add-VMNetworkAdapter cmdlet.
fn add_vm_network_adapter(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    for name in list(cx, "VMName") {
        let program = Prog::new("vm.create")
            .word("kind", "adapter")
            .str("name", &name)
            .opt("switch", text(cx, "SwitchName").as_deref())
            .build();
        change(cx, &name, "Add-VMNetworkAdapter", "vm.create", &program)?;
    }
    Ok(())
}

/// Implements the Export-VM cmdlet.
fn export_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "Name").unwrap_or_default();
    let path = text(cx, "Path").unwrap_or_default();
    let program = Prog::new("vm.export").pos(&name).str("to", &path).build();
    change(cx, &name, "Export-VM", "vm.export", &program)?;
    Ok(())
}

/// Implements the Import-VM cmdlet.
fn import_vm(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let path = text(cx, "Path").unwrap_or_default();
    let mut program = Prog::new("vm.import").pos(&path);
    if flag(cx, "Copy") {
        program = program.bool("copy", true);
    }
    if flag(cx, "GenerateNewId") {
        program = program.bool("new_id", true);
    }
    let built = program.build();
    change(cx, &path, "Import-VM", "vm.import", &built)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
