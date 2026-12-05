// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::stages
// Responsibility:   The stages of `remote.run` and `remote.exec`: the static check, the preview and the execution.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stages of `remote.run` and `remote.exec`: the static check, the
//! preview and the execution.
//!
//! Both are effect stages. What a program does on the remote host is not known
//! here, so the effect is named irreversible before the run: the remote engine
//! journals its own changes, and they are undone there. With `dry: true` the
//! remote engine runs the program as a preview, which changes nothing, and
//! the effect is not marked.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::journal::MutationTx;
use nurt_contracts::kinds::Implementation;
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, ExternalProgram,
    InputKinds, NetworkTarget, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
    StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::args::{self, Target, Via, WinAuth};
use crate::protocol;
use crate::ssh;
use crate::tls::{TlsHttp, client_config};
use crate::winrm::{Auth, Environment, Outcome, Winrm};

/// Name of the command that runs a program of the language.
pub const RUN: &str = "remote.run";
/// Name of the command that runs a program of the host.
pub const EXEC: &str = "remote.exec";

/// The stages of the remote commands, in catalog order.
#[must_use]
pub fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![
        Arc::new(Remote { command: RUN }),
        Arc::new(Remote { command: EXEC }),
    ]
}

/// A remote command.
#[derive(Debug, Clone, Copy)]
pub struct Remote {
    command: &'static str,
}

fn env_of(ctx: &ExecCtx) -> impl Fn(&str) -> Option<String> + '_ {
    move |name| {
        ctx.host()
            .env_var(name)
            .map(|value| value.to_string_lossy().into_owned())
    }
}

/// What a call asks for.
struct Request {
    target: Target,
    text: String,
    dry: bool,
}

fn request(
    command: &str,
    args: &BoundArgs,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Request> {
    let target = args::target(args, env)?;
    let name = if command == RUN { "program" } else { "command" };
    Ok(Request {
        text: args::payload(args, name)?,
        dry: command == RUN && args.bool("dry")?.unwrap_or(false),
        target,
    })
}

fn static_info(target: &Target) -> StaticInfo {
    let mut info = StaticInfo::default();
    match target.via {
        Via::Ssh => info.programs.push(ExternalProgram {
            program: "ssh".to_owned(),
            implementation: Implementation::SystemProgram,
        }),
        Via::Winrm => info.network.push(NetworkTarget {
            scheme: "https".to_owned(),
            host: target.host.clone(),
            port: Some(target.effective_port()),
            url: None,
        }),
    }
    info
}

impl StageImpl for Remote {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let present = |name: &str| {
            (name == args::ENV_USER || name == args::ENV_PASSWORD).then(|| "check".to_owned())
        };
        let found = request(self.command, args, &present)?;
        Ok(static_info(&found.target))
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

fn marker(target: &Target, command: &str) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.path = Some(target.label());
    entry.detail = Some(format!(
        "`{command}` ran on {}; the remote engine records its own changes in its own log, undo them there",
        target.host
    ));
    entry
}

impl EffectStage for Remote {
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let asked = request(self.command, args, &env_of(ctx))?;
        let mut plan = EffectPlan::new();
        let preview = Effect {
            status: EffectStatus::Planned,
            kind: self.command.to_owned(),
            target: Some(asked.target.label()),
            action: Some(format!("run `{}` on {}", asked.text, asked.target.host)),
            ..Effect::default()
        };
        plan.preview.push(Record::from(preview));
        if !asked.dry {
            plan.irreversible.push(marker(&asked.target, self.command));
        }
        Ok(plan.with_state(asked))
    }

    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let asked = plan
            .take_state::<Request>()
            .ok_or_else(|| Error::new(ErrorCode::StageFailed, "the remote command has no plan"))?;
        let mut outcome = EffectOutcome::new(StageOutput::none());
        if !asked.dry {
            let entry = marker(&asked.target, self.command);
            tx.mark_irreversible(entry.clone());
            outcome.irreversible.push(entry);
        }
        ctx.checkpoint()?;
        let records = if self.command == RUN {
            run_program(ctx, &asked)?
        } else {
            vec![exec_record(&asked.target, &run_command(ctx, &asked)?)]
        };
        outcome.output = StageOutput::records(RecordStream::from_records(records));
        Ok(outcome)
    }
}

fn remote_words(target: &Target) -> Vec<String> {
    vec![
        target.nurt.clone(),
        "serve".to_owned(),
        "--framing".to_owned(),
        "ndjson".to_owned(),
    ]
}

fn run_program(ctx: &ExecCtx, asked: &Request) -> Result<Vec<Record>> {
    let session = protocol::session(&asked.text, asked.dry, Some(ctx.limits().max_records));
    let outcome = transport(
        ctx,
        &asked.target,
        &remote_words(&asked.target),
        Some(&session),
    )?;
    let output = String::from_utf8_lossy(&outcome.stdout);
    let answer = match protocol::answer(&output) {
        Ok(answer) => answer,
        Err(error) => {
            let stderr = String::from_utf8_lossy(&outcome.stderr);
            let stderr = stderr.trim();
            return Err(if stderr.is_empty() {
                error
            } else {
                Error::new(error.code(), format!("{error}: {stderr}"))
            });
        }
    };
    if answer.records.is_empty() {
        let mut record = Record::new(RecordKind::Map)
            .with("host", Value::Text(asked.target.host.clone()))
            .with("status", Value::Text(answer.status))
            .with("kind", Value::Text(answer.kind))
            .with(
                "changes",
                Value::Int(i64::try_from(answer.changes).unwrap_or(i64::MAX)),
            );
        if let Some(op) = answer.op {
            record = record.with("op", Value::Int(i64::try_from(op).unwrap_or(i64::MAX)));
        }
        return Ok(vec![record]);
    }
    Ok(answer.records)
}

fn run_command(ctx: &ExecCtx, asked: &Request) -> Result<Outcome> {
    match asked.target.via {
        Via::Ssh => ssh::run(ctx, &asked.target, std::slice::from_ref(&asked.text), None),
        Via::Winrm => winrm_run(
            ctx,
            &asked.target,
            "cmd.exe",
            &["/c".to_owned(), asked.text.clone()],
            None,
        ),
    }
}

fn exec_record(target: &Target, outcome: &Outcome) -> Record {
    let mut record = Record::new(RecordKind::Map)
        .with("host", Value::Text(target.host.clone()))
        .with(
            "stdout",
            Value::Text(String::from_utf8_lossy(&outcome.stdout).into_owned()),
        )
        .with(
            "stderr",
            Value::Text(String::from_utf8_lossy(&outcome.stderr).into_owned()),
        );
    if let Some(code) = outcome.code {
        record = record.with("exit_code", Value::Int(i64::from(code)));
    }
    record
}

fn transport(
    ctx: &ExecCtx,
    target: &Target,
    words: &[String],
    stdin: Option<&str>,
) -> Result<Outcome> {
    match target.via {
        Via::Ssh => ssh::run(ctx, target, words, stdin),
        Via::Winrm => {
            let (program, rest) = words
                .split_first()
                .ok_or_else(|| Error::new(ErrorCode::StageFailed, "there is nothing to run"))?;
            winrm_run(ctx, target, program, rest, stdin)
        }
    }
}

fn random_number() -> u64 {
    RandomState::new().build_hasher().finish()
}

fn winrm_run(
    ctx: &ExecCtx,
    target: &Target,
    command: &str,
    args: &[String],
    stdin: Option<&str>,
) -> Result<Outcome> {
    let user = target.user.clone().unwrap_or_default();
    let password = target.password.clone().unwrap_or_default();
    let auth = match target.auth {
        WinAuth::Basic => Auth::Basic {
            user: if target.domain.is_empty() {
                user
            } else {
                format!("{}\\{user}", target.domain)
            },
            password,
        },
        WinAuth::Ntlm => Auth::Ntlm {
            user,
            domain: target.domain.clone(),
            password,
        },
    };
    let http = TlsHttp::new(client_config(target.verify_tls)?, Duration::from_secs(60));
    let now = || ctx.clock().now().unix_nanos();
    let tick = || ctx.checkpoint();
    let workstation = ctx.host().info().hostname.clone();
    let environment = Environment {
        now_nanos: &now,
        random: &random_number,
        tick: &tick,
        workstation: &workstation,
    };
    Winrm::new(
        &http,
        &target.host,
        target.effective_port(),
        auth,
        environment,
    )
    .run(command, args, stdin, target.wait)
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::ArgValue;

    use super::*;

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

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn the_two_commands_are_effect_stages_in_catalog_order() {
        let found = stages();
        let names: Vec<String> = found
            .iter()
            .map(|stage| stage.descriptor().command)
            .collect();
        assert_eq!(names, [RUN, EXEC]);
        assert!(found.iter().all(|stage| stage.as_effect().is_some()));
    }

    #[test]
    fn a_run_needs_a_program_and_an_exec_a_command() {
        let run = args(RUN, &[("host", word("h")), ("program", word("list \"/\""))]);
        let asked = request(RUN, &run, &no_env).unwrap();
        assert_eq!(asked.text, "list \"/\"");
        assert!(!asked.dry);
        let exec = args(EXEC, &[("host", word("h")), ("command", word("uname -a"))]);
        assert_eq!(request(EXEC, &exec, &no_env).unwrap().text, "uname -a");
        let wrong = args(EXEC, &[("host", word("h")), ("program", word("x"))]);
        assert!(request(EXEC, &wrong, &no_env).is_err());
    }

    #[test]
    fn dry_is_read_for_a_run_only() {
        let run = args(
            RUN,
            &[
                ("host", word("h")),
                ("program", word("p")),
                ("dry", Value::Bool(true)),
            ],
        );
        assert!(request(RUN, &run, &no_env).unwrap().dry);
    }

    #[test]
    fn the_static_check_names_ssh_or_the_network_target() {
        let ssh = request(
            RUN,
            &args(RUN, &[("host", word("h")), ("program", word("p"))]),
            &no_env,
        )
        .unwrap();
        assert_eq!(static_info(&ssh.target).programs[0].program, "ssh");
        let winrm = request(
            RUN,
            &args(
                RUN,
                &[
                    ("host", word("win")),
                    ("program", word("p")),
                    ("via", word("winrm")),
                    ("user", word("u")),
                    ("password", word("p")),
                ],
            ),
            &no_env,
        )
        .unwrap();
        let info = static_info(&winrm.target);
        assert_eq!(info.network[0].host, "win");
        assert_eq!(info.network[0].port, Some(5986));
    }

    #[test]
    fn the_marker_names_the_host_and_keeps_the_password_out() {
        let target = args::target(
            &args(
                RUN,
                &[
                    ("host", word("win")),
                    ("via", word("winrm")),
                    ("user", word("u")),
                    ("password", word("hunter2")),
                ],
            ),
            &no_env,
        )
        .unwrap();
        let entry = marker(&target, RUN);
        assert_eq!(entry.path.as_deref(), Some("remote:win"));
        assert!(!format!("{entry:?}").contains("hunter2"));
    }

    #[test]
    fn an_exec_record_has_the_streams_and_the_code() {
        let target = args::target(
            &args(EXEC, &[("host", word("h")), ("command", word("c"))]),
            &no_env,
        )
        .unwrap();
        let record = exec_record(
            &target,
            &Outcome {
                code: Some(2),
                stdout: b"out".to_vec(),
                stderr: b"err".to_vec(),
            },
        );
        assert_eq!(record.get("exit_code"), Some(&Value::Int(2)));
        assert_eq!(record.get("stdout"), Some(&Value::Text("out".to_owned())));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
