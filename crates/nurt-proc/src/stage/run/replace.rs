// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::replace
// Responsibility:   The `exec` command: replacement of the console process by a program.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `exec` command: replacement of the console process by a program.
//!
//! The plan step resolves the program and checks the limits as `run` does and
//! shows the program, its arguments, the working directory and the names of
//! the variables set. The apply step hands the replacement to the process that
//! hosts the engine (the module `replace` of this crate); the replacement happens after the
//! program ended, its log entry was committed and its report was written.
//! The stage also ends the program, as `exit 0` does, so no statement written
//! after `exec` runs; the cleanups of `on_exit` still do.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::params::{command, read_replacement};
use super::{env_defaults, session_changes};
use crate::replace::{Replacement, replacement_allowed, submit};
use crate::spawn::{self, ChildEnv, InheritEnv};

/// Name of the command.
const EXEC: &str = "exec";

/// Stages of the command `exec`.
pub(super) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(ExecStage)]
}

/// The `exec` command.
pub(super) struct ExecStage;

impl StageImpl for ExecStage {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: EXEC.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the stage, which has none.
    fn check(&self, _args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for ExecStage {
    /// Plans the replacement of the process for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        if !replacement_allowed() {
            return Err(Error::new(
                ErrorCode::Unsupported,
                "`exec` replaces the console process by a program; this process answers other requests (`serve`, `mcp` or the C interface) or runs the line of a login shell that is not given with `-c` and cannot be replaced; use `run`, which starts the program and returns its result",
            )
            .with_problem("process_not_replaceable")
            .with_fix("run"));
        }
        let settings = read_replacement(args, ctx)?;
        spawn::check_cwd(&settings.cwd)?;
        let words = command(args, None, ctx)?;
        super::bash_check::refuse_bash(&words, ctx.config().run.allow_bash)?;
        let env = ChildEnv::build(
            settings.platform,
            ctx.host().env_vars(),
            settings.inherit,
            env_defaults(ctx),
            &session_changes(
                ctx,
                settings.platform,
                matches!(settings.inherit, InheritEnv::All),
                &settings.env,
            )?,
        )?;
        let launch = spawn::prepare_launch(&words, &settings.cwd, &env)?;
        let mut plan = EffectPlan::new();
        plan.preview = vec![preview(&launch.argv(), &settings.cwd, &settings.env)];
        plan.irreversible = vec![marker(&launch.program)];
        let replacement = Replacement::new(
            launch.executable.clone(),
            launch.args.clone(),
            launch.command_line.clone(),
            settings.cwd.clone(),
            env.into_vars(),
            settings.limits,
        );
        Ok(plan.with_state(replacement))
    }

    /// Applies the planned replacement of the process.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let replacement = plan.take_state::<Replacement>().ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                "the plan of `exec` holds no program; plan the stage again",
            )
        })?;
        let program = replacement.program().to_path_buf();
        submit(replacement)?;
        ctx.end_program();
        let entry = marker(&program);
        tx.mark_irreversible(entry.clone());
        let effect = Effect {
            status: EffectStatus::Ok,
            kind: EXEC.to_owned(),
            targets: Some(1),
            irreversible: Some(vec![entry.clone()]),
            target: Some(format!("process:{}", std::process::id())),
            action: Some("replace".to_owned()),
            after: Some(Value::Text(program.to_string_lossy().into_owned())),
            ..Effect::default()
        };
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(vec![
                Record::from(effect),
            ])));
        outcome.irreversible = vec![entry];
        Ok(outcome)
    }
}

/// Marker of the replacement, which cannot be undone.
fn marker(program: &Path) -> IrreversibleEntry {
    IrreversibleEntry {
        detail: Some(format!("process replaced by {}", program.display())),
        ..IrreversibleEntry::new(Irreversible::ProcessStateChanged)
    }
}

/// Preview of the replacement: the command as the program receives it, the
/// working directory and the names of the variables the call sets.
fn preview(argv: &[String], cwd: &Path, env: &[nurt_contracts::services::EnvVar]) -> Record {
    let texts = |items: Vec<String>| Value::List(items.into_iter().map(Value::Text).collect());
    Record::new(RecordKind::Map)
        .with("command", texts(argv.to_vec()))
        .with("cwd", Value::Text(cwd.to_string_lossy().into_owned()))
        .with(
            "env_keys",
            texts(env.iter().map(|var| var.name.clone()).collect()),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the marker names the program.
    #[test]
    fn the_marker_names_the_program() {
        let entry = marker(Path::new("/usr/bin/env"));
        assert_eq!(
            entry.detail.as_deref(),
            Some("process replaced by /usr/bin/env")
        );
        assert_eq!(entry.reason, Irreversible::ProcessStateChanged);
    }

    /// Covers the case: the preview shows the command the directory and the variable names.
    #[test]
    fn the_preview_shows_the_command_the_directory_and_the_variable_names() {
        let env = [nurt_contracts::services::EnvVar {
            name: "LANG".to_owned(),
            value: Some("C".to_owned()),
        }];
        let record = preview(&["env".to_owned(), "-0".to_owned()], Path::new("/w"), &env);
        assert_eq!(record.get("cwd"), Some(&Value::Text("/w".to_owned())));
        assert_eq!(
            record.get("env_keys"),
            Some(&Value::List(vec![Value::Text("LANG".to_owned())]))
        );
        assert!(record.get("command").is_some());
    }

    /// Covers the case: the descriptor is a source without input.
    #[test]
    fn the_descriptor_is_a_source_without_input() {
        let descriptor = ExecStage.descriptor();
        assert_eq!(descriptor.command, "exec");
        assert!(descriptor.source);
        assert_eq!(descriptor.input, InputKinds::None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
