// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::defender::stage
// Responsibility:   The stages of the Microsoft Defender commands.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stages of the Defender commands: the static check, the preview and
//! the execution. `defender.status` reads; `defender.scan`,
//! `defender.update` and `defender.exclusion` are effect stages. The
//! commands exist on every system, so that a program is checked everywhere;
//! on a system other than Windows the execution ends with `E_OS_ONLY`.

use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::journal::MutationTx;
use nurt_contracts::record::EffectStatus;
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, Value};

use super::plan::{self, ExclusionKind, ExclusionRequest, Plan, Provider, ScanKind, StatusKind};
use crate::admin::effects::{effect_record, marker, state_change, unchanged};

/// Name of the command that reads.
pub(crate) const STATUS: &str = "defender.status";
/// Name of the command that scans.
pub(crate) const SCAN: &str = "defender.scan";
/// Name of the command that updates the signatures.
pub(crate) const UPDATE: &str = "defender.update";
/// Name of the command that changes the exclusions.
pub(crate) const EXCLUSION: &str = "defender.exclusion";

/// The commands that change the system, in catalog order.
pub(crate) const CHANGING: [&str; 3] = [SCAN, UPDATE, EXCLUSION];

/// The stages of all Defender commands, in catalog order.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    let mut all: Vec<Arc<dyn StageImpl>> = vec![Arc::new(DefenderStatus)];
    all.extend(
        CHANGING
            .iter()
            .map(|command| Arc::new(DefenderChange { command }) as Arc<dyn StageImpl>),
    );
    all
}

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

fn status_request(args: &BoundArgs) -> Result<(StatusKind, Option<Vec<String>>)> {
    let kind = match text_arg(args, "kind")? {
        Some(word) => StatusKind::parse(&word).ok_or_else(|| {
            invalid(format!("`{word}` is not a kind to read")).with_found(word.clone())
        })?,
        None => StatusKind::Status,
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
                            "`defender.status` expects text items in `properties`, not {}",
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
                    "`defender.status` expects list<text> for `properties`, not {}",
                    other.type_name()
                ),
            ));
        }
    };
    Ok((kind, properties))
}

fn scan_request(args: &BoundArgs) -> Result<(ScanKind, Option<String>)> {
    let kind = match text_arg(args, "kind")? {
        Some(word) => ScanKind::parse(&word).ok_or_else(|| {
            invalid(format!("`{word}` is not a kind of scan")).with_found(word.clone())
        })?,
        None => ScanKind::Quick,
    };
    let path = text_arg(args, "path")?.map(|path| path.replace('/', "\\"));
    Ok((kind, path))
}

fn update_source(args: &BoundArgs) -> Result<Option<i64>> {
    Ok(match text_arg(args, "source")?.as_deref() {
        None => None,
        Some("server") => Some(1),
        Some("microsoft_update") => Some(2),
        Some("mmpc") => Some(3),
        Some("share") => Some(4),
        Some(other) => {
            return Err(
                invalid(format!("`{other}` is not a source of signatures")).with_found(other)
            );
        }
    })
}

fn exclusion_request(args: &BoundArgs) -> Result<ExclusionRequest> {
    args.require("value")?;
    let value = text_arg(args, "value")?.ok_or_else(|| {
        Error::new(
            ErrorCode::MissingParam,
            "`defender.exclusion` needs a value for `value`",
        )
    })?;
    let kind = match text_arg(args, "kind")? {
        Some(word) => ExclusionKind::parse(&word).ok_or_else(|| {
            invalid(format!("`{word}` is not a kind of exclusion")).with_found(word.clone())
        })?,
        None => ExclusionKind::Path,
    };
    let add = match text_arg(args, "action")?.as_deref() {
        None | Some("add") => true,
        Some("remove") => false,
        Some(other) => {
            return Err(invalid(format!("`{other}` is not add or remove")).with_found(other));
        }
    };
    let value = if kind == ExclusionKind::Path {
        value.replace('/', "\\")
    } else {
        value
    };
    Ok(ExclusionRequest { kind, value, add })
}

/// Plans a changing command on the provider.
///
/// # Errors
///
/// The error of the planning of the command.
pub(crate) fn plan_command(
    command: &str,
    provider: &mut dyn Provider,
    args: &BoundArgs,
) -> Result<Plan> {
    match command {
        SCAN => {
            let (kind, path) = scan_request(args)?;
            plan::plan_scan(kind, path)
        }
        UPDATE => plan::plan_update(provider, update_source(args)?),
        EXCLUSION => plan::plan_exclusion(provider, &exclusion_request(args)?),
        other => Err(Error::new(
            ErrorCode::StageFailed,
            format!("`{other}` is not a command that changes Microsoft Defender"),
        )),
    }
}

/// The static check of a changing command.
fn check_command(command: &str, args: &BoundArgs) -> Result<()> {
    match command {
        SCAN => {
            let (kind, path) = scan_request(args)?;
            plan::plan_scan(kind, path).map(drop)
        }
        UPDATE => update_source(args).map(drop),
        EXCLUSION => exclusion_request(args).map(drop),
        _ => Ok(()),
    }
}

/// `E_OS_ONLY` for a run outside Windows.
#[cfg(not(windows))]
fn os_only() -> Error {
    Error::new(
        ErrorCode::OsOnly,
        "the Microsoft Defender commands are available only on Windows; use `remote.run` or `remote.exec` to reach a Windows host",
    )
    .with_detail("os", serde_json::json!(["windows"]))
}

/// The provider of the host of this program.
#[cfg(windows)]
fn open(ctx: &ExecCtx) -> Result<Box<dyn Provider + '_>> {
    Ok(Box::new(super::backend::WindowsDefender::new(ctx)))
}

/// The provider of the host of this program.
#[cfg(not(windows))]
fn open(_ctx: &ExecCtx) -> Result<Box<dyn Provider + '_>> {
    Err(os_only())
}

/// `defender.status`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DefenderStatus;

impl StageImpl for DefenderStatus {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: STATUS.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        status_request(args)?;
        Ok(StaticInfo::default())
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for DefenderStatus {
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let (kind, properties) = status_request(args)?;
        let mut provider = open(ctx)?;
        let objects = plan::status(&mut *provider, kind, properties.as_deref())?;
        let max = ctx.limits().max_records;
        if u64::try_from(objects.len()).is_ok_and(|count| count > max) {
            return Err(Error::new(
                ErrorCode::Limit,
                format!("the list has more than {max} objects"),
            ));
        }
        let records: Vec<Record> = objects.into_iter().map(Record::from).collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// A changing command: `defender.scan`, `defender.update` and
/// `defender.exclusion`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DefenderChange {
    command: &'static str,
}

fn reason_entry(reason: &str) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.detail = Some(reason.to_owned());
    entry
}

fn effect_plan(command: &str, planned: Plan) -> EffectPlan {
    let mut effect = EffectPlan::new();
    if let Some(reason) = &planned.unchanged {
        effect.notable.push(unchanged(&planned.target, reason));
        return effect.with_state(planned);
    }
    effect.changes.push(state_change(
        &planned.target,
        planned.before.as_deref(),
        planned.after.as_deref(),
    ));
    effect.preview.push(effect_record(
        command,
        &planned.target,
        EffectStatus::Planned,
        planned.before.as_deref(),
        planned.after.as_deref(),
    ));
    effect.irreversible.push(marker(command, &planned.target));
    if let Some(reason) = &planned.irreversible {
        effect.irreversible.push(reason_entry(reason));
    }
    effect.with_state(planned)
}

impl StageImpl for DefenderChange {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        check_command(self.command, args)?;
        Ok(StaticInfo::default())
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for DefenderChange {
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let mut provider = open(ctx)?;
        let planned = plan_command(self.command, &mut *provider, args)?;
        Ok(effect_plan(self.command, planned))
    }

    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let planned = plan.take_state::<Plan>().ok_or_else(|| {
            Error::new(ErrorCode::StageFailed, "the Defender command has no plan")
        })?;
        let mut outcome = EffectOutcome::new(StageOutput::none());
        let Some(action) = &planned.action else {
            return Ok(outcome);
        };
        let entry = marker(self.command, &planned.target);
        tx.mark_irreversible(entry.clone());
        outcome.irreversible.push(entry);
        if let Some(reason) = &planned.irreversible {
            let entry = reason_entry(reason);
            tx.mark_irreversible(entry.clone());
            outcome.irreversible.push(entry);
        }
        ctx.checkpoint()?;
        let mut provider = open(ctx).map_err(|error| error.with_effect_applied(false))?;
        plan::execute(&mut *provider, action)?;
        outcome.changes.push(state_change(
            &planned.target,
            planned.before.as_deref(),
            planned.after.as_deref(),
        ));
        let record = effect_record(
            self.command,
            &planned.target,
            EffectStatus::Ok,
            planned.before.as_deref(),
            planned.after.as_deref(),
        );
        outcome.output = StageOutput::records(RecordStream::from_records(vec![record]));
        Ok(outcome)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;
    use nurt_contracts::stage::ArgValue;

    fn args(command: &str, values: &[(&str, Value)]) -> BoundArgs {
        values
            .iter()
            .fold(BoundArgs::new(command), |args, (name, value)| {
                args.with(*name, ArgValue::Value(value.clone()), false)
            })
    }

    fn word(text: &str) -> Value {
        Value::Text(text.to_owned())
    }

    #[test]
    fn an_exclusion_reads_the_kind_the_action_and_the_value() {
        let given = args(
            EXCLUSION,
            &[
                ("value", word("C:/build")),
                ("kind", word("path")),
                ("action", word("remove")),
            ],
        );
        let request = exclusion_request(&given).unwrap();
        assert_eq!(request.value, "C:\\build");
        assert!(!request.add);
    }

    #[test]
    fn a_scan_is_quick_by_default_and_checks_its_path() {
        let (kind, path) = scan_request(&args(SCAN, &[])).unwrap();
        assert_eq!((kind, path), (ScanKind::Quick, None));
        assert!(check_command(SCAN, &args(SCAN, &[("kind", word("custom"))])).is_err());
    }

    #[test]
    fn the_source_of_an_update_is_a_known_word() {
        assert_eq!(
            update_source(&args(UPDATE, &[("source", word("mmpc"))])).unwrap(),
            Some(3)
        );
        assert!(update_source(&args(UPDATE, &[("source", word("web"))])).is_err());
    }

    #[test]
    fn there_are_four_stages() {
        assert_eq!(stages().len(), 4);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
