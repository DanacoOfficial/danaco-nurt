// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::stages
// Responsibility:   The stages of the directory commands: the static check, the preview and the execution.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stages of the directory commands: the static check, the preview and
//! the execution.
//!
//! `directory.find` is a read stage. The other six commands are effect
//! stages: the plan reads the directory and decides the operations (the
//! preview shows them), the execution connects again and applies them
//! through [`crate::plan::apply`]. Every change records the state before and
//! after of its targets, from which [`crate::undo`] derives the program that
//! undoes it, and a marker that carries the connection of the change.

use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::journal::MutationTx;
use nurt_contracts::record::{Change, ChangeAction, Effect, EffectStatus};
use nurt_contracts::report::{Irreversible, IrreversibleEntry, Notable, NotableEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds,
    NetworkTarget, ReadStage, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
    StaticInfo,
};
use nurt_contracts::value::{Instant, Record, Value};

use crate::access::{plan_account, plan_member, plan_password};
use crate::args;
use crate::change::{plan_create, plan_modify, plan_remove};
use crate::ldap::LdapDirectory;
use crate::link::marker;
use crate::model::Directory;
use crate::plan::{self, Operation, Plan, State, TARGET_PREFIX};
use crate::query;
use crate::settings::{Auth, Settings, Tls};

/// Name of the command that reads objects.
pub const FIND: &str = "directory.find";
/// Name of the command that creates an object.
pub const CREATE: &str = "directory.create";
/// Name of the command that changes an object.
pub const MODIFY: &str = "directory.modify";
/// Name of the command that removes an object.
pub const REMOVE: &str = "directory.remove";
/// Name of the command that changes the members of a group.
pub const MEMBER: &str = "directory.member";
/// Name of the command that resets a password.
pub const PASSWORD: &str = "directory.password";
/// Name of the command that enables, disables or unlocks an account.
pub const ACCOUNT: &str = "directory.account";

/// The commands that change the directory, in catalog order.
pub const CHANGING: [&str; 6] = [CREATE, MODIFY, REMOVE, MEMBER, PASSWORD, ACCOUNT];

/// The stages of all directory commands, in catalog order.
#[must_use]
pub fn stages() -> Vec<Arc<dyn StageImpl>> {
    let mut all: Vec<Arc<dyn StageImpl>> = vec![Arc::new(Find)];
    all.extend(
        CHANGING
            .iter()
            .map(|command| Arc::new(Changing { command: *command }) as Arc<dyn StageImpl>),
    );
    all
}

fn env_of(ctx: &ExecCtx) -> impl Fn(&str) -> Option<String> + '_ {
    move |name| {
        ctx.host()
            .env_var(name)
            .map(|value| value.to_string_lossy().into_owned())
    }
}

/// The network target that a static check reports for a call that names a
/// server.
fn static_info(args: &BoundArgs) -> StaticInfo {
    let mut info = StaticInfo::default();
    if let Ok(Some(server)) = args::text(args, "server") {
        let mut settings = Settings::new(server.trim());
        if let Ok(Some(word)) = args.text("tls").map(|word| word.and_then(Tls::parse)) {
            settings.tls = word;
        }
        let url = settings.url();
        let scheme = url.split("://").next().unwrap_or("ldaps").to_owned();
        info.network.push(NetworkTarget {
            scheme,
            host: settings.host(),
            port: None,
            url: Some(url),
        });
    }
    info
}

/// `directory.find`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Find;

impl StageImpl for Find {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: FIND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        args::check_connection(args)?;
        args::find_request(args)?;
        Ok(static_info(args))
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Find {
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let mut request = args::find_request(args)?;
        let settings = args::settings(args, &env_of(ctx))?;
        let auth = settings.choose_auth()?;
        let cap = ctx.limits().max_records;
        let wanted = ctx.demand().limit.unwrap_or(u64::MAX);
        request.limit = Some(wanted.min(cap.saturating_add(1)));
        ctx.checkpoint()?;
        let mut directory = LdapDirectory::connect(&settings, auth)?;
        let now = Instant::saturating_from_wall(ctx.clock().now());
        let objects = query::find(&mut directory, &request, now)?;
        if u64::try_from(objects.len()).is_ok_and(|count| count > cap) {
            return Err(Error::new(
                ErrorCode::Limit,
                format!(
                    "the search returns more than {cap} objects; narrow it with `filter`, `context` or `name`"
                ),
            ));
        }
        let records: Vec<Record> = objects.into_iter().map(Record::from).collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// A changing command: `directory.create`, `directory.modify`,
/// `directory.remove`, `directory.member`, `directory.password` and
/// `directory.account`.
#[derive(Debug, Clone, Copy)]
pub struct Changing {
    command: &'static str,
}

impl Changing {
    /// Name of the command.
    #[must_use]
    pub const fn command(&self) -> &'static str {
        self.command
    }
}

/// What the plan hands to the execution.
struct Prepared {
    settings: Settings,
    auth: Auth,
    plan: Plan,
}

/// Plans a changing command on an open directory.
///
/// `secure` tells whether the connection is encrypted; a command that sends a
/// password refuses a connection that is not.
///
/// # Errors
///
/// The error of the planning of the command.
pub fn plan_command(
    command: &str,
    directory: &mut dyn Directory,
    args: &BoundArgs,
    secure: bool,
) -> Result<Plan> {
    match command {
        CREATE => plan_create(directory, &args::create_request(args, secure)?),
        MODIFY => plan_modify(directory, &args::modify_request(args)?),
        REMOVE => plan_remove(directory, &args::remove_request(args)?),
        MEMBER => plan_member(directory, &args::member_request(args)?),
        PASSWORD => plan_password(directory, &args::password_request(args, secure)?),
        ACCOUNT => plan_account(directory, &args::account_request(args)?),
        other => Err(Error::new(
            ErrorCode::StageFailed,
            format!("`{other}` is not a command that changes the directory"),
        )),
    }
}

/// The static check of a changing command.
fn check_command(command: &str, args: &BoundArgs) -> Result<()> {
    args::check_connection(args)?;
    match command {
        CREATE => args::create_request(args, true).map(drop),
        MODIFY => args::modify_request(args).map(drop),
        REMOVE => args::remove_request(args).map(drop),
        MEMBER => args::member_request(args).map(drop),
        PASSWORD => args::password_request(args, true).map(drop),
        ACCOUNT => args::account_request(args).map(drop),
        _ => Ok(()),
    }
}

fn state_change(state: &State) -> Change {
    let mut change = Change::new(state.target.clone(), ChangeAction::State);
    change.before.clone_from(&state.before);
    change.after.clone_from(&state.after);
    change
}

fn effect_record(command: &str, state: &State, status: EffectStatus) -> Record {
    Record::from(Effect {
        status,
        kind: command.to_owned(),
        target: Some(state.target.clone()),
        action: Some(command.to_owned()),
        before: state.before.clone().map(Value::Text),
        after: state.after.clone().map(Value::Text),
        ..Effect::default()
    })
}

/// The entry that names why a change cannot be undone.
fn reason_entry(reason: &str) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.detail = Some(reason.to_owned());
    entry
}

fn effect_plan(command: &str, prepared: Prepared) -> EffectPlan {
    let mut effect = EffectPlan::new();
    if let Some(reason) = &prepared.plan.unchanged {
        let mut note = NotableEntry::new(Notable::Unchanged);
        note.detail = Some(reason.clone());
        effect.notable.push(note);
        return effect.with_state(prepared);
    }
    let plan = &prepared.plan;
    effect.bulk = plan.states.len() > 1;
    for state in &plan.states {
        effect.changes.push(state_change(state));
        effect
            .preview
            .push(effect_record(command, state, EffectStatus::Planned));
    }
    for line in plan
        .operations
        .iter()
        .map(Operation::describe)
        .chain(plan.notes.iter().cloned())
    {
        let mut preview = Effect {
            status: EffectStatus::Planned,
            kind: command.to_owned(),
            ..Effect::default()
        };
        preview.action = Some(line);
        effect.preview.push(preview.into());
    }
    let link = prepared.settings.link(prepared.auth);
    let target = plan
        .states
        .first()
        .map_or(TARGET_PREFIX, |state| state.target.as_str());
    effect.irreversible.push(marker(command, target, &link));
    if let Some(reason) = &plan.irreversible {
        effect.irreversible.push(reason_entry(reason));
    }
    effect.with_state(prepared)
}

impl StageImpl for Changing {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        check_command(self.command, args)?;
        Ok(static_info(args))
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Changing {
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let settings = args::settings(args, &env_of(ctx))?;
        let auth = settings.choose_auth()?;
        ctx.checkpoint()?;
        let mut directory = LdapDirectory::connect(&settings, auth)?;
        let planned = plan_command(self.command, &mut directory, args, settings.secure())?;
        Ok(effect_plan(
            self.command,
            Prepared {
                settings,
                auth,
                plan: planned,
            },
        ))
    }

    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let prepared = plan.take_state::<Prepared>().ok_or_else(|| {
            Error::new(ErrorCode::StageFailed, "the directory command has no plan")
        })?;
        let mut outcome = EffectOutcome::new(StageOutput::none());
        if prepared.plan.unchanged.is_some() {
            return Ok(outcome);
        }
        let link = prepared.settings.link(prepared.auth);
        let target = prepared
            .plan
            .states
            .first()
            .map_or(TARGET_PREFIX, |state| state.target.as_str());
        let entry = marker(self.command, target, &link);
        tx.mark_irreversible(entry.clone());
        outcome.irreversible.push(entry);
        if let Some(reason) = &prepared.plan.irreversible {
            let entry = reason_entry(reason);
            tx.mark_irreversible(entry.clone());
            outcome.irreversible.push(entry);
        }
        ctx.checkpoint()?;
        let mut directory = LdapDirectory::connect(&prepared.settings, prepared.auth)
            .map_err(|error| error.with_effect_applied(false))?;
        plan::apply(&mut directory, &prepared.plan)?;
        let mut records: Vec<Record> = Vec::new();
        for state in &prepared.plan.states {
            outcome.changes.push(state_change(state));
            records.push(effect_record(self.command, state, EffectStatus::Ok));
        }
        outcome.output = StageOutput::records(RecordStream::from_records(records));
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryDirectory;
    use crate::model::Entry;
    use nurt_contracts::stage::ArgValue;

    const BASE: &str = "DC=corp,DC=example";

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

    fn directory() -> MemoryDirectory {
        let mut dir = MemoryDirectory::new(BASE);
        dir.insert(
            Entry::new(format!("CN=Users,{BASE}")).with("objectClass", &["top", "container"]),
        );
        dir.insert(
            Entry::new(format!("CN=Alice,CN=Users,{BASE}"))
                .with(
                    "objectClass",
                    &["top", "person", "organizationalPerson", "user"],
                )
                .with("sAMAccountName", &["alice"])
                .with("userAccountControl", &["512"]),
        );
        dir
    }

    #[test]
    fn every_changing_command_plans_from_its_arguments() {
        let mut dir = directory();
        let create = args(CREATE, &[("kind", word("group")), ("name", word("ops"))]);
        let plan = plan_command(CREATE, &mut dir, &create, true).unwrap();
        assert_eq!(plan.operations.len(), 1);
        let account = args(
            ACCOUNT,
            &[("name", word("alice")), ("action", word("disable"))],
        );
        let plan = plan_command(ACCOUNT, &mut dir, &account, true).unwrap();
        assert_eq!(plan.states[0].after.as_deref(), Some("disabled"));
        let remove = args(REMOVE, &[("name", word("alice")), ("kind", word("user"))]);
        let plan = plan_command(REMOVE, &mut dir, &remove, true).unwrap();
        assert!(plan.irreversible.is_some());
        let error = plan_command("directory.find", &mut dir, &remove, true).unwrap_err();
        assert_eq!(error.code(), ErrorCode::StageFailed);
    }

    #[test]
    fn a_password_command_refuses_a_plain_connection() {
        let mut dir = directory();
        let given = args(
            PASSWORD,
            &[("name", word("alice")), ("value", word("Correct-Horse-9"))],
        );
        let error = plan_command(PASSWORD, &mut dir, &given, false).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }

    #[test]
    fn the_static_check_rejects_what_the_execution_would() {
        let bad_tls = args(
            CREATE,
            &[
                ("kind", word("user")),
                ("name", word("a")),
                ("tls", word("rot13")),
            ],
        );
        assert!(check_command(CREATE, &bad_tls).is_err());
        let missing = args(MEMBER, &[("group", word("ops"))]);
        assert!(check_command(MEMBER, &missing).is_err());
        let fine = args(ACCOUNT, &[("name", word("a")), ("action", word("enable"))]);
        assert!(check_command(ACCOUNT, &fine).is_ok());
    }

    #[test]
    fn the_static_info_names_the_server() {
        let given = args(FIND, &[("server", word("dc1.corp.example"))]);
        let info = static_info(&given);
        assert_eq!(info.network[0].scheme, "ldaps");
        assert_eq!(info.network[0].host, "dc1.corp.example");
        assert!(static_info(&args(FIND, &[])).network.is_empty());
    }

    #[test]
    fn the_effect_plan_names_changes_and_markers() {
        let mut dir = directory();
        let given = args(
            ACCOUNT,
            &[("name", word("alice")), ("action", word("disable"))],
        );
        let planned = plan_command(ACCOUNT, &mut dir, &given, true).unwrap();
        let mut settings = Settings::new("dc1");
        settings.bind_user = Some("u".to_owned());
        settings.bind_password = Some(crate::settings::Secret::new("p"));
        let effect = effect_plan(
            ACCOUNT,
            Prepared {
                settings,
                auth: Auth::Simple,
                plan: planned,
            },
        );
        assert_eq!(effect.changes.len(), 1);
        assert_eq!(effect.irreversible.len(), 1);
        assert!(crate::link::is_marker(&effect.irreversible[0]));
        assert!(!effect.preview.is_empty());
    }

    #[test]
    fn an_unchanged_plan_has_a_note_and_no_marker() {
        let mut dir = directory();
        let given = args(
            ACCOUNT,
            &[("name", word("alice")), ("action", word("enable"))],
        );
        let planned = plan_command(ACCOUNT, &mut dir, &given, true).unwrap();
        let effect = effect_plan(
            ACCOUNT,
            Prepared {
                settings: Settings::new("dc1"),
                auth: Auth::Simple,
                plan: planned,
            },
        );
        assert!(effect.irreversible.is_empty());
        assert_eq!(effect.notable.len(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
