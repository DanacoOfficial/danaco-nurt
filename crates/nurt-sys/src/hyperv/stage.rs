// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::hyperv::stage
// Responsibility:   The stages of the Hyper-V commands: the static check, the preview and the execution.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stages of the Hyper-V commands: the static check, the preview and the
//! execution.
//!
//! `vm.list` is a read stage; `vm.power`, `vm.checkpoint`, `vm.create`,
//! `vm.modify` and `vm.remove` are effect stages whose plan reads the
//! provider and whose execution calls its methods. The commands exist on
//! every system, so that a program is checked everywhere; the catalog limits
//! them to Windows, and on another system the execution ends with
//! `E_OS_ONLY`.

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, Value};

use super::plan::{
    self, CheckpointAction, CheckpointRequest, CreateDiskRequest, CreateMachineRequest, ListKind,
    ListRequest, MAX_PROCESSORS, ModifyRequest, Plan, PowerAction, PowerRequest, Wmi,
};
use crate::admin::effects::{effect_record, marker, state_change, unchanged};

/// Name of the command that lists.
pub(crate) const LIST: &str = "vm.list";
/// Name of the command that changes the power state.
pub(crate) const POWER: &str = "vm.power";
/// Name of the command that changes checkpoints.
pub(crate) const CHECKPOINT: &str = "vm.checkpoint";
/// Name of the command that creates.
pub(crate) const CREATE: &str = "vm.create";
/// Name of the command that changes a machine.
pub(crate) const MODIFY: &str = "vm.modify";
/// Name of the command that removes a machine.
pub(crate) const REMOVE: &str = "vm.remove";

/// The commands that change the system, in catalog order.
pub(crate) const CHANGING: [&str; 5] = [POWER, CHECKPOINT, CREATE, MODIFY, REMOVE];

/// Mebibytes in a gibibyte.
const MIB: u64 = 1_048_576;

/// How long `vm.power` waits for the new state when the call gives no time.
const DEFAULT_WAIT: Duration = Duration::from_secs(120);

/// The stages of all Hyper-V commands, in catalog order.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    let mut all: Vec<Arc<dyn StageImpl>> = vec![Arc::new(VmList)];
    all.extend(
        CHANGING
            .iter()
            .map(|command| Arc::new(VmChange { command }) as Arc<dyn StageImpl>),
    );
    all
}

/// Builds the error of an invalid argument.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// A text, an enumeration word or a path parameter.
fn text_arg(args: &BoundArgs, name: &str) -> Result<Option<String>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text) | Value::Enum(text) | Value::Path(text)) => Ok(Some(text.clone())),
        Some(_) => args.text(name).map(|_| None),
    }
}

/// Returns the text of the required argument.
fn required(args: &BoundArgs, name: &str) -> Result<String> {
    args.require(name)?;
    text_arg(args, name)?.ok_or_else(|| {
        Error::new(
            ErrorCode::MissingParam,
            format!("`{}` needs a value for `{name}`", args.command()),
        )
    })
}

/// Returns the number argument, if it is given.
fn number_arg(args: &BoundArgs, name: &str) -> Result<Option<u64>> {
    args.int(name)?
        .map(|value| u64::try_from(value).map_err(|_| invalid(format!("`{name}` is not negative"))))
        .transpose()
}

/// A size parameter in whole mebibytes.
fn mebibytes(args: &BoundArgs, name: &str) -> Result<Option<u64>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Size(size)) => {
            let bytes = size.bytes();
            if bytes % MIB != 0 {
                return Err(invalid(format!(
                    "`{name}` is a whole number of mebibytes, such as 2gib or 512mib"
                )));
            }
            Ok(Some(bytes / MIB))
        }
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{}` expects size for `{name}`, not {}",
                args.command(),
                other.type_name()
            ),
        )),
    }
}

/// Returns the duration to wait.
fn wait_arg(args: &BoundArgs) -> Result<Duration> {
    match args.value("wait") {
        None | Some(Value::Null) => Ok(DEFAULT_WAIT),
        Some(Value::Duration(duration)) => u64::try_from(duration.as_millis())
            .map(Duration::from_millis)
            .map_err(|_| invalid("`wait` is not negative")),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{}` expects duration for `wait`, not {}",
                args.command(),
                other.type_name()
            ),
        )),
    }
}

/// Builds the list request from the arguments.
fn list_request(args: &BoundArgs) -> Result<ListRequest> {
    let kind = match text_arg(args, "kind")? {
        Some(word) => ListKind::parse(&word).ok_or_else(|| {
            invalid(format!("`{word}` is not a kind to list")).with_found(word.clone())
        })?,
        None => ListKind::Machine,
    };
    let properties = match args.value("properties") {
        None | Some(Value::Null) => None,
        Some(Value::List(items)) => Some(
            items
                .iter()
                .map(|item| match item {
                    Value::Text(text) => Ok(text.clone()),
                    other => Err(Error::new(
                        ErrorCode::Type,
                        format!(
                            "`vm.list` expects text items in `properties`, not {}",
                            other.type_name()
                        ),
                    )),
                })
                .collect::<Result<Vec<_>>>()?,
        ),
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`vm.list` expects list<text> for `properties`, not {}",
                    other.type_name()
                ),
            ));
        }
    };
    Ok(ListRequest {
        kind,
        name: text_arg(args, "name")?,
        properties,
    })
}

/// Builds the power request from the arguments.
fn power_request(args: &BoundArgs) -> Result<PowerRequest> {
    let word = required(args, "action")?;
    let action = PowerAction::parse(&word).ok_or_else(|| {
        invalid(format!("`{word}` is not a power action")).with_found(word.clone())
    })?;
    Ok(PowerRequest {
        name: required(args, "name")?,
        action,
        force: args.bool("force")?.unwrap_or(false),
        wait: wait_arg(args)?,
    })
}

/// Builds the checkpoint request from the arguments.
fn checkpoint_request(args: &BoundArgs) -> Result<CheckpointRequest> {
    let action = match text_arg(args, "action")? {
        Some(word) => CheckpointAction::parse(&word).ok_or_else(|| {
            invalid(format!("`{word}` is not a checkpoint action")).with_found(word.clone())
        })?,
        None => CheckpointAction::Create,
    };
    Ok(CheckpointRequest {
        name: required(args, "name")?,
        action,
        checkpoint: text_arg(args, "checkpoint")?,
    })
}

/// What `vm.create` creates, from its parameters.
#[derive(Debug)]
enum Creation {
    Machine(CreateMachineRequest),
    Disk(CreateDiskRequest),
}

/// Builds the creation request from the arguments.
fn creation(args: &BoundArgs) -> Result<Creation> {
    args.require("kind")?;
    match text_arg(args, "kind")?.as_deref() {
        Some("machine") => {
            let generation = number_arg(args, "generation")?.unwrap_or(2);
            Ok(Creation::Machine(CreateMachineRequest {
                name: required(args, "name")?,
                generation: u8::try_from(generation)
                    .map_err(|_| invalid("`generation` is 1 or 2"))?,
                memory_mb: mebibytes(args, "memory")?.unwrap_or(1_024),
                processors: number_arg(args, "processors")?.unwrap_or(1),
            }))
        }
        Some("disk") => {
            let size = match args.value("size") {
                Some(Value::Size(size)) => size.bytes(),
                _ => {
                    return Err(Error::new(
                        ErrorCode::MissingParam,
                        "`vm.create` of a disk needs `size`, such as 40gib",
                    ));
                }
            };
            Ok(Creation::Disk(CreateDiskRequest {
                path: required(args, "path")?.replace('/', "\\"),
                size,
                dynamic: args.bool("dynamic")?.unwrap_or(true),
            }))
        }
        Some(other) => Err(invalid(format!("`{other}` is not a kind to create")).with_found(other)),
        None => Err(Error::new(
            ErrorCode::MissingParam,
            "`vm.create` needs `kind`: machine or disk",
        )),
    }
}

/// Builds the modification request from the arguments.
fn modify_request(args: &BoundArgs) -> Result<ModifyRequest> {
    let request = ModifyRequest {
        name: required(args, "name")?,
        new_name: text_arg(args, "new_name")?,
        memory_mb: mebibytes(args, "memory")?,
        processors: number_arg(args, "processors")?,
    };
    if request
        .processors
        .is_some_and(|count| count == 0 || count > MAX_PROCESSORS)
    {
        return Err(invalid(format!(
            "`processors` is a number from 1 to {MAX_PROCESSORS}"
        )));
    }
    Ok(request)
}

/// Plans a changing command on the provider.
///
/// # Errors
///
/// The error of the planning of the command.
pub(crate) fn plan_command(command: &str, wmi: &mut dyn Wmi, args: &BoundArgs) -> Result<Plan> {
    match command {
        POWER => plan::plan_power(wmi, &power_request(args)?),
        CHECKPOINT => plan::plan_checkpoint(wmi, &checkpoint_request(args)?),
        CREATE => match creation(args)? {
            Creation::Machine(request) => plan::plan_create_machine(wmi, &request),
            Creation::Disk(request) => plan::plan_create_disk(&request),
        },
        MODIFY => plan::plan_modify(wmi, &modify_request(args)?),
        REMOVE => plan::plan_remove(wmi, &required(args, "name")?),
        other => Err(Error::new(
            ErrorCode::StageFailed,
            format!("`{other}` is not a command that changes Hyper-V"),
        )),
    }
}

/// The static check of a changing command.
fn check_command(command: &str, args: &BoundArgs) -> Result<()> {
    match command {
        POWER => power_request(args).map(drop),
        CHECKPOINT => checkpoint_request(args).map(drop),
        CREATE => creation(args).map(drop),
        MODIFY => modify_request(args).map(drop),
        REMOVE => required(args, "name").map(drop),
        _ => Ok(()),
    }
}

/// `E_OS_ONLY` for a run outside Windows.
#[cfg(not(windows))]
fn os_only() -> Error {
    Error::new(
        ErrorCode::OsOnly,
        "the Hyper-V commands are available only on Windows; use `remote.run` or `remote.exec` to reach a Windows host",
    )
    .with_detail("os", serde_json::json!(["windows"]))
}

/// The provider of the host of this program.
#[cfg(windows)]
fn open(ctx: &ExecCtx) -> Result<Box<dyn Wmi + '_>> {
    Ok(Box::new(super::backend::WindowsWmi::new(ctx)))
}

/// The provider of the host of this program.
#[cfg(not(windows))]
fn open(_ctx: &ExecCtx) -> Result<Box<dyn Wmi + '_>> {
    Err(os_only())
}

/// `vm.list`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct VmList;

impl StageImpl for VmList {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: LIST.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        list_request(args)?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for VmList {
    /// Runs the command and returns the objects.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let request = list_request(args)?;
        let mut wmi = open(ctx)?;
        let objects = plan::list(&mut *wmi, &request)?;
        let max = ctx.limits().max_records;
        if u64::try_from(objects.len()).is_ok_and(|count| count > max) {
            return Err(Error::new(
                ErrorCode::Limit,
                format!("the list has more than {max} objects; name a machine or a pattern"),
            ));
        }
        let records: Vec<Record> = objects.into_iter().map(Record::from).collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// A changing command: `vm.power`, `vm.checkpoint`, `vm.create`,
/// `vm.modify` and `vm.remove`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct VmChange {
    command: &'static str,
}

/// What the plan hands to the execution.
struct Prepared {
    plan: Plan,
}

/// Builds the entry of the reason of an irreversible effect.
fn reason_entry(reason: &str) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.detail = Some(reason.to_owned());
    entry
}

/// Builds the effect plan of the prepared change.
fn effect_plan(command: &str, prepared: Prepared) -> EffectPlan {
    let mut effect = EffectPlan::new();
    if let Some(reason) = &prepared.plan.unchanged {
        let target = prepared
            .plan
            .states
            .first()
            .map_or(command, |state| state.target.as_str());
        effect.notable.push(unchanged(target, reason));
        return effect.with_state(prepared);
    }
    let plan = &prepared.plan;
    effect.bulk = plan.states.len() > 1;
    for state in &plan.states {
        effect.changes.push(state_change(
            &state.target,
            state.before.as_deref(),
            state.after.as_deref(),
        ));
        effect.preview.push(effect_record(
            command,
            &state.target,
            EffectStatus::Planned,
            state.before.as_deref(),
            state.after.as_deref(),
        ));
    }
    for line in &plan.notes {
        let preview = Effect {
            status: EffectStatus::Planned,
            kind: command.to_owned(),
            action: Some(line.clone()),
            ..Effect::default()
        };
        effect.preview.push(Record::from(preview));
    }
    let target = plan
        .states
        .first()
        .map_or(command, |state| state.target.as_str());
    effect.irreversible.push(marker(command, target));
    if let Some(reason) = &plan.irreversible {
        effect.irreversible.push(reason_entry(reason));
    }
    effect.with_state(prepared)
}

impl StageImpl for VmChange {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        check_command(self.command, args)?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for VmChange {
    /// Plans the effect of the command.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let mut wmi = open(ctx)?;
        let planned = plan_command(self.command, &mut *wmi, args)?;
        Ok(effect_plan(self.command, Prepared { plan: planned }))
    }

    /// Applies the planned effect of the command.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let prepared = plan
            .take_state::<Prepared>()
            .ok_or_else(|| Error::new(ErrorCode::StageFailed, "the Hyper-V command has no plan"))?;
        let mut outcome = EffectOutcome::new(StageOutput::none());
        let Some(action) = &prepared.plan.action else {
            return Ok(outcome);
        };
        let target = prepared
            .plan
            .states
            .first()
            .map_or(self.command, |state| state.target.as_str());
        let entry = marker(self.command, target);
        tx.mark_irreversible(entry.clone());
        outcome.irreversible.push(entry);
        if let Some(reason) = &prepared.plan.irreversible {
            let entry = reason_entry(reason);
            tx.mark_irreversible(entry.clone());
            outcome.irreversible.push(entry);
        }
        ctx.checkpoint()?;
        let mut wmi = open(ctx).map_err(|error| error.with_effect_applied(false))?;
        let applied = plan::execute(&mut *wmi, action)?;
        let states = if applied.is_empty() {
            prepared.plan.states.clone()
        } else {
            applied
        };
        let mut records: Vec<Record> = Vec::new();
        for state in &states {
            outcome.changes.push(state_change(
                &state.target,
                state.before.as_deref(),
                state.after.as_deref(),
            ));
            records.push(effect_record(
                self.command,
                &state.target,
                EffectStatus::Ok,
                state.before.as_deref(),
                state.after.as_deref(),
            ));
        }
        outcome.output = StageOutput::records(RecordStream::from_records(records));
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_contracts::stage::ArgValue;
    use nurt_contracts::value::Size;

    /// Builds the arguments of the command for the tests.
    fn args(command: &str, values: &[(&str, Value)]) -> BoundArgs {
        values
            .iter()
            .fold(BoundArgs::new(command), |args, (name, value)| {
                args.with(*name, ArgValue::Value(value.clone()), false)
            })
    }

    /// Builds a text value for the tests.
    fn word(text: &str) -> Value {
        Value::Text(text.to_owned())
    }

    /// Covers the case: power reads the action the force and the wait.
    #[test]
    fn power_reads_the_action_the_force_and_the_wait() {
        let given = args(
            POWER,
            &[
                ("name", word("web01")),
                ("action", word("stop")),
                ("force", Value::Bool(true)),
                (
                    "wait",
                    Value::Duration(nurt_contracts::value::Duration::from_millis(30_000)),
                ),
            ],
        );
        let request = power_request(&given).unwrap();
        assert_eq!(request.action, PowerAction::Stop);
        assert!(request.force);
        assert_eq!(request.wait, Duration::from_secs(30));
        let bad = args(POWER, &[("name", word("a")), ("action", word("dance"))]);
        assert_eq!(
            power_request(&bad).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: create reads a machine and a disk.
    #[test]
    fn create_reads_a_machine_and_a_disk() {
        let machine = args(
            CREATE,
            &[
                ("kind", word("machine")),
                ("name", word("web02")),
                ("memory", Value::Size(Size::from_bytes(2 * 1_073_741_824))),
                ("processors", Value::Int(4)),
                ("generation", Value::Int(1)),
            ],
        );
        let Creation::Machine(request) = creation(&machine).unwrap() else {
            unreachable!("a machine was asked for");
        };
        assert_eq!(request.memory_mb, 2_048);
        assert_eq!(request.generation, 1);
        let disk = args(
            CREATE,
            &[
                ("kind", word("disk")),
                ("path", word("D:\\vm\\a.vhdx")),
                ("size", Value::Size(Size::from_bytes(1_073_741_824))),
            ],
        );
        let Creation::Disk(request) = creation(&disk).unwrap() else {
            unreachable!("a disk was asked for");
        };
        assert!(request.dynamic);
        assert_eq!(request.size, 1_073_741_824);
        let no_size = args(
            CREATE,
            &[("kind", word("disk")), ("path", word("D:\\a.vhdx"))],
        );
        assert_eq!(
            creation(&no_size).unwrap_err().code(),
            ErrorCode::MissingParam
        );
    }

    /// Covers the case: memory is a whole number of mebibytes.
    #[test]
    fn memory_is_a_whole_number_of_mebibytes() {
        let odd = args(
            MODIFY,
            &[
                ("name", word("a")),
                ("memory", Value::Size(Size::from_bytes(1_000_000))),
            ],
        );
        assert_eq!(
            modify_request(&odd).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
        let zero = args(
            MODIFY,
            &[("name", word("a")), ("processors", Value::Int(0))],
        );
        assert!(modify_request(&zero).is_err());
    }

    /// Covers the case: list defaults to machines and checks the kind.
    #[test]
    fn list_defaults_to_machines_and_checks_the_kind() {
        let request = list_request(&args(LIST, &[])).unwrap();
        assert_eq!(request.kind, ListKind::Machine);
        let bad = args(LIST, &[("kind", word("rack"))]);
        assert!(list_request(&bad).is_err());
    }

    /// Covers the case: the static check of every command reads its arguments.
    #[test]
    fn the_static_check_of_every_command_reads_its_arguments() {
        assert!(check_command(REMOVE, &args(REMOVE, &[])).is_err());
        assert!(check_command(REMOVE, &args(REMOVE, &[("name", word("a"))])).is_ok());
        assert!(check_command(CHECKPOINT, &args(CHECKPOINT, &[("name", word("a"))])).is_ok());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
