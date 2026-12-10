// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::hyperv::plan
// Responsibility:   Planning and execution of the Hyper-V commands on the interface of WMI.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Planning and execution of the Hyper-V commands on the interface of WMI.
//!
//! The commands work on the trait [`Wmi`]: reads of instances and of
//! associated instances, calls of methods and a pause. The implementation on
//! Windows calls the provider `root\virtualization\v2`; the tests use a fake
//! that records the calls, so the conditions, the texts of the embedded
//! instances and the order of the calls are checked on every system.

use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::CimObject;
use nurt_contracts::value::Value;

use super::cimxml::{self, text, unsigned16, unsigned64};
use super::model::{
    ADAPTER_SETTINGS, COMPUTER_SYSTEM, DISK_IMAGE_SETTINGS, DISK_SETTINGS, IMAGE_SERVICE,
    MACHINE_CAPTION, MANAGEMENT_SERVICE, MEMORY_SETTINGS, PROCESSOR_SETTINGS, REQUEST_OFF,
    REQUEST_PAUSED, REQUEST_RESET, REQUEST_RUNNING, REQUEST_SAVED, SETTINGS_COMPONENT,
    SETTINGS_DEFINE_STATE, SHUTDOWN_COMPONENT, SNAPSHOT_FULL, SNAPSHOT_OF_SYSTEM, SNAPSHOT_SERVICE,
    SWITCH, SYSTEM_SETTINGS, VmState, check_name, instance_id_of_path, like_pattern, literal,
    name_of_path,
};
use crate::admin::StateChange;
use crate::cim::invoke::Argument;

/// Interval between two readings of the state of a machine.
const STATE_POLL: Duration = Duration::from_millis(500);

/// Most processors of a machine that the commands accept.
pub(crate) const MAX_PROCESSORS: u64 = 240;

/// Least memory of a machine that the commands accept, in mebibytes.
pub(crate) const MIN_MEMORY_MB: u64 = 32;

/// Result of a call of a method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    /// `ReturnValue`; a job that the method started has completed when the
    /// value is 0.
    pub(crate) return_value: i64,
    /// The output parameters that are texts, by name.
    pub(crate) outputs: Vec<(String, String)>,
}

impl Outcome {
    /// The text output with the name.
    pub(crate) fn output(&self, name: &str) -> Option<&str> {
        self.outputs
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The interface of the provider that the commands use.
pub(crate) trait Wmi {
    /// Instances of `class` that meet `condition`, with the properties.
    ///
    /// # Errors
    ///
    /// The error of the provider.
    fn read(
        &mut self,
        class: &str,
        condition: Option<&str>,
        properties: &[&str],
    ) -> Result<Vec<CimObject>>;

    /// Objects of `result_class` associated with the object at `source`
    /// through `association`.
    ///
    /// # Errors
    ///
    /// The error of the provider.
    fn associated(
        &mut self,
        source: &str,
        association: &str,
        result_class: &str,
    ) -> Result<Vec<CimObject>>;

    /// Calls `method` on the one instance of `class` that meets `condition`.
    ///
    /// # Errors
    ///
    /// `E_NOT_FOUND` when no instance meets the condition and
    /// `E_INVALID_VALUE` when several do; the error of the provider; and
    /// `E_STAGE_FAILED` when a job that the method started fails.
    fn call(
        &mut self,
        class: &str,
        condition: &str,
        method: &str,
        arguments: Vec<(String, Argument)>,
    ) -> Result<Outcome>;

    /// Waits for `duration`, ending early with the error of a cancelled or
    /// expired execution.
    ///
    /// # Errors
    ///
    /// `E_CANCELLED` or `E_TIMEOUT`.
    fn pause(&mut self, duration: Duration) -> Result<()>;
}

/// Builds the error of an invalid argument.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// Returns the text property of the object.
fn text_of(object: &CimObject, name: &str) -> Option<String> {
    match object.properties.get(name) {
        Some(Value::Text(value)) => Some(value.clone()),
        _ => None,
    }
}

/// Returns the number property of the object.
fn number_of(object: &CimObject, name: &str) -> Option<i64> {
    match object.properties.get(name) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

/// The text of the meaning of a `ReturnValue` of the provider.
fn return_text(code: i64) -> &'static str {
    match code {
        4096 => "a job was started but its path was not reported",
        32_768 => "failed",
        32_769 => "access denied",
        32_770 => "not supported",
        32_771 => "the status is unknown",
        32_772 => "timeout",
        32_773 => "invalid parameter",
        32_774 => "the system is in use",
        32_775 => "invalid state for this operation",
        32_776 => "incorrect data type",
        32_777 => "the system is not available",
        32_778 => "out of memory",
        _ => "the provider refused the operation",
    }
}

/// Fails with `E_STAGE_FAILED` when a call did not return 0.
fn check(outcome: &Outcome, method: &str) -> Result<()> {
    if outcome.return_value == 0 {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::StageFailed,
        format!(
            "`{method}` returned {}: {}",
            outcome.return_value,
            return_text(outcome.return_value)
        ),
    )
    .with_detail(
        "return_value",
        serde_json::Value::from(outcome.return_value),
    ))
}

/// Condition that selects the one instance of a service class.
fn service(class: &str) -> String {
    format!("CreationClassName = '{class}'")
}

/// A machine of the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Machine {
    /// `Name`: the GUID of the machine.
    pub(crate) name: String,
    /// `ElementName`: the name that the user gave.
    pub(crate) display: String,
    /// State of the machine.
    pub(crate) state: VmState,
    /// Path of the instance.
    pub(crate) path: String,
}

/// Builds the machine from the object.
fn machine_of(object: &CimObject) -> Result<Machine> {
    let name = text_of(object, "Name")
        .ok_or_else(|| Error::new(ErrorCode::StageFailed, "a machine has no `Name`"))?;
    Ok(Machine {
        display: text_of(object, "ElementName").unwrap_or_else(|| name.clone()),
        state: VmState::from_code(number_of(object, "EnabledState").unwrap_or(0)),
        path: object.path.clone(),
        name,
    })
}

const MACHINE_PROPERTIES: [&str; 4] = ["CreationClassName", "Name", "ElementName", "EnabledState"];

/// Returns the condition that selects the machine by identity.
fn machine_condition(identity: &str) -> Result<String> {
    let value = literal(identity)?;
    Ok(format!(
        "Caption = '{MACHINE_CAPTION}' AND (ElementName = {value} OR Name = {value})"
    ))
}

/// The one machine that `identity` names: the name or the GUID.
///
/// # Errors
///
/// `E_NOT_FOUND` when no machine has the name and `E_INVALID_VALUE` when
/// several do; the second error lists their GUIDs.
pub(crate) fn find_machine(wmi: &mut dyn Wmi, identity: &str) -> Result<Machine> {
    check_name(identity)?;
    let condition = machine_condition(identity)?;
    let found = wmi.read(COMPUTER_SYSTEM, Some(&condition), &MACHINE_PROPERTIES)?;
    match found.as_slice() {
        [] => Err(Error::new(
            ErrorCode::NotFound,
            format!("there is no virtual machine `{identity}`"),
        )
        .with_found(identity)),
        [only] => machine_of(only),
        many => {
            let mut error = invalid(format!(
                "`{identity}` names more than one machine; use the GUID"
            ))
            .with_found(identity);
            for object in many {
                error = error.with_sample(text_of(object, "Name").unwrap_or_default());
            }
            Err(error)
        }
    }
}

/// The state of a machine now.
fn current_state(wmi: &mut dyn Wmi, machine: &Machine) -> Result<VmState> {
    let condition = format!("Name = {}", literal(&machine.name)?);
    let found = wmi.read(COMPUTER_SYSTEM, Some(&condition), &MACHINE_PROPERTIES)?;
    found
        .first()
        .map(|object| machine_of(object).map(|fresh| fresh.state))
        .transpose()?
        .ok_or_else(|| {
            Error::new(
                ErrorCode::NotFound,
                format!("the machine `{}` is gone", machine.display),
            )
        })
}

/// Waits until the machine has the state, for at most `wait`.
fn wait_for_state(
    wmi: &mut dyn Wmi,
    machine: &Machine,
    expected: VmState,
    wait: Duration,
) -> Result<()> {
    let mut waited = Duration::ZERO;
    loop {
        let state = current_state(wmi, machine)?;
        if state == expected {
            return Ok(());
        }
        if waited >= wait {
            return Err(Error::new(
                ErrorCode::Timeout,
                format!(
                    "the machine `{}` is {} and not {} after {} s",
                    machine.display,
                    state.word(),
                    expected.word(),
                    wait.as_secs()
                ),
            )
            .with_effect_applied(true));
        }
        wmi.pause(STATE_POLL)?;
        waited += STATE_POLL;
    }
}

/// Target of the change of the state of a machine.
fn machine_target(machine: &Machine) -> String {
    format!("vm:{}", machine.name)
}

/// What a command does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// Changes the power state of a machine.
    Power {
        /// The machine.
        machine: Machine,
        /// The change.
        action: PowerAction,
        /// Turn off without the guest.
        force: bool,
        /// How long to wait for the new state.
        wait: Duration,
    },
    /// Takes a checkpoint.
    CheckpointCreate {
        /// The machine.
        machine: Machine,
        /// Name of the checkpoint.
        label: Option<String>,
    },
    /// Applies a checkpoint.
    CheckpointApply {
        /// The machine.
        machine: Machine,
        /// The checkpoint.
        snapshot: Snapshot,
    },
    /// Removes a checkpoint.
    CheckpointRemove {
        /// The checkpoint.
        snapshot: Snapshot,
    },
    /// Defines a machine.
    CreateMachine {
        /// Parameters of the new machine.
        request: CreateMachineRequest,
    },
    /// Creates a virtual hard disk.
    CreateDisk {
        /// Parameters of the new disk.
        request: CreateDiskRequest,
    },
    /// Changes the memory, the processors or the name of a machine.
    ModifyMachine {
        /// The machine.
        machine: Machine,
        /// The change.
        request: ModifyRequest,
    },
    /// Destroys the definition of a machine.
    RemoveMachine {
        /// The machine.
        machine: Machine,
    },
}

/// The plan of a changing command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// What to do; absent when nothing is to be done.
    pub(crate) action: Option<Action>,
    /// States that the log records, as far as they are known.
    pub(crate) states: Vec<StateChange>,
    /// The reason when the change cannot be undone.
    pub(crate) irreversible: Option<String>,
    /// The system already has the requested state.
    pub(crate) unchanged: Option<String>,
    /// Remarks for the preview.
    pub(crate) notes: Vec<String>,
}

impl Plan {
    /// Builds the outcome of a change that was not needed.
    fn unchanged(reason: impl Into<String>) -> Self {
        Self {
            unchanged: Some(reason.into()),
            ..Self::default()
        }
    }
}

/// Change of the power state of a machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PowerAction {
    /// Start, also from a saved or paused machine.
    Start,
    /// Shut down through the guest, or turn off with `force`.
    Stop,
    /// Save the state to disk.
    Save,
    /// Pause.
    Pause,
    /// Resume a paused machine.
    Resume,
    /// Reset, like the button of a computer.
    Reset,
}

impl PowerAction {
    /// The action named by `text`.
    #[must_use]
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "start" => Some(Self::Start),
            "stop" => Some(Self::Stop),
            "save" => Some(Self::Save),
            "pause" => Some(Self::Pause),
            "resume" => Some(Self::Resume),
            "reset" => Some(Self::Reset),
            _ => None,
        }
    }

    /// The word of the action.
    #[must_use]
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Save => "save",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Reset => "reset",
        }
    }

    /// The state after the action.
    const fn result(self) -> VmState {
        match self {
            Self::Start | Self::Resume | Self::Reset => VmState::Running,
            Self::Stop => VmState::Off,
            Self::Save => VmState::Saved,
            Self::Pause => VmState::Paused,
        }
    }

    /// The states in which the action can be made.
    fn allowed(self, force: bool) -> &'static [VmState] {
        match self {
            Self::Start => &[VmState::Off, VmState::Saved, VmState::Paused],
            Self::Stop if force => &[VmState::Running, VmState::Paused, VmState::Saved],
            Self::Stop | Self::Save => &[VmState::Running, VmState::Paused],
            Self::Pause | Self::Reset => &[VmState::Running],
            Self::Resume => &[VmState::Paused],
        }
    }
}

/// The parameters of `vm.power`.
#[derive(Debug, Clone)]
pub(crate) struct PowerRequest {
    /// Name or GUID of the machine.
    pub(crate) name: String,
    /// The change.
    pub(crate) action: PowerAction,
    /// Turn off without the guest.
    pub(crate) force: bool,
    /// How long to wait for the new state.
    pub(crate) wait: Duration,
}

/// Why a reset cannot be undone.
pub(crate) const RESET_REASON: &str =
    "a reset discards the state of the memory of the machine and cannot be undone";

/// Plans a change of the power state.
///
/// # Errors
///
/// The errors of [`find_machine`], and `E_INVALID_VALUE` when the machine is
/// in a state in which the action cannot be made.
pub(crate) fn plan_power(wmi: &mut dyn Wmi, request: &PowerRequest) -> Result<Plan> {
    let machine = find_machine(wmi, &request.name)?;
    let action = request.action;
    let result = action.result();
    if machine.state == result && action != PowerAction::Reset {
        return Ok(Plan::unchanged(format!(
            "`{}` is already {}",
            machine.display,
            result.word()
        )));
    }
    if !action.allowed(request.force).contains(&machine.state) {
        let hint = if action == PowerAction::Stop {
            "; `force: true` also turns off a saved machine"
        } else {
            ""
        };
        return Err(invalid(format!(
            "`{}` is {} and cannot be asked to {}{hint}",
            machine.display,
            machine.state.word(),
            action.word()
        ))
        .with_found(machine.state.word()));
    }
    let state = StateChange::new(
        machine_target(&machine),
        Some(machine.state.word().to_owned()),
        Some(result.word().to_owned()),
    );
    let irreversible = (action == PowerAction::Reset).then(|| RESET_REASON.to_owned());
    Ok(Plan {
        action: Some(Action::Power {
            machine,
            action,
            force: request.force,
            wait: request.wait,
        }),
        states: vec![state],
        irreversible,
        ..Plan::default()
    })
}

/// Plans the power action of the machine.
fn power(
    wmi: &mut dyn Wmi,
    machine: &Machine,
    action: PowerAction,
    force: bool,
    wait: Duration,
) -> Result<()> {
    if action == PowerAction::Stop && !force {
        let condition = format!("SystemName = {}", literal(&machine.name)?);
        let outcome = wmi.call(
            SHUTDOWN_COMPONENT,
            &condition,
            "InitiateShutdown",
            vec![
                ("Force".to_owned(), Argument::Bool(false)),
                ("Reason".to_owned(), Argument::Text("Nurt".to_owned())),
            ],
        )?;
        check(&outcome, "InitiateShutdown").map_err(|error| error.with_help("help vm.power"))?;
    } else {
        let code = match action {
            PowerAction::Start | PowerAction::Resume => REQUEST_RUNNING,
            PowerAction::Stop => REQUEST_OFF,
            PowerAction::Save => REQUEST_SAVED,
            PowerAction::Pause => REQUEST_PAUSED,
            PowerAction::Reset => REQUEST_RESET,
        };
        let condition = format!(
            "CreationClassName = '{COMPUTER_SYSTEM}' AND Name = {}",
            literal(&machine.name)?
        );
        let outcome = wmi.call(
            COMPUTER_SYSTEM,
            &condition,
            "RequestStateChange",
            vec![("RequestedState".to_owned(), Argument::Int(code))],
        )?;
        check(&outcome, "RequestStateChange")?;
    }
    wait_for_state(wmi, machine, action.result(), wait)
}

/// A checkpoint of a machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Snapshot {
    /// Path of the settings that describe the checkpoint.
    pub(crate) path: String,
    /// The name of the checkpoint.
    pub(crate) name: String,
    /// `InstanceID` of the checkpoint.
    pub(crate) id: String,
    /// The machine that the checkpoint belongs to.
    pub(crate) machine: String,
}

/// The checkpoints of a machine.
///
/// # Errors
///
/// The error of the provider.
pub(crate) fn snapshots(wmi: &mut dyn Wmi, machine: &Machine) -> Result<Vec<Snapshot>> {
    let found = wmi.associated(&machine.path, SNAPSHOT_OF_SYSTEM, SYSTEM_SETTINGS)?;
    Ok(found
        .iter()
        .map(|object| Snapshot {
            path: object.path.clone(),
            name: text_of(object, "ElementName").unwrap_or_default(),
            id: text_of(object, "InstanceID").unwrap_or_default(),
            machine: machine.name.clone(),
        })
        .collect())
}

/// The one checkpoint of the machine that `selector` names: the name or the
/// `InstanceID`.
///
/// # Errors
///
/// `E_NOT_FOUND` for no checkpoint and `E_INVALID_VALUE` for several.
pub(crate) fn find_snapshot(
    wmi: &mut dyn Wmi,
    machine: &Machine,
    selector: &str,
) -> Result<Snapshot> {
    let all = snapshots(wmi, machine)?;
    let mut matching: Vec<Snapshot> = all
        .into_iter()
        .filter(|snapshot| snapshot.name == selector || snapshot.id == selector)
        .collect();
    match matching.len() {
        0 => Err(Error::new(
            ErrorCode::NotFound,
            format!(
                "the machine `{}` has no checkpoint `{selector}`",
                machine.display
            ),
        )
        .with_found(selector)),
        1 => Ok(matching.remove(0)),
        _ => Err(invalid(format!(
            "`{selector}` names more than one checkpoint; use the `InstanceID`"
        ))
        .with_found(selector)),
    }
}

/// Change of the checkpoints of a machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckpointAction {
    /// Take a checkpoint.
    Create,
    /// Return the machine to a checkpoint.
    Apply,
    /// Delete a checkpoint.
    Remove,
}

impl CheckpointAction {
    /// The action named by `text`.
    #[must_use]
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "create" => Some(Self::Create),
            "apply" => Some(Self::Apply),
            "remove" => Some(Self::Remove),
            _ => None,
        }
    }
}

/// The parameters of `vm.checkpoint`.
#[derive(Debug, Clone)]
pub(crate) struct CheckpointRequest {
    /// Name or GUID of the machine.
    pub(crate) name: String,
    /// The change.
    pub(crate) action: CheckpointAction,
    /// The checkpoint to apply or remove, by name or `InstanceID`; the name
    /// of a new checkpoint for `create`.
    pub(crate) checkpoint: Option<String>,
}

/// Why the application of a checkpoint cannot be undone.
pub(crate) const APPLY_REASON: &str = "applying a checkpoint discards the changes made since it was taken; take a checkpoint first with action: create";

/// Why the removal of a checkpoint cannot be undone.
pub(crate) const REMOVE_CHECKPOINT_REASON: &str =
    "a removed checkpoint cannot be restored; its changes are merged into the disks";

/// Plans a change of the checkpoints.
///
/// # Errors
///
/// The errors of [`find_machine`] and [`find_snapshot`], and
/// `E_MISSING_PARAM` for `apply` and `remove` without a checkpoint.
pub(crate) fn plan_checkpoint(wmi: &mut dyn Wmi, request: &CheckpointRequest) -> Result<Plan> {
    let machine = find_machine(wmi, &request.name)?;
    if machine.state == VmState::Busy {
        return Err(invalid(format!(
            "`{}` is busy; wait for the transition to end",
            machine.display
        )));
    }
    match request.action {
        CheckpointAction::Create => {
            if let Some(label) = &request.checkpoint {
                check_name(label)?;
            }
            let label = request.checkpoint.clone();
            let target = format!(
                "vm:{}/checkpoint:{}",
                machine.name,
                label.as_deref().unwrap_or("new")
            );
            Ok(Plan {
                states: vec![StateChange::new(
                    target,
                    Some("absent".to_owned()),
                    Some("present".to_owned()),
                )],
                action: Some(Action::CheckpointCreate { machine, label }),
                ..Plan::default()
            })
        }
        CheckpointAction::Apply | CheckpointAction::Remove => {
            let selector = request.checkpoint.as_deref().ok_or_else(|| {
                Error::new(
                    ErrorCode::MissingParam,
                    "`checkpoint` names the checkpoint to apply or remove",
                )
            })?;
            let snapshot = find_snapshot(wmi, &machine, selector)?;
            if request.action == CheckpointAction::Apply {
                let state = StateChange::new(
                    machine_target(&machine),
                    Some(machine.state.word().to_owned()),
                    Some(format!("checkpoint:{}", snapshot.name)),
                );
                Ok(Plan {
                    action: Some(Action::CheckpointApply { machine, snapshot }),
                    states: vec![state],
                    irreversible: Some(APPLY_REASON.to_owned()),
                    ..Plan::default()
                })
            } else {
                let state = StateChange::new(
                    format!("vm:{}/checkpoint:{}", machine.name, snapshot.id),
                    Some(snapshot.name.clone()),
                    Some("absent".to_owned()),
                );
                Ok(Plan {
                    action: Some(Action::CheckpointRemove { snapshot }),
                    states: vec![state],
                    irreversible: Some(REMOVE_CHECKPOINT_REASON.to_owned()),
                    ..Plan::default()
                })
            }
        }
    }
}

/// The condition that selects the management service of the provider.
fn management() -> String {
    service(MANAGEMENT_SERVICE)
}

/// Plans the creation of a checkpoint of the machine.
fn create_checkpoint(
    wmi: &mut dyn Wmi,
    machine: &Machine,
    label: Option<&str>,
) -> Result<Vec<StateChange>> {
    let outcome = wmi.call(
        SNAPSHOT_SERVICE,
        &service(SNAPSHOT_SERVICE),
        "CreateSnapshot",
        vec![
            (
                "AffectedSystem".to_owned(),
                Argument::Text(machine.path.clone()),
            ),
            ("SnapshotType".to_owned(), Argument::Int(SNAPSHOT_FULL)),
        ],
    )?;
    check(&outcome, "CreateSnapshot")?;
    let path = outcome.output("ResultingSnapshot").ok_or_else(|| {
        Error::new(
            ErrorCode::StageFailed,
            "the provider did not report the checkpoint that it created",
        )
        .with_effect_applied(true)
    })?;
    let id = instance_id_of_path(path).ok_or_else(|| {
        Error::new(
            ErrorCode::StageFailed,
            format!("the path of the new checkpoint is not understood: {path}"),
        )
        .with_effect_applied(true)
    })?;
    let mut name = label.map(str::to_owned);
    if let Some(label) = label {
        let settings = cimxml::instance(
            SYSTEM_SETTINGS,
            &[text("InstanceID", &id), text("ElementName", label)],
        );
        let renamed = wmi.call(
            MANAGEMENT_SERVICE,
            &management(),
            "ModifySystemSettings",
            vec![("SystemSettings".to_owned(), Argument::Text(settings))],
        )?;
        check(&renamed, "ModifySystemSettings").map_err(|error| error.with_effect_applied(true))?;
    } else {
        let condition = format!("InstanceID = {}", literal(&id)?);
        let found = wmi.read(
            SYSTEM_SETTINGS,
            Some(&condition),
            &["InstanceID", "ElementName"],
        )?;
        name = found
            .first()
            .and_then(|object| text_of(object, "ElementName"));
    }
    Ok(vec![StateChange::new(
        format!("vm:{}/checkpoint:{id}", machine.name),
        Some("absent".to_owned()),
        name.or_else(|| Some("present".to_owned())),
    )])
}

/// The parameters of `vm.create` for a machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreateMachineRequest {
    /// Name of the new machine.
    pub(crate) name: String,
    /// Generation: 1 or 2.
    pub(crate) generation: u8,
    /// Startup memory in mebibytes.
    pub(crate) memory_mb: u64,
    /// Number of virtual processors.
    pub(crate) processors: u64,
}

/// The parameters of `vm.create` for a virtual hard disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreateDiskRequest {
    /// Full path of the file.
    pub(crate) path: String,
    /// Maximum size in bytes.
    pub(crate) size: u64,
    /// A dynamically expanding disk; otherwise a fixed one.
    pub(crate) dynamic: bool,
}

/// Plans the definition of a machine.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a name, a generation, a size of memory or a number
/// of processors that is not valid, and `E_EXISTS` when a machine has the
/// name already.
pub(crate) fn plan_create_machine(
    wmi: &mut dyn Wmi,
    request: &CreateMachineRequest,
) -> Result<Plan> {
    check_name(&request.name)?;
    if !(1..=2).contains(&request.generation) {
        return Err(invalid("`generation` is 1 or 2").with_found(request.generation.to_string()));
    }
    if request.memory_mb < MIN_MEMORY_MB {
        return Err(invalid(format!(
            "a machine needs at least {MIN_MEMORY_MB} MiB of memory"
        )));
    }
    if request.processors == 0 || request.processors > MAX_PROCESSORS {
        return Err(invalid(format!(
            "`processors` is a number from 1 to {MAX_PROCESSORS}"
        )));
    }
    let condition = format!(
        "Caption = '{MACHINE_CAPTION}' AND ElementName = {}",
        literal(&request.name)?
    );
    if !wmi
        .read(COMPUTER_SYSTEM, Some(&condition), &MACHINE_PROPERTIES)?
        .is_empty()
    {
        return Err(Error::new(
            ErrorCode::Exists,
            format!("a virtual machine `{}` exists already", request.name),
        )
        .with_found(request.name.clone()));
    }
    Ok(Plan {
        action: Some(Action::CreateMachine {
            request: request.clone(),
        }),
        states: vec![StateChange::new(
            format!("vm:{}", request.name),
            None,
            Some(VmState::Off.word().to_owned()),
        )],
        notes: vec![format!(
            "generation {}, {} MiB of memory, {} processors, no disk and no network adapter",
            request.generation, request.memory_mb, request.processors
        )],
        ..Plan::default()
    })
}

/// Plans the creation of a virtual hard disk.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a path that is not an absolute path of a `.vhd` or
/// `.vhdx` file, or a size of zero, and `E_EXISTS` when the file exists.
pub(crate) fn plan_create_disk(request: &CreateDiskRequest) -> Result<Plan> {
    disk_format(&request.path)?;
    if request.size == 0 {
        return Err(invalid("`size` of a disk is not zero"));
    }
    if std::path::Path::new(&request.path).exists() {
        return Err(Error::new(
            ErrorCode::Exists,
            format!("the file `{}` exists already", request.path),
        )
        .with_found(request.path.clone()));
    }
    Ok(Plan {
        action: Some(Action::CreateDisk {
            request: request.clone(),
        }),
        states: vec![StateChange::new(
            format!("vhd:{}", request.path),
            None,
            Some(format!("{} bytes", request.size)),
        )],
        ..Plan::default()
    })
}

/// The value of `Format` of the settings of a disk for the path: 2 for a
/// `.vhd` file and 3 for a `.vhdx` file.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a path that is not absolute or has another
/// extension, or that holds a control character.
pub(crate) fn disk_format(path: &str) -> Result<u16> {
    if path.chars().any(char::is_control) {
        return Err(
            invalid("the path of a disk must not have a control character").with_found(path),
        );
    }
    let absolute =
        (path.len() > 2 && path.as_bytes().get(1) == Some(&b':')) || path.starts_with("\\\\");
    if !absolute {
        return Err(invalid(format!(
            "`{path}` is not an absolute path such as D:\\vm\\disk.vhdx"
        ))
        .with_found(path));
    }
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".vhdx") {
        Ok(3)
    } else if lower.ends_with(".vhd") {
        Ok(2)
    } else {
        Err(invalid("the file of a disk ends with .vhdx or .vhd").with_found(path))
    }
}

/// The parameters of `vm.modify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModifyRequest {
    /// Name or GUID of the machine.
    pub(crate) name: String,
    /// New name.
    pub(crate) new_name: Option<String>,
    /// New startup memory in mebibytes.
    pub(crate) memory_mb: Option<u64>,
    /// New number of processors.
    pub(crate) processors: Option<u64>,
}

/// The resources of a machine that `vm.modify` reads and writes.
struct Resources {
    settings_id: String,
    memory: CimObject,
    processor: CimObject,
}

/// Returns the first object associated with the source.
fn first_associated(
    wmi: &mut dyn Wmi,
    source: &str,
    association: &str,
    class: &str,
    what: &str,
) -> Result<CimObject> {
    wmi.associated(source, association, class)?
        .into_iter()
        .next()
        .ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                format!("the provider reports no {what} of the machine"),
            )
        })
}

/// Returns the resources of the machine.
fn resources(wmi: &mut dyn Wmi, machine: &Machine) -> Result<Resources> {
    let settings = first_associated(
        wmi,
        &machine.path,
        SETTINGS_DEFINE_STATE,
        SYSTEM_SETTINGS,
        "settings",
    )?;
    let memory = first_associated(
        wmi,
        &settings.path,
        SETTINGS_COMPONENT,
        MEMORY_SETTINGS,
        "memory",
    )?;
    let processor = first_associated(
        wmi,
        &settings.path,
        SETTINGS_COMPONENT,
        PROCESSOR_SETTINGS,
        "processors",
    )?;
    Ok(Resources {
        settings_id: text_of(&settings, "InstanceID").unwrap_or_default(),
        memory,
        processor,
    })
}

/// The state document of the settings of a machine that `vm.modify` changes.
fn settings_state(name: &str, memory_mb: u64, processors: u64) -> String {
    let mut map = serde_json::Map::new();
    map.insert("name".to_owned(), serde_json::Value::from(name));
    map.insert("memory_mb".to_owned(), serde_json::Value::from(memory_mb));
    map.insert("processors".to_owned(), serde_json::Value::from(processors));
    serde_json::Value::Object(map).to_string()
}

/// Plans the change of a machine.
///
/// # Errors
///
/// The errors of [`find_machine`], `E_INVALID_VALUE` for a value that is not
/// valid or for a change of memory or processors of a machine that is not
/// off, and `E_MISSING_PARAM` when nothing is to change.
pub(crate) fn plan_modify(wmi: &mut dyn Wmi, request: &ModifyRequest) -> Result<Plan> {
    if request.new_name.is_none() && request.memory_mb.is_none() && request.processors.is_none() {
        return Err(Error::new(
            ErrorCode::MissingParam,
            "`vm.modify` needs at least one of `new_name`, `memory` and `processors`",
        ));
    }
    if let Some(name) = &request.new_name {
        check_name(name)?;
    }
    if request.memory_mb.is_some_and(|mb| mb < MIN_MEMORY_MB) {
        return Err(invalid(format!(
            "a machine needs at least {MIN_MEMORY_MB} MiB of memory"
        )));
    }
    if request
        .processors
        .is_some_and(|count| count == 0 || count > MAX_PROCESSORS)
    {
        return Err(invalid(format!(
            "`processors` is a number from 1 to {MAX_PROCESSORS}"
        )));
    }
    let machine = find_machine(wmi, &request.name)?;
    let found = resources(wmi, &machine)?;
    let memory_before = number_of(&found.memory, "VirtualQuantity").unwrap_or(0);
    let processors_before = number_of(&found.processor, "VirtualQuantity").unwrap_or(0);
    let memory = request
        .memory_mb
        .filter(|mb| u64::try_from(memory_before) != Ok(*mb));
    let processors = request
        .processors
        .filter(|count| u64::try_from(processors_before) != Ok(*count));
    let renamed = request
        .new_name
        .clone()
        .filter(|name| *name != machine.display);
    if memory.is_none() && processors.is_none() && renamed.is_none() {
        return Ok(Plan::unchanged(format!(
            "`{}` has the requested values already",
            machine.display
        )));
    }
    if (memory.is_some() || processors.is_some()) && machine.state != VmState::Off {
        return Err(invalid(format!(
            "`{}` is {}; memory and processors are changed while it is off",
            machine.display,
            machine.state.word()
        ))
        .with_found(machine.state.word()));
    }
    let before = settings_state(
        &machine.display,
        u64::try_from(memory_before).unwrap_or(0),
        u64::try_from(processors_before).unwrap_or(0),
    );
    let after = settings_state(
        renamed.as_deref().unwrap_or(&machine.display),
        memory.unwrap_or_else(|| u64::try_from(memory_before).unwrap_or(0)),
        processors.unwrap_or_else(|| u64::try_from(processors_before).unwrap_or(0)),
    );
    let state = StateChange::new(machine_target(&machine), Some(before), Some(after));
    Ok(Plan {
        action: Some(Action::ModifyMachine {
            machine,
            request: ModifyRequest {
                name: request.name.clone(),
                new_name: renamed,
                memory_mb: memory,
                processors,
            },
        }),
        states: vec![state],
        ..Plan::default()
    })
}

/// Plans the modification of the machine.
fn modify_machine(wmi: &mut dyn Wmi, machine: &Machine, request: &ModifyRequest) -> Result<()> {
    let found = resources(wmi, machine)?;
    let mut changed = false;
    if request.memory_mb.is_some() || request.processors.is_some() {
        let mut documents = Vec::new();
        if let Some(mb) = request.memory_mb {
            documents.push(cimxml::instance(
                MEMORY_SETTINGS,
                &[
                    text(
                        "InstanceID",
                        &text_of(&found.memory, "InstanceID").unwrap_or_default(),
                    ),
                    unsigned64("VirtualQuantity", mb),
                    unsigned64("Reservation", mb),
                    unsigned64("Limit", mb),
                ],
            ));
        }
        if let Some(count) = request.processors {
            documents.push(cimxml::instance(
                PROCESSOR_SETTINGS,
                &[
                    text(
                        "InstanceID",
                        &text_of(&found.processor, "InstanceID").unwrap_or_default(),
                    ),
                    unsigned64("VirtualQuantity", count),
                ],
            ));
        }
        let outcome = wmi.call(
            MANAGEMENT_SERVICE,
            &management(),
            "ModifyResourceSettings",
            vec![("ResourceSettings".to_owned(), Argument::TextList(documents))],
        )?;
        check(&outcome, "ModifyResourceSettings")?;
        changed = true;
    }
    if let Some(name) = &request.new_name {
        let settings = cimxml::instance(
            SYSTEM_SETTINGS,
            &[
                text("InstanceID", &found.settings_id),
                text("ElementName", name),
            ],
        );
        let outcome = wmi.call(
            MANAGEMENT_SERVICE,
            &management(),
            "ModifySystemSettings",
            vec![("SystemSettings".to_owned(), Argument::Text(settings))],
        )?;
        check(&outcome, "ModifySystemSettings")
            .map_err(|error| error.with_effect_applied(changed))?;
    }
    Ok(())
}

/// Plans the removal of a machine.
///
/// # Errors
///
/// The errors of [`find_machine`], and `E_INVALID_VALUE` when the machine is
/// not off.
pub(crate) fn plan_remove(wmi: &mut dyn Wmi, name: &str) -> Result<Plan> {
    let machine = find_machine(wmi, name)?;
    if machine.state != VmState::Off {
        return Err(invalid(format!(
            "`{}` is {}; turn it off with `vm.power action: stop` first",
            machine.display,
            machine.state.word()
        ))
        .with_found(machine.state.word()));
    }
    let state = StateChange::new(
        machine_target(&machine),
        Some(machine.state.word().to_owned()),
        None,
    );
    Ok(Plan {
        action: Some(Action::RemoveMachine { machine }),
        states: vec![state],
        irreversible: Some(REMOVE_MACHINE_REASON.to_owned()),
        notes: vec!["the files of the virtual disks are not deleted".to_owned()],
        ..Plan::default()
    })
}

/// Why the removal of a machine cannot be undone.
pub(crate) const REMOVE_MACHINE_REASON: &str = "the definition of the machine, with its checkpoints, is destroyed; only the files of its disks stay";

/// Executes the action and returns the states that it produced; an empty
/// list means that the states of the plan are the states of the change.
///
/// # Errors
///
/// The errors of the provider and of the jobs it starts; an error after a
/// first step of an action that has several says that part of the change is
/// applied.
pub(crate) fn execute(wmi: &mut dyn Wmi, action: &Action) -> Result<Vec<StateChange>> {
    match action {
        Action::Power {
            machine,
            action,
            force,
            wait,
        } => {
            power(wmi, machine, *action, *force, *wait)?;
            Ok(vec![StateChange::new(
                machine_target(machine),
                Some(machine.state.word().to_owned()),
                Some(action.result().word().to_owned()),
            )])
        }
        Action::CheckpointCreate { machine, label } => {
            create_checkpoint(wmi, machine, label.as_deref())
        }
        Action::CheckpointApply { machine, snapshot } => {
            let outcome = wmi.call(
                SNAPSHOT_SERVICE,
                &service(SNAPSHOT_SERVICE),
                "ApplySnapshot",
                vec![("Snapshot".to_owned(), Argument::Text(snapshot.path.clone()))],
            )?;
            check(&outcome, "ApplySnapshot")?;
            Ok(vec![StateChange::new(
                machine_target(machine),
                Some(machine.state.word().to_owned()),
                Some(format!("checkpoint:{}", snapshot.name)),
            )])
        }
        Action::CheckpointRemove { snapshot } => {
            let outcome = wmi.call(
                SNAPSHOT_SERVICE,
                &service(SNAPSHOT_SERVICE),
                "DestroySnapshot",
                vec![(
                    "AffectedSnapshot".to_owned(),
                    Argument::Text(snapshot.path.clone()),
                )],
            )?;
            check(&outcome, "DestroySnapshot")?;
            Ok(vec![StateChange::new(
                format!("vm:{}/checkpoint:{}", snapshot.machine, snapshot.id),
                Some(snapshot.name.clone()),
                Some("absent".to_owned()),
            )])
        }
        Action::CreateMachine { request } => create_machine(wmi, request),
        Action::CreateDisk { request } => create_disk(wmi, request),
        Action::ModifyMachine { machine, request } => {
            modify_machine(wmi, machine, request)?;
            Ok(Vec::new())
        }
        Action::RemoveMachine { machine } => {
            let outcome = wmi.call(
                MANAGEMENT_SERVICE,
                &management(),
                "DestroySystem",
                vec![(
                    "AffectedSystem".to_owned(),
                    Argument::Text(machine.path.clone()),
                )],
            )?;
            check(&outcome, "DestroySystem")?;
            Ok(vec![StateChange::new(
                machine_target(machine),
                Some(machine.state.word().to_owned()),
                None,
            )])
        }
    }
}

/// Plans the creation of a machine.
fn create_machine(wmi: &mut dyn Wmi, request: &CreateMachineRequest) -> Result<Vec<StateChange>> {
    let settings = cimxml::instance(
        SYSTEM_SETTINGS,
        &[
            text("ElementName", &request.name),
            text(
                "VirtualSystemSubType",
                &format!("Microsoft:Hyper-V:SubType:{}", request.generation),
            ),
        ],
    );
    let outcome = wmi.call(
        MANAGEMENT_SERVICE,
        &management(),
        "DefineSystem",
        vec![("SystemSettings".to_owned(), Argument::Text(settings))],
    )?;
    check(&outcome, "DefineSystem")?;
    let path = outcome.output("ResultingSystem").ok_or_else(|| {
        Error::new(
            ErrorCode::StageFailed,
            "the provider did not report the machine that it defined",
        )
        .with_effect_applied(true)
    })?;
    let guid = name_of_path(path).ok_or_else(|| {
        Error::new(
            ErrorCode::StageFailed,
            format!("the path of the new machine is not understood: {path}"),
        )
        .with_effect_applied(true)
    })?;
    let machine = Machine {
        name: guid.clone(),
        display: request.name.clone(),
        state: VmState::Off,
        path: path.to_owned(),
    };
    let modify = ModifyRequest {
        name: guid.clone(),
        new_name: None,
        memory_mb: Some(request.memory_mb),
        processors: Some(request.processors),
    };
    modify_machine(wmi, &machine, &modify).map_err(|error| {
        error
            .with_effect_applied(true)
            .with_detail("machine", serde_json::Value::from(guid.clone()))
    })?;
    Ok(vec![StateChange::new(
        format!("vm:{guid}"),
        None,
        Some(VmState::Off.word().to_owned()),
    )])
}

/// Plans the creation of a disk.
fn create_disk(wmi: &mut dyn Wmi, request: &CreateDiskRequest) -> Result<Vec<StateChange>> {
    let format = disk_format(&request.path)?;
    let kind = if request.dynamic { 3 } else { 2 };
    let settings = cimxml::instance(
        DISK_IMAGE_SETTINGS,
        &[
            unsigned16("Type", kind),
            unsigned16("Format", format),
            text("Path", &request.path),
            unsigned64("MaxInternalSize", request.size),
        ],
    );
    let outcome = wmi.call(
        IMAGE_SERVICE,
        &service(IMAGE_SERVICE),
        "CreateVirtualHardDisk",
        vec![(
            "VirtualDiskSettingData".to_owned(),
            Argument::Text(settings),
        )],
    )?;
    check(&outcome, "CreateVirtualHardDisk")?;
    Ok(vec![StateChange::new(
        format!("vhd:{}", request.path),
        None,
        Some(format!("{} bytes", request.size)),
    )])
}

/// What `vm.list` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListKind {
    /// Virtual machines.
    Machine,
    /// Virtual switches.
    Switch,
    /// Checkpoints of a machine.
    Checkpoint,
    /// Memory of a machine.
    Memory,
    /// Processors of a machine.
    Processor,
    /// Disks attached to a machine.
    Disk,
    /// Network adapters of a machine.
    Adapter,
}

impl ListKind {
    /// The kind named by `text`.
    #[must_use]
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "machine" => Some(Self::Machine),
            "switch" => Some(Self::Switch),
            "checkpoint" => Some(Self::Checkpoint),
            "memory" => Some(Self::Memory),
            "processor" => Some(Self::Processor),
            "disk" => Some(Self::Disk),
            "adapter" => Some(Self::Adapter),
            _ => None,
        }
    }
}

/// The parameters of `vm.list`.
#[derive(Debug, Clone)]
pub(crate) struct ListRequest {
    /// What to list.
    pub(crate) kind: ListKind,
    /// Name or pattern; for the kinds of a machine, the machine.
    pub(crate) name: Option<String>,
    /// Attributes to keep; all when absent.
    pub(crate) properties: Option<Vec<String>>,
}

/// Properties of a machine that the list shows by default.
const MACHINE_LIST_PROPERTIES: [&str; 9] = [
    "CreationClassName",
    "Name",
    "ElementName",
    "EnabledState",
    "HealthState",
    "OnTimeInMilliseconds",
    "TimeOfLastStateChange",
    "ProcessID",
    "InstallDate",
];

/// Keeps only the requested properties of the object.
fn keep(object: CimObject, properties: Option<&[String]>) -> CimObject {
    let Some(wanted) = properties.filter(|list| !list.is_empty()) else {
        return object;
    };
    let mut kept = object;
    kept.properties.retain(|name, _| {
        wanted
            .iter()
            .any(|wanted_name| wanted_name.eq_ignore_ascii_case(name))
    });
    kept
}

/// The objects that `vm.list` shows.
///
/// # Errors
///
/// `E_MISSING_PARAM` for a kind of a machine without a machine, the errors
/// of [`find_machine`], and the error of the provider.
pub(crate) fn list(wmi: &mut dyn Wmi, request: &ListRequest) -> Result<Vec<CimObject>> {
    let properties = request.properties.as_deref();
    match request.kind {
        ListKind::Machine | ListKind::Switch => {
            let (class, mut condition) = if request.kind == ListKind::Machine {
                (COMPUTER_SYSTEM, format!("Caption = '{MACHINE_CAPTION}'"))
            } else {
                (SWITCH, String::new())
            };
            if let Some(pattern) = &request.name {
                let clause = format!("ElementName LIKE {}", like_pattern(pattern)?);
                condition = if condition.is_empty() {
                    clause
                } else {
                    format!("{condition} AND {clause}")
                };
            }
            let condition = (!condition.is_empty()).then_some(condition);
            let names: &[&str] = if request.kind == ListKind::Machine {
                &MACHINE_LIST_PROPERTIES
            } else {
                &[
                    "CreationClassName",
                    "Name",
                    "ElementName",
                    "EnabledState",
                    "HealthState",
                ]
            };
            let found = wmi.read(class, condition.as_deref(), names)?;
            Ok(found
                .into_iter()
                .map(|mut object| {
                    if request.kind == ListKind::Machine {
                        let state =
                            VmState::from_code(number_of(&object, "EnabledState").unwrap_or(0));
                        object
                            .properties
                            .insert("State".to_owned(), Value::Text(state.word().to_owned()));
                    }
                    keep(object, properties)
                })
                .collect())
        }
        kind => {
            let identity = request.name.as_deref().ok_or_else(|| {
                Error::new(
                    ErrorCode::MissingParam,
                    "this kind lists the parts of a machine; name the machine",
                )
            })?;
            let machine = find_machine(wmi, identity)?;
            let found = match kind {
                ListKind::Checkpoint => {
                    wmi.associated(&machine.path, SNAPSHOT_OF_SYSTEM, SYSTEM_SETTINGS)?
                }
                other => {
                    let class = match other {
                        ListKind::Memory => MEMORY_SETTINGS,
                        ListKind::Processor => PROCESSOR_SETTINGS,
                        ListKind::Disk => DISK_SETTINGS,
                        _ => ADAPTER_SETTINGS,
                    };
                    let settings = first_associated(
                        wmi,
                        &machine.path,
                        SETTINGS_DEFINE_STATE,
                        SYSTEM_SETTINGS,
                        "settings",
                    )?;
                    wmi.associated(&settings.path, SETTINGS_COMPONENT, class)?
                }
            };
            Ok(found
                .into_iter()
                .map(|object| keep(object, properties))
                .collect())
        }
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
