// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::iis::stage
// Responsibility:   The stages of the IIS commands: the static check, the preview and the execution.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stages of the IIS commands: the static check, the preview and the
//! execution.
//!
//! `iis.list` is a read stage. The changing commands plan on [`Sys`] and hand
//! the plan to the machinery of the administration commands, which preserves
//! the file in the log, runs `appcmd.exe` and reports the states.

use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::kinds::Implementation;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, ExternalProgram,
    InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
    StaticInfo,
};

use super::request::{self, CHANGING, LIST, Request};
use crate::admin::stage::{apply_plan, effect_plan};
use crate::admin::sys::CtxSys;

/// The stages of all IIS commands, in catalog order.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    let mut all: Vec<Arc<dyn StageImpl>> = vec![Arc::new(IisList)];
    all.extend(
        CHANGING
            .iter()
            .map(|command| Arc::new(IisChange { command }) as Arc<dyn StageImpl>),
    );
    all
}

/// Returns the static information of the command line tool.
fn appcmd_info() -> StaticInfo {
    let mut info = StaticInfo::default();
    info.programs.push(ExternalProgram {
        program: "appcmd".to_owned(),
        implementation: Implementation::SystemProgram,
    });
    info
}

/// `iis.list`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct IisList;

impl StageImpl for IisList {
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
        match request::request(args)? {
            Request::List { state: true, .. } => Ok(appcmd_info()),
            _ => Ok(StaticInfo::default()),
        }
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for IisList {
    /// Runs the command and returns the records.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let Request::List {
            kind,
            name,
            site,
            state,
            config,
        } = request::request(args)?
        else {
            return Err(Error::new(
                ErrorCode::StageFailed,
                "`iis.list` was given the arguments of another command",
            ));
        };
        let system = CtxSys::new(ctx);
        let records = request::list(
            &system,
            kind,
            name.as_deref(),
            site.as_deref(),
            state,
            config.as_deref(),
        )?;
        let max = ctx.limits().max_records;
        if u64::try_from(records.len()).is_ok_and(|count| count > max) {
            return Err(Error::new(
                ErrorCode::Limit,
                format!("the list has more than {max} objects; name a pattern"),
            ));
        }
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// A changing command: `iis.site`, `iis.pool`, `iis.binding`, `iis.app` and
/// `iis.state`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct IisChange {
    command: &'static str,
}

impl StageImpl for IisChange {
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
        match request::request(args)? {
            Request::State { .. } => Ok(appcmd_info()),
            _ => Ok(StaticInfo::default()),
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for IisChange {
    /// Plans the effect of the command.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let system = CtxSys::new(ctx);
        let planned = request::plan(&system, &request::request(args)?)?;
        Ok(effect_plan(self.command, &planned))
    }

    /// Applies the planned effect of the command.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let planned = plan
            .take_state::<crate::admin::Plan>()
            .ok_or_else(|| Error::new(ErrorCode::StageFailed, "the IIS command has no plan"))?;
        let system = CtxSys::new(ctx);
        apply_plan(self.command, &system, planned, tx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: lists the six commands in catalog order.
    #[test]
    fn lists_the_six_commands_in_catalog_order() {
        let names: Vec<String> = stages()
            .iter()
            .map(|stage| stage.descriptor().command)
            .collect();
        assert_eq!(
            names,
            [
                "iis.list",
                "iis.site",
                "iis.pool",
                "iis.binding",
                "iis.app",
                "iis.state"
            ]
        );
    }

    /// Covers the case: only the list reads and the others change.
    #[test]
    fn only_the_list_reads_and_the_others_change() {
        for stage in stages() {
            let reads = stage.as_read().is_some();
            assert_eq!(reads, stage.descriptor().command == LIST);
            assert_eq!(stage.as_effect().is_some(), !reads);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
