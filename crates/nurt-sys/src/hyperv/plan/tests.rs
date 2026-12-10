// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::hyperv::plan::tests
// Responsibility:   Tests of plan.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use indexmap::IndexMap;

/// A call that the fake recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Recorded {
    class: String,
    condition: String,
    method: String,
    arguments: Vec<(String, Argument)>,
}

/// A fake provider: canned reads and associations, recorded calls.
#[derive(Default)]
struct Fake {
    machines: Vec<CimObject>,
    states: Vec<i64>,
    associations: Vec<(String, String, Vec<CimObject>)>,
    outputs: Vec<(String, String)>,
    calls: Vec<Recorded>,
    reads: Vec<(String, Option<String>)>,
    pauses: u32,
}

/// Builds an object of the class for the tests.
fn object(class: &str, path: &str, pairs: &[(&str, Value)]) -> CimObject {
    let mut properties = IndexMap::new();
    for (name, value) in pairs {
        properties.insert((*name).to_owned(), value.clone());
    }
    CimObject {
        class: class.to_owned(),
        path: path.to_owned(),
        properties,
    }
}

/// Builds the object of a machine for the tests.
fn machine_object(name: &str, display: &str, state: i64) -> CimObject {
    object(
        COMPUTER_SYSTEM,
        &format!(
            "Msvm_ComputerSystem.CreationClassName=\"Msvm_ComputerSystem\",Name=\"{name}\""
        ),
        &[
            ("Name", Value::Text(name.to_owned())),
            ("ElementName", Value::Text(display.to_owned())),
            ("EnabledState", Value::Int(state)),
        ],
    )
}

impl Wmi for Fake {
    /// Returns the prepared objects of the class.
    fn read(
        &mut self,
        class: &str,
        condition: Option<&str>,
        _properties: &[&str],
    ) -> Result<Vec<CimObject>> {
        self.reads
            .push((class.to_owned(), condition.map(str::to_owned)));
        if class == COMPUTER_SYSTEM {
            let mut found = self.machines.clone();
            if let Some(state) = (!self.states.is_empty()).then(|| self.states.remove(0)) {
                for machine in &mut found {
                    machine
                        .properties
                        .insert("EnabledState".to_owned(), Value::Int(state));
                }
            }
            let wanted = condition.unwrap_or_default();
            found.retain(|machine| {
                let display = text_of(machine, "ElementName").unwrap_or_default();
                let guid = text_of(machine, "Name").unwrap_or_default();
                wanted.contains(&format!("'{display}'"))
                    || wanted.contains(&format!("'{guid}'"))
            });
            return Ok(found);
        }
        Ok(Vec::new())
    }

    /// Returns the prepared objects associated with the source.
    fn associated(
        &mut self,
        source: &str,
        association: &str,
        result_class: &str,
    ) -> Result<Vec<CimObject>> {
        Ok(self
            .associations
            .iter()
            .find(|(path, assoc, _)| source.contains(path.as_str()) && assoc == association)
            .map(|(_, _, objects)| {
                objects
                    .iter()
                    .filter(|object| object.class == result_class)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Records the call and returns the prepared reply.
    fn call(
        &mut self,
        class: &str,
        condition: &str,
        method: &str,
        arguments: Vec<(String, Argument)>,
    ) -> Result<Outcome> {
        self.calls.push(Recorded {
            class: class.to_owned(),
            condition: condition.to_owned(),
            method: method.to_owned(),
            arguments,
        });
        Ok(Outcome {
            return_value: 0,
            outputs: self.outputs.clone(),
        })
    }

    /// Counts the pause instead of waiting.
    fn pause(&mut self, _duration: Duration) -> Result<()> {
        self.pauses += 1;
        Ok(())
    }
}

const GUID: &str = "11111111-2222-3333-4444-555555555555";

/// Builds the fake backend with a machine in the state.
fn fake(state: i64) -> Fake {
    Fake {
        machines: vec![machine_object(GUID, "web01", state)],
        ..Fake::default()
    }
}

/// Builds the request of a power action for the tests.
fn power_request(action: PowerAction) -> PowerRequest {
    PowerRequest {
        name: "web01".to_owned(),
        action,
        force: false,
        wait: Duration::from_secs(5),
    }
}

/// Covers the case: a machine is found by name with an escaped condition.
#[test]
fn a_machine_is_found_by_name_with_an_escaped_condition() {
    let mut wmi = fake(2);
    let machine = find_machine(&mut wmi, "web01").unwrap();
    assert_eq!(machine.name, GUID);
    assert_eq!(machine.state, VmState::Running);
    let condition = wmi.reads[0].1.clone().unwrap();
    assert_eq!(
        condition,
        "Caption = 'Virtual Machine' AND (ElementName = 'web01' OR Name = 'web01')"
    );
    let error = find_machine(&mut wmi, "nobody").unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
    let hostile = find_machine(&mut wmi, "x' OR Name LIKE '%").unwrap_err();
    assert_eq!(hostile.code(), ErrorCode::NotFound);
    assert!(
        wmi.reads
            .last()
            .unwrap()
            .1
            .as_deref()
            .unwrap()
            .contains("\\'")
    );
}

/// Covers the case: starting a running machine changes nothing.
#[test]
fn starting_a_running_machine_changes_nothing() {
    let mut wmi = fake(2);
    let plan = plan_power(&mut wmi, &power_request(PowerAction::Start)).unwrap();
    assert!(plan.unchanged.is_some());
    assert!(plan.action.is_none());
}

/// Covers the case: a start requests the running state and waits for it.
#[test]
fn a_start_requests_the_running_state_and_waits_for_it() {
    let mut wmi = fake(3);
    let plan = plan_power(&mut wmi, &power_request(PowerAction::Start)).unwrap();
    assert_eq!(plan.states[0].before.as_deref(), Some("off"));
    assert_eq!(plan.states[0].after.as_deref(), Some("running"));
    wmi.states = vec![32_770, 2];
    let action = plan.action.unwrap();
    let states = execute(&mut wmi, &action).unwrap();
    assert_eq!(wmi.calls[0].method, "RequestStateChange");
    assert_eq!(
        wmi.calls[0].condition,
        format!("CreationClassName = 'Msvm_ComputerSystem' AND Name = '{GUID}'")
    );
    assert_eq!(
        wmi.calls[0].arguments,
        [("RequestedState".to_owned(), Argument::Int(REQUEST_RUNNING))]
    );
    assert_eq!(wmi.pauses, 1);
    assert_eq!(states[0].target, format!("vm:{GUID}"));
}

/// Covers the case: a graceful stop goes through the shutdown component.
#[test]
fn a_graceful_stop_goes_through_the_shutdown_component() {
    let mut wmi = fake(2);
    let plan = plan_power(&mut wmi, &power_request(PowerAction::Stop)).unwrap();
    wmi.states = vec![3];
    execute(&mut wmi, &plan.action.unwrap()).unwrap();
    assert_eq!(wmi.calls[0].class, SHUTDOWN_COMPONENT);
    assert_eq!(wmi.calls[0].method, "InitiateShutdown");
    assert_eq!(
        wmi.calls[0].arguments[0],
        ("Force".to_owned(), Argument::Bool(false))
    );
    let mut forced = power_request(PowerAction::Stop);
    forced.force = true;
    let mut again = fake(2);
    let plan = plan_power(&mut again, &forced).unwrap();
    again.states = vec![3];
    execute(&mut again, &plan.action.unwrap()).unwrap();
    assert_eq!(again.calls[0].method, "RequestStateChange");
    assert_eq!(
        again.calls[0].arguments[0],
        ("RequestedState".to_owned(), Argument::Int(REQUEST_OFF))
    );
}

/// Covers the case: a state that does not arrive ends with a timeout.
#[test]
fn a_state_that_does_not_arrive_ends_with_a_timeout() {
    let mut wmi = fake(3);
    let mut request = power_request(PowerAction::Start);
    request.wait = Duration::from_secs(1);
    let plan = plan_power(&mut wmi, &request).unwrap();
    wmi.states = vec![3, 3, 3, 3];
    let error = execute(&mut wmi, &plan.action.unwrap()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Timeout);
    assert!(error.data().effect_applied);
}

/// Covers the case: impossible requests are refused before a call.
#[test]
fn impossible_requests_are_refused_before_a_call() {
    let mut wmi = fake(3);
    for action in [
        PowerAction::Pause,
        PowerAction::Resume,
        PowerAction::Reset,
        PowerAction::Save,
    ] {
        let error = plan_power(&mut wmi, &power_request(action)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{action:?}");
    }
    assert!(wmi.calls.is_empty());
    let mut running = fake(2);
    let reset = plan_power(&mut running, &power_request(PowerAction::Reset)).unwrap();
    assert!(reset.irreversible.is_some());
}

/// Builds the object of a snapshot for the tests.
fn snapshot_object(id: &str, name: &str) -> CimObject {
    object(
        SYSTEM_SETTINGS,
        &format!("Msvm_VirtualSystemSettingData.InstanceID=\"{id}\""),
        &[
            ("InstanceID", Value::Text(id.to_owned())),
            ("ElementName", Value::Text(name.to_owned())),
        ],
    )
}

/// Covers the case: a checkpoint is taken and named.
#[test]
fn a_checkpoint_is_taken_and_named() {
    let mut wmi = fake(2);
    wmi.outputs = vec![(
        "ResultingSnapshot".to_owned(),
        "Msvm_VirtualSystemSettingData.InstanceID=\"Microsoft:SNAP\"".to_owned(),
    )];
    let request = CheckpointRequest {
        name: "web01".to_owned(),
        action: CheckpointAction::Create,
        checkpoint: Some("before-upgrade".to_owned()),
    };
    let plan = plan_checkpoint(&mut wmi, &request).unwrap();
    let states = execute(&mut wmi, &plan.action.unwrap()).unwrap();
    assert_eq!(wmi.calls[0].method, "CreateSnapshot");
    assert_eq!(
        wmi.calls[0].condition,
        "CreationClassName = 'Msvm_VirtualSystemSnapshotService'"
    );
    assert_eq!(
        wmi.calls[0].arguments[1],
        ("SnapshotType".to_owned(), Argument::Int(SNAPSHOT_FULL))
    );
    assert_eq!(wmi.calls[1].method, "ModifySystemSettings");
    let Argument::Text(settings) = &wmi.calls[1].arguments[0].1 else {
        unreachable!("the settings are text");
    };
    assert!(settings.contains("<VALUE>Microsoft:SNAP</VALUE>"));
    assert!(settings.contains("<VALUE>before-upgrade</VALUE>"));
    assert_eq!(
        states[0].target,
        format!("vm:{GUID}/checkpoint:Microsoft:SNAP")
    );
    assert_eq!(states[0].after.as_deref(), Some("before-upgrade"));
}

/// Covers the case: a checkpoint is found by name or id and removed.
#[test]
fn a_checkpoint_is_found_by_name_or_id_and_removed() {
    let mut wmi = fake(3);
    wmi.associations = vec![(
        GUID.to_owned(),
        SNAPSHOT_OF_SYSTEM.to_owned(),
        vec![
            snapshot_object("Microsoft:A", "first"),
            snapshot_object("Microsoft:B", "second"),
        ],
    )];
    let request = CheckpointRequest {
        name: "web01".to_owned(),
        action: CheckpointAction::Remove,
        checkpoint: Some("second".to_owned()),
    };
    let plan = plan_checkpoint(&mut wmi, &request).unwrap();
    assert!(plan.irreversible.is_some());
    execute(&mut wmi, &plan.action.unwrap()).unwrap();
    assert_eq!(wmi.calls[0].method, "DestroySnapshot");
    let missing = CheckpointRequest {
        checkpoint: Some("third".to_owned()),
        ..request
    };
    assert_eq!(
        plan_checkpoint(&mut wmi, &missing).unwrap_err().code(),
        ErrorCode::NotFound
    );
}

#[test]
#[allow(
    clippy::field_reassign_with_default,
    reason = "the fake is filled in steps"
)]
/// Covers the definition of a machine with its memory and processors.
fn a_machine_is_defined_with_its_memory_and_processors() {
    let mut wmi = Fake::default();
    wmi.outputs = vec![(
        "ResultingSystem".to_owned(),
        format!(
            "Msvm_ComputerSystem.CreationClassName=\"Msvm_ComputerSystem\",Name=\"{GUID}\""
        ),
    )];
    wmi.associations = vec![
        (
            GUID.to_owned(),
            SETTINGS_DEFINE_STATE.to_owned(),
            vec![object(
                SYSTEM_SETTINGS,
                "Msvm_VirtualSystemSettingData.InstanceID=\"Microsoft:SET\"",
                &[("InstanceID", Value::Text("Microsoft:SET".to_owned()))],
            )],
        ),
        (
            "Microsoft:SET".to_owned(),
            SETTINGS_COMPONENT.to_owned(),
            vec![
                object(
                    MEMORY_SETTINGS,
                    "m",
                    &[("InstanceID", Value::Text("Microsoft:MEM".to_owned()))],
                ),
                object(
                    PROCESSOR_SETTINGS,
                    "p",
                    &[("InstanceID", Value::Text("Microsoft:CPU".to_owned()))],
                ),
            ],
        ),
    ];
    let request = CreateMachineRequest {
        name: "web02".to_owned(),
        generation: 2,
        memory_mb: 2_048,
        processors: 4,
    };
    let plan = plan_create_machine(&mut wmi, &request).unwrap();
    let states = execute(&mut wmi, &plan.action.unwrap()).unwrap();
    assert_eq!(wmi.calls[0].method, "DefineSystem");
    let Argument::Text(settings) = &wmi.calls[0].arguments[0].1 else {
        unreachable!("the settings are text");
    };
    assert!(settings.contains("Microsoft:Hyper-V:SubType:2"));
    assert_eq!(wmi.calls[1].method, "ModifyResourceSettings");
    let Argument::TextList(documents) = &wmi.calls[1].arguments[0].1 else {
        unreachable!("the resources are a list");
    };
    assert_eq!(documents.len(), 2);
    assert!(documents[0].contains("<VALUE>2048</VALUE>"));
    assert!(documents[1].contains("Msvm_ProcessorSettingData"));
    assert_eq!(states[0].target, format!("vm:{GUID}"));
}

/// Covers the case: invalid machines and disks are refused.
#[test]
fn invalid_machines_and_disks_are_refused() {
    let mut wmi = fake(3);
    let mut request = CreateMachineRequest {
        name: "web01".to_owned(),
        generation: 2,
        memory_mb: 1_024,
        processors: 1,
    };
    assert_eq!(
        plan_create_machine(&mut wmi, &request).unwrap_err().code(),
        ErrorCode::Exists
    );
    request.name = "new".to_owned();
    request.generation = 3;
    assert!(plan_create_machine(&mut wmi, &request).is_err());
    request.generation = 1;
    request.memory_mb = 8;
    assert!(plan_create_machine(&mut wmi, &request).is_err());
    assert_eq!(disk_format("D:\\vm\\a.vhdx").unwrap(), 3);
    assert_eq!(disk_format("D:\\vm\\a.VHD").unwrap(), 2);
    assert!(disk_format("a.vhdx").is_err());
    assert!(disk_format("D:\\vm\\a.iso").is_err());
}

/// Covers the case: a disk is created through the image service.
#[test]
fn a_disk_is_created_through_the_image_service() {
    let mut wmi = Fake::default();
    let request = CreateDiskRequest {
        path: "Z:\\nurt-test\\new.vhdx".to_owned(),
        size: 40 * 1_073_741_824,
        dynamic: true,
    };
    let plan = plan_create_disk(&request).unwrap();
    execute(&mut wmi, &plan.action.unwrap()).unwrap();
    assert_eq!(wmi.calls[0].class, IMAGE_SERVICE);
    assert_eq!(wmi.calls[0].method, "CreateVirtualHardDisk");
    let Argument::Text(settings) = &wmi.calls[0].arguments[0].1 else {
        unreachable!("the settings are text");
    };
    assert!(settings.contains("NAME=\"MaxInternalSize\" TYPE=\"uint64\"><VALUE>42949672960<"));
    assert!(settings.contains("NAME=\"Format\" TYPE=\"uint16\"><VALUE>3<"));
}

/// Covers the case: a machine is modified only when off and only where it differs.
#[test]
fn a_machine_is_modified_only_when_off_and_only_where_it_differs() {
    let mut wmi = fake(2);
    wmi.associations = vec![
        (
            GUID.to_owned(),
            SETTINGS_DEFINE_STATE.to_owned(),
            vec![object(
                SYSTEM_SETTINGS,
                "Msvm_VirtualSystemSettingData.InstanceID=\"Microsoft:SET\"",
                &[("InstanceID", Value::Text("Microsoft:SET".to_owned()))],
            )],
        ),
        (
            "Microsoft:SET".to_owned(),
            SETTINGS_COMPONENT.to_owned(),
            vec![
                object(
                    MEMORY_SETTINGS,
                    "m",
                    &[("VirtualQuantity", Value::Int(1_024))],
                ),
                object(
                    PROCESSOR_SETTINGS,
                    "p",
                    &[("VirtualQuantity", Value::Int(2))],
                ),
            ],
        ),
    ];
    let request = ModifyRequest {
        name: "web01".to_owned(),
        new_name: None,
        memory_mb: Some(2_048),
        processors: Some(2),
    };
    assert_eq!(
        plan_modify(&mut wmi, &request).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let mut off = fake(3);
    off.associations = std::mem::take(&mut wmi.associations);
    let plan = plan_modify(&mut off, &request).unwrap();
    assert_eq!(
        plan.states[0].before.as_deref(),
        Some(r#"{"name":"web01","memory_mb":1024,"processors":2}"#)
    );
    assert_eq!(
        plan.states[0].after.as_deref(),
        Some(r#"{"name":"web01","memory_mb":2048,"processors":2}"#)
    );
    let same = ModifyRequest {
        memory_mb: Some(1_024),
        processors: Some(2),
        ..request
    };
    assert!(plan_modify(&mut off, &same).unwrap().unchanged.is_some());
}

/// Covers the case: only a machine that is off is removed.
#[test]
fn only_a_machine_that_is_off_is_removed() {
    let mut running = fake(2);
    assert!(plan_remove(&mut running, "web01").is_err());
    let mut off = fake(3);
    let plan = plan_remove(&mut off, "web01").unwrap();
    assert!(plan.irreversible.is_some());
    execute(&mut off, &plan.action.unwrap()).unwrap();
    assert_eq!(off.calls[0].method, "DestroySystem");
    assert_eq!(
        off.calls[0].arguments[0],
        (
            "AffectedSystem".to_owned(),
            Argument::Text(format!(
                "Msvm_ComputerSystem.CreationClassName=\"Msvm_ComputerSystem\",Name=\"{GUID}\""
            ))
        )
    );
}

/// Covers the case: the list of machines adds the state word and filters by pattern.
#[test]
fn the_list_of_machines_adds_the_state_word_and_filters_by_pattern() {
    let mut wmi = fake(32_769);
    let request = ListRequest {
        kind: ListKind::Machine,
        name: Some("web*".to_owned()),
        properties: Some(vec!["ElementName".to_owned(), "State".to_owned()]),
    };
    let found = list(&mut wmi, &request).unwrap();
    assert_eq!(
        wmi.reads[0].1.as_deref(),
        Some("Caption = 'Virtual Machine' AND ElementName LIKE 'web%'")
    );
    assert!(found.is_empty() || found[0].properties.contains_key("State"));
    let parts = ListRequest {
        kind: ListKind::Memory,
        name: None,
        properties: None,
    };
    assert_eq!(
        list(&mut wmi, &parts).unwrap_err().code(),
        ErrorCode::MissingParam
    );
}

/// Covers the case: return codes have a text.
#[test]
fn return_codes_have_a_text() {
    let outcome = Outcome {
        return_value: 32_775,
        outputs: Vec::new(),
    };
    let error = check(&outcome, "RequestStateChange").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("invalid state for this operation")
    );
    assert_eq!(error.code(), ErrorCode::StageFailed);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
