// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::stages
// Responsibility:   The stages of `remote.run` and `remote.exec`: the static check, the preview and the execution.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stages of `remote.run` and `remote.exec`: the static check, the
//! preview and the execution.
//!
//! Both are effect stages. What a program does on the remote host is not known
//! here, so the effect is named irreversible before the run: the remote engine
//! logs its own changes, and they are undone there. With `dry: true` the
//! remote engine runs the program as a preview, which changes nothing, and
//! the effect is not marked.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result, STARTED_DETAIL};
use nurt_contracts::kinds::Implementation;
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, ExternalProgram,
    InputKinds, NetworkTarget, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
    StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use nurt_contracts::config::{RemoteConfig, RemoteEngine};

use crate::args::{self, EngineArgs, Target, Via, WinAuth};
use crate::engine::EngineMode;
use crate::engine::session::{self, EngineOptions, Uploaded};
use crate::engine::source::SourceOptions;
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

/// Returns the function that reads the environment variables of the host.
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
    engine: EngineArgs,
}

/// Builds the request of the command from the arguments and the environment.
fn request(
    command: &str,
    args: &BoundArgs,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Request> {
    let target = args::target(args, env)?;
    let name = if command == RUN { "program" } else { "command" };
    let engine = if command == RUN {
        args::engine(args, target.via)?
    } else {
        EngineArgs::default()
    };
    Ok(Request {
        text: args::payload(args, name)?,
        dry: command == RUN && args.bool("dry")?.unwrap_or(false),
        target,
        engine,
    })
}

/// The planned call: the request and the engine it gets on the host.
struct Planned {
    asked: Request,
    engine: EngineOptions,
}

/// The options of the engine of a call: its arguments over the keys
/// `remote.*`. WinRM uploads no engine, so `auto` there is `installed`.
///
/// # Errors
///
/// Fails with `E_UNSUPPORTED` and `problem = engine_via_winrm` when the key
/// `remote.engine` set to `upload` meets a call over WinRM.
fn engine_options(asked: &Request, config: &RemoteConfig) -> Result<EngineOptions> {
    let configured = match config.engine {
        RemoteEngine::Installed => EngineMode::Installed,
        RemoteEngine::Upload => EngineMode::Upload,
        _ => EngineMode::Auto,
    };
    let mut mode = asked.engine.mode.unwrap_or(configured);
    if asked.target.via == Via::Winrm {
        if mode == EngineMode::Upload {
            return Err(Error::new(
                ErrorCode::Unsupported,
                "WinRM cannot upload an engine; use `via: ssh` or install `nurt` on the host",
            )
            .with_problem("engine_via_winrm"));
        }
        mode = EngineMode::Installed;
    }
    Ok(EngineOptions {
        mode,
        source: SourceOptions {
            file: asked.engine.file.as_ref().map(PathBuf::from),
            dir: (!config.engine_dir.is_empty()).then(|| PathBuf::from(&config.engine_dir)),
            max_bytes: config.engine_max_bytes.bytes(),
        },
        stale_after: Duration::from_millis(config.stale_after.as_millis()),
        transfer_wait: asked.engine.transfer_wait,
    })
}

/// The action of the preview of a call in the mode `mode`.
fn action(command: &str, asked: &Request, mode: EngineMode) -> String {
    let base = format!("run `{}` on {}", asked.text, asked.target.host);
    if command != RUN {
        return base;
    }
    match mode {
        EngineMode::Installed => base,
        EngineMode::Auto => format!(
            "{base} with the installed engine, or with a temporary engine when `nurt` is missing"
        ),
        EngineMode::Upload => format!("{base} with a temporary engine"),
    }
}

/// Returns the static information on the programs that the target needs.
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
    /// Describes the stage as a source without input.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let present = |name: &str| {
            (name == args::ENV_USER || name == args::ENV_PASSWORD).then(|| "check".to_owned())
        };
        let found = request(self.command, args, &present)?;
        Ok(static_info(&found.target))
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// Builds the marker of an irreversible external effect on the target.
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
    /// Plans the effect of the command.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let asked = request(self.command, args, &env_of(ctx))?;
        let engine = engine_options(&asked, &ctx.config().remote)?;
        let mut plan = EffectPlan::new();
        let preview = Effect {
            status: EffectStatus::Planned,
            kind: self.command.to_owned(),
            target: Some(asked.target.label()),
            action: Some(action(self.command, &asked, engine.mode)),
            ..Effect::default()
        };
        plan.preview.push(Record::from(preview));
        if !asked.dry {
            plan.irreversible.push(marker(&asked.target, self.command));
        }
        Ok(plan.with_state(Planned { asked, engine }))
    }

    /// Applies the planned effect.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let Planned { asked, engine } = plan
            .take_state::<Planned>()
            .ok_or_else(|| Error::new(ErrorCode::StageFailed, "the remote command has no plan"))?;
        let mut outcome = EffectOutcome::new(StageOutput::none());
        if !asked.dry {
            let entry = marker(&asked.target, self.command);
            tx.mark_irreversible(entry.clone());
            outcome.irreversible.push(entry);
        }
        ctx.checkpoint()?;
        let records = if self.command == RUN {
            let ran = run_program(ctx, &asked, &engine)?;
            if let Some(uploaded) = &ran.uploaded {
                let entry = engine_marker(&asked.target, uploaded, ran.op);
                tx.mark_irreversible(entry.clone());
                outcome.irreversible.push(entry);
            }
            ran.records
        } else {
            vec![exec_record(&asked.target, &run_command(ctx, &asked)?)]
        };
        outcome.output = StageOutput::records(RecordStream::from_records(records));
        Ok(outcome)
    }
}

/// Returns the words that start `nurt serve` on the remote side: attached to
/// its standard streams (`--stdio`, which `serve` requires) and with NDJSON
/// framing.
fn remote_words(target: &Target) -> Vec<String> {
    vec![
        target.nurt.clone(),
        "serve".to_owned(),
        "--stdio".to_owned(),
        "--framing".to_owned(),
        "ndjson".to_owned(),
    ]
}

/// The records of a remote program, the number of its log entry on the host
/// and the temporary engine that ran it.
struct Ran {
    records: Vec<Record>,
    op: Option<u64>,
    uploaded: Option<Uploaded>,
}

/// Builds the marker of a temporary engine: where it ran, what it was, where
/// its trash lies and how the changes are undone on the host.
fn engine_marker(target: &Target, uploaded: &Uploaded, op: Option<u64>) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.path = Some(format!("{}#engine", target.label()));
    let host = &target.host;
    let next = match op {
        Some(number) => format!(
            "operation on host={number}; undo on that host: remote.run \"{host}\" \"undo {number}\" engine: auto via: ssh"
        ),
        None => format!(
            "operation on host=unknown; history on that host: remote.run \"{host}\" \"history\" engine: auto via: ssh"
        ),
    };
    entry.detail = Some(format!(
        "engine uploaded: target={} version={} source={} sha256={} bytes={} directory removed=yes state={} {next}",
        uploaded.triple,
        uploaded.version.as_deref().unwrap_or("unknown"),
        uploaded.origin.as_str(),
        uploaded.sha256,
        uploaded.bytes,
        uploaded.state.as_deref().unwrap_or("unknown"),
    ));
    entry
}

/// Runs the program on the remote side and returns its records.
fn run_program(ctx: &ExecCtx, asked: &Request, engine: &EngineOptions) -> Result<Ran> {
    let session = protocol::session_with(
        &asked.text,
        asked.dry,
        Some(ctx.limits().max_records),
        asked.engine.approve,
    );
    let (outcome, uploaded) = match asked.target.via {
        Via::Ssh => {
            let served = session::serve(
                ctx,
                &asked.target,
                engine,
                &session,
                &remote_words(&asked.target),
            )?;
            (served.outcome, served.uploaded)
        }
        Via::Winrm => (
            transport(
                ctx,
                &asked.target,
                &remote_words(&asked.target),
                Some(&session),
            )?,
            None,
        ),
    };
    let output = String::from_utf8_lossy(&outcome.stdout);
    let answer = match protocol::answer(&output) {
        Ok(answer) => answer,
        Err(error) => {
            let stderr = String::from_utf8_lossy(&outcome.stderr);
            let mut error = unanswered(error, &output, &stderr);
            if let Some(uploaded) = &uploaded {
                error = error.with_detail(
                    "engine",
                    serde_json::json!({
                        "uploaded": true,
                        "target": uploaded.triple,
                        "sha256": uploaded.sha256,
                        "dir": uploaded.dir,
                        "directory_removed": true,
                    }),
                );
            }
            return Err(error);
        }
    };
    let op = answer.op;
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
        return Ok(Ran {
            records: vec![record],
            op,
            uploaded,
        });
    }
    Ok(Ran {
        records: answer.records,
        op,
        uploaded,
    })
}

/// Completes the error of a conversation without an answer to the program.
/// The first line that the remote side wrote to its standard error joins the
/// message, which stays one line and names its code once; all its lines go to
/// the detail `stderr`. When the output holds no message of the engine at
/// all, the remote engine did not start, nothing ran there, and the error
/// says so in the detail `started`.
fn unanswered(mut error: Error, output: &str, stderr: &str) -> Error {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if let Some(first) = lines.first() {
        error.message = format!("{}: {first}", error.message);
        error = error.with_detail("stderr", serde_json::json!(lines));
    }
    let answered = output.lines().any(|line| {
        serde_json::from_str::<serde_json::Value>(line.trim())
            .is_ok_and(|message| message.is_object())
    });
    if answered {
        error
    } else {
        error.with_detail(STARTED_DETAIL, serde_json::json!(false))
    }
}

/// Runs the command on the target through the transport of the target.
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

/// Builds the record of the outcome of the command.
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

/// Runs the words on the target over the transport and returns the outcome.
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

/// Returns a random number.
fn random_number() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// Runs the command on the target through WinRM.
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
#[path = "tests/stages.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
