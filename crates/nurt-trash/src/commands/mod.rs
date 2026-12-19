// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands
// Responsibility:   Stage implementations of the log commands.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage implementations of the log commands.
//!
//! Every stage converts the bound arguments of its catalog command into a
//! request of [`LogStore`], calls the log store of the execution
//! context and returns records of the output kind declared in the catalog.
//!
//! | Command | Interface | Log call | Output |
//! |---|---|---|---|
//! | `history` | read | `history`, `details` | `operation` |
//! | `undo` | effect | `undo` | `effect` |
//! | `redo` | effect | `redo` | `effect` |
//! | `trash.pin` | effect | `pin` | `effect` |
//! | `trash.limits` | effect | `limits`, `status` | `log_state`, `effect` |
//! | `log.status` | read | `status` | `log_state` |
//! | `trash.purge` | effect | `purge` | `effect` |
//! | `trash.space` | read | `space` | `volume` |
//! | `session.changes` | read | `session_changes` | `change` |
//! | `session.mark` | effect | `mark_session`, `session_marks` | `effect` |
//!
//! The effect stages leave the transaction opened by the executor unused:
//! `undo` and `redo` record their own log entry inside the log store,
//! and the other log commands record no entry. The number of the entry of
//! `undo` and `redo` is the `op` field of their `effect` record. Both read the
//! bound program of the request, stored in the new entry, from
//! [`ExecCtx::extensions`] as an `Arc<BoundDocument>`.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use nurt_contracts::bound::BoundDocument;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{LogStore, OpId, SessionId};
use nurt_contracts::stage::{
    ArgValue, BoundArgs, ExecCtx, InputKinds, StageDescriptor, StageImpl, StageRegistrar,
    StaticInfo,
};
use nurt_contracts::value::{self, Value};

mod changes;
mod history;
mod limits;
mod mark;
mod merge_records;
mod pin;
mod purge;
mod records;
mod redo;
mod space;
mod status;
#[cfg(test)]
#[path = "support_test.rs"]
mod testing;
mod undo;
mod view;

/// Adds the stages of the log commands to `registrar`.
///
/// The stages are `history`, `undo`, `redo`, `trash.pin`,
/// `trash.limits`, `log.status`, `trash.purge`, `trash.space`,
/// `session.changes` and `session.mark`.
/// Each of them reads the log store of the execution context
/// ([`ExecCtx::log`]).
///
/// # Errors
///
/// Fails with the first error of the registrar, such as `E_UNKNOWN_COMMAND`
/// when a command is not in the catalog of the registry.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use nurt_contracts::stage::StageImpl;
///
/// let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
/// nurt_trash::register(&mut stages)?;
/// assert_eq!(stages.len(), 10);
/// assert_eq!(stages[0].descriptor().command, "history");
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
/// The example shows the use of `register`.
pub fn register(registrar: &mut dyn StageRegistrar) -> Result<()> {
    let stages: [Arc<dyn StageImpl>; 10] = [
        Arc::new(history::History),
        Arc::new(undo::Undo),
        Arc::new(redo::Redo),
        Arc::new(pin::Pin),
        Arc::new(limits::Limits),
        Arc::new(status::Status),
        Arc::new(purge::Purge),
        Arc::new(space::Space),
        Arc::new(changes::Changes),
        Arc::new(mark::Mark),
    ];
    stages
        .into_iter()
        .try_for_each(|stage| registrar.register(stage))
}

/// Descriptor of a command that only starts a pipeline.
fn source(command: &str) -> StageDescriptor {
    StageDescriptor {
        command: command.to_owned(),
        source: true,
        input: InputKinds::None,
    }
}

/// Whether the call asks for a preview: the request option `preview`, or the
/// call parameter `preview: true` written in the program, which the executor
/// answers after the plan without passing it on in the options of the request.
fn previewing(args: &BoundArgs, ctx: &ExecCtx) -> bool {
    ctx.options().preview == Some(true)
        || matches!(
            args.get("preview"),
            Some(ArgValue::Value(Value::Bool(true)))
        )
}

/// Static facts of a stage that names the given paths.
fn static_info(paths: Vec<String>) -> StaticInfo {
    StaticInfo {
        paths,
        ..StaticInfo::default()
    }
}

/// Typed access to the bound arguments of one command.
///
/// The executor passes every parameter of the signature, with defaults made
/// explicit, so an argument without an entry means that the stage and the
/// catalog disagree.
struct Params<'a> {
    args: &'a BoundArgs,
}

impl<'a> Params<'a> {
    /// Creates the parameters accessor for the arguments.
    fn new(args: &'a BoundArgs) -> Self {
        Self { args }
    }

    /// Returns the name of the command.
    fn command(&self) -> &'a str {
        self.args.command()
    }

    /// Returns the value of the parameter with the name when it is set.
    fn value(&self, name: &str) -> Result<Option<&'a Value>> {
        match self.args.get(name) {
            None => Err(Error::new(
                ErrorCode::StageFailed,
                format!(
                    "`{}` received no argument `{name}`; the stage does not match the catalog",
                    self.command()
                ),
            )),
            Some(ArgValue::Absent | ArgValue::Value(Value::Null)) => Ok(None),
            Some(ArgValue::Value(value)) => Ok(Some(value)),
            Some(_) => Err(self.type_error(name, "a value known before the stage runs")),
        }
    }

    /// Returns the integer value of the parameter with the name when it is set.
    fn int(&self, name: &str) -> Result<Option<i64>> {
        match self.value(name)? {
            None => Ok(None),
            Some(Value::Int(number)) => Ok(Some(*number)),
            Some(_) => Err(self.type_error(name, "int")),
        }
    }

    /// Returns the operation identifier given in the parameter when it is set.
    fn op(&self, name: &str) -> Result<Option<OpId>> {
        self.int(name)?
            .map(|number| self.op_number(number))
            .transpose()
    }

    /// Converts the number into an operation identifier.
    fn op_number(&self, number: i64) -> Result<OpId> {
        u64::try_from(number)
            .ok()
            .filter(|number| *number > 0)
            .map(OpId)
            .ok_or_else(|| {
                self.invalid(format!(
                    "operation number {number} is not valid; operation numbers start at 1"
                ))
            })
    }

    /// Point of the log named by an operation number or a mark.
    fn point(&self, name: &str) -> Result<Option<Point>> {
        match self.value(name)? {
            None => Ok(None),
            Some(Value::Int(number)) => u64::try_from(*number)
                .map(|number| Some(Point::Op(OpId(number))))
                .map_err(|_| {
                    self.invalid(format!(
                        "`{name}` {number} is not an operation number; give a number from 0 or the name of a mark"
                    ))
                }),
            Some(Value::Instant(time)) => Ok(Some(Point::Time(*time))),
            Some(Value::Text(text)) if !text.trim().is_empty() => {
                Ok(Some(Point::Mark(text.clone())))
            }
            Some(Value::Text(_)) => Err(self.invalid(format!(
                "`{name}` is empty; give an operation number, a time or the name of a mark"
            ))),
            Some(_) => Err(self.type_error(name, "int, instant or text")),
        }
    }

    /// Returns the operation identifiers given in the parameter when it is set.
    fn ops(&self, name: &str) -> Result<Option<Vec<OpId>>> {
        let items = match self.value(name)? {
            None => return Ok(None),
            Some(Value::Int(number)) => return Ok(Some(vec![self.op_number(*number)?])),
            Some(Value::List(items)) => items,
            Some(_) => return Err(self.type_error(name, "list<int>")),
        };
        items
            .iter()
            .map(|item| match item {
                Value::Int(number) => self.op_number(*number),
                _ => Err(self.type_error(name, "list<int>")),
            })
            .collect::<Result<Vec<OpId>>>()
            .map(Some)
    }

    /// Whether the bound tree carries the argument `name`. A tree bound with
    /// an earlier catalog has no argument for a parameter added later; such
    /// a parameter is read as not given instead of failing the stage.
    fn has(&self, name: &str) -> bool {
        self.args.get(name).is_some()
    }

    /// Returns the flag value of the parameter, which is false when it is not set.
    fn flag(&self, name: &str) -> Result<bool> {
        match self.value(name)? {
            None => Ok(false),
            Some(Value::Bool(flag)) => Ok(*flag),
            Some(_) => Err(self.type_error(name, "bool")),
        }
    }

    /// Returns the path given in the parameter when it is set.
    fn path(&self, name: &str) -> Result<Option<String>> {
        match self.value(name)? {
            None => Ok(None),
            Some(Value::Path(text) | Value::Text(text)) => Ok(Some(text.clone())),
            Some(_) => Err(self.type_error(name, "path")),
        }
    }

    /// Returns the text given in the parameter when it is set.
    fn text(&self, name: &str) -> Result<Option<String>> {
        match self.value(name)? {
            None => Ok(None),
            Some(Value::Text(text)) => Ok(Some(text.clone())),
            Some(_) => Err(self.type_error(name, "text")),
        }
    }

    /// Text of a `glob` or `text` parameter.
    fn pattern(&self, name: &str) -> Result<Option<String>> {
        match self.value(name)? {
            None => Ok(None),
            Some(Value::Glob(text) | Value::Text(text)) => Ok(Some(text.clone())),
            Some(_) => Err(self.type_error(name, "glob")),
        }
    }

    /// Returns the paths given in the parameter when it is set.
    fn paths(&self, name: &str) -> Result<Option<Vec<String>>> {
        let items = match self.value(name)? {
            None => return Ok(None),
            Some(Value::Path(text) | Value::Text(text)) => return Ok(Some(vec![text.clone()])),
            Some(Value::List(items)) => items,
            Some(_) => return Err(self.type_error(name, "list<path>")),
        };
        items
            .iter()
            .map(|item| match item {
                Value::Path(text) | Value::Text(text) => Ok(text.clone()),
                _ => Err(self.type_error(name, "list<path>")),
            })
            .collect::<Result<Vec<String>>>()
            .map(Some)
    }

    /// Returns the duration given in the parameter when it is set.
    fn duration(&self, name: &str) -> Result<Option<value::Duration>> {
        match self.value(name)? {
            None => Ok(None),
            Some(Value::Duration(duration)) => Ok(Some(*duration)),
            Some(_) => Err(self.type_error(name, "duration")),
        }
    }

    /// Returns the choice that the word of the parameter selects when it is set.
    fn choice<T: Copy>(&self, name: &str, choices: &[(&str, T)]) -> Result<Option<T>> {
        let word = match self.value(name)? {
            None => return Ok(None),
            Some(Value::Enum(word) | Value::Text(word)) => word,
            Some(_) => return Err(self.type_error(name, "an enumeration value")),
        };
        choices
            .iter()
            .find(|(choice, _)| *choice == word)
            .map(|(_, value)| Some(*value))
            .ok_or_else(|| {
                let known: Vec<&str> = choices.iter().map(|(choice, _)| *choice).collect();
                self.invalid(format!(
                    "`{word}` is not a value of `{name}`; use one of {}",
                    known.join(", ")
                ))
            })
    }

    /// Builds the error that reports a parameter of the wrong type.
    fn type_error(&self, name: &str, expected: &str) -> Error {
        Error::new(
            ErrorCode::Type,
            format!("`{}` expects {expected} for `{name}`", self.command()),
        )
    }

    /// Builds the error that reports an invalid parameter value.
    fn invalid(&self, message: impl fmt::Display) -> Error {
        Error::new(
            ErrorCode::InvalidValue,
            format!("`{}`: {message}", self.command()),
        )
    }
}

/// Point of the log that a `since` parameter names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Point {
    /// Operation number; the operations after it are meant.
    Op(OpId),
    /// Mark of the session; the operations after it are meant.
    Mark(String),
    /// Time (`ago(10m)` or an absolute time); the operations committed after
    /// it are meant.
    Time(value::Instant),
}

/// Operation number of a point: the number itself, or the number the mark of
/// `session` was set at.
///
/// Fails with `E_INVALID_VALUE` when a mark is named and there is no
/// session, and with `E_NOT_FOUND` when the session has no such mark.
fn resolve_point(store: &dyn LogStore, session: Option<&SessionId>, point: &Point) -> Result<OpId> {
    let name = match point {
        Point::Op(op) => return Ok(*op),
        Point::Time(time) => return op_before(store, *time),
        Point::Mark(name) => name,
    };
    let session = session.ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidValue,
            format!(
                "the mark `{name}` belongs to a session; set the request option `session` or give an operation number"
            ),
        )
    })?;
    let marks = store.session_marks(session)?;
    match marks.iter().find(|mark| &mark.name == name) {
        Some(mark) => Ok(mark.op),
        None => {
            let known: Vec<&str> = marks.iter().map(|mark| mark.name.as_str()).collect();
            let hint = if known.is_empty() {
                "the session has no marks; set one with session.mark".to_owned()
            } else {
                format!("known marks: {}", known.join(", "))
            };
            Err(Error::new(
                ErrorCode::NotFound,
                format!("this session has no mark named `{name}`; {hint}"),
            ))
        }
    }
}

/// Number of the newest operation committed at or before `time`, or 0 when
/// there is none, so that the operations after the number are the operations
/// committed after `time`.
fn op_before(store: &dyn LogStore, time: value::Instant) -> Result<OpId> {
    let found = store.history(&nurt_contracts::log::HistoryQuery::default())?;
    let newest = found
        .iter()
        .filter(|entry| entry.time.as_unix_nanos() <= time.as_unix_nanos())
        .map(|entry| entry.id)
        .max()
        .unwrap_or(0);
    Ok(OpId(newest))
}

/// The log store of the execution context.
fn store(ctx: &ExecCtx) -> Result<&dyn LogStore> {
    ctx.log().ok_or_else(|| missing(ctx, "log store"))
}

/// Whether the call runs with the rights of an administrator.
fn is_elevated(ctx: &ExecCtx) -> bool {
    ctx.options().effective_privilege() == nurt_contracts::envelope::Privilege::Elevated
        || ctx
            .extensions()
            .get::<nurt_contracts::stage::ElevatedRun>()
            .is_some()
}

/// Session of the request.
fn session(ctx: &ExecCtx) -> Option<SessionId> {
    ctx.options().session.clone().map(SessionId)
}

/// Bound program of the request, stored in the entries of `undo` and `redo`.
fn program(ctx: &ExecCtx) -> Result<BoundDocument> {
    ctx.extensions()
        .get::<BoundDocument>()
        .map(|document| document.as_ref().clone())
        .ok_or_else(|| missing(ctx, "bound program"))
}

/// Builds the error that reports that the required object is missing.
fn missing(ctx: &ExecCtx, what: &str) -> Error {
    Error::new(
        ErrorCode::StageFailed,
        format!(
            "the execution context of `{}` has no {what}",
            ctx.frame().command
        ),
    )
}

/// Absolute path of a path argument; relative paths are resolved against the
/// `base` option of the request.
fn resolve(ctx: &ExecCtx, text: &str) -> Result<AbsPath> {
    if let Ok(path) = AbsPath::new(text) {
        return Ok(path);
    }
    ctx.options()
        .base
        .as_deref()
        .and_then(|base| AbsPath::new(PathBuf::from(base).join(text)).ok())
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "path `{text}` is not an absolute path; give an absolute path or set the request option `base`"
                ),
            )
        })
}

/// Absolute path of an optional path argument.
fn resolve_opt(ctx: &ExecCtx, text: Option<&str>) -> Result<Option<AbsPath>> {
    text.map(|text| resolve(ctx, text)).transpose()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::kinds::EffectKind;
    use nurt_contracts::spec::{IoSpec, StageSpec};
    use nurt_contracts::stage::{BoundArgs, InputKinds, StageImpl};
    use nurt_contracts::value::{Fields, Value};

    use super::testing::{self, TestHost};
    use super::{changes, history, limits, mark, pin, purge, redo, register, space, status, undo};

    const COMMANDS: [&str; 10] = [
        "history",
        "undo",
        "redo",
        "trash.pin",
        "trash.limits",
        "log.status",
        "trash.purge",
        "trash.space",
        "session.changes",
        "session.mark",
    ];

    /// Parsed arguments of a command in a comparable form.
    fn parsed(command: &str, args: &BoundArgs) -> Result<String, ErrorCode> {
        let text = match command {
            "history" => history::parse(args).map(|parsed| format!("{parsed:?}")),
            "undo" => undo::parse(args).map(|parsed| format!("{parsed:?}")),
            "redo" => redo::parse(args).map(|parsed| format!("{parsed:?}")),
            "trash.pin" => pin::parse(args).map(|parsed| format!("{parsed:?}")),
            "trash.limits" => limits::parse(args).map(|parsed| format!("{parsed:?}")),
            "log.status" => status::parse(args).map(|parsed| format!("{parsed:?}")),
            "trash.purge" => purge::parse(args).map(|parsed| format!("{parsed:?}")),
            "trash.space" => space::parse(args).map(|parsed| format!("{parsed:?}")),
            "session.changes" => changes::parse(args).map(|parsed| format!("{parsed:?}")),
            "session.mark" => mark::parse(args).map(|parsed| format!("{parsed:?}")),
            other => panic!("no parser for {other}"),
        };
        text.map_err(|error| error.code)
    }

    /// Arguments a parameter needs besides itself to be accepted.
    fn companions(command: &str, param: &str) -> Vec<(&'static str, Value)> {
        match (command, param) {
            ("undo", "since") => vec![("file", testing::sample_path())],
            ("undo", "paths") => vec![("id", Value::Int(1))],
            ("undo", "all_sessions") => vec![("to", Value::Int(1))],
            ("session.mark", "remove") => vec![("name", Value::Text("task".to_owned()))],
            ("trash.pin", other) if other != "id" => {
                vec![("id", Value::List(vec![Value::Int(1)]))]
            }
            _ => Vec::new(),
        }
    }

    /// Returns the value of the companion parameter given with the name.
    fn given<'a>(
        companions: &[(&'a str, Value)],
        name: &'a str,
        value: Value,
    ) -> Vec<(&'a str, Value)> {
        let mut given = companions.to_vec();
        given.push((name, value));
        given
    }

    /// Checks that the parameters of the stage match its specification.
    fn check_parameters(stage: &dyn StageImpl, spec: &StageSpec) {
        let host = TestHost::new();
        let config = nurt_contracts::config::Config::default();
        let ctx = nurt_contracts::stage::CheckCtx::new(spec, &host, &config);
        for param in &spec.params {
            let companions = companions(&spec.name, &param.name);
            let wrong = testing::args(
                spec,
                &given(&companions, &param.name, Value::Map(Fields::new())),
            );
            let error = stage.check(&wrong, &ctx).unwrap_err();
            assert_eq!(error.code, ErrorCode::Type, "{}.{}", spec.name, param.name);
            assert!(
                error.message.contains(&format!("`{}`", param.name)),
                "{}",
                error.message
            );
            for sample in testing::samples(&param.ty) {
                let args = testing::args(spec, &given(&companions, &param.name, sample.clone()));
                let accepted = stage.check(&args, &ctx);
                assert!(
                    accepted.is_ok(),
                    "{}.{} rejects {sample:?}: {accepted:?}",
                    spec.name,
                    param.name
                );
            }
        }
    }

    /// Checks that registers one stage per log command.
    #[test]
    fn registers_one_stage_per_log_command() {
        let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
        register(&mut stages).unwrap();
        let names: Vec<String> = stages
            .iter()
            .map(|stage| stage.descriptor().command)
            .collect();
        assert_eq!(names, COMMANDS);
    }

    /// Covers the case: every stage matches its catalog signature.
    #[test]
    fn every_stage_matches_its_catalog_signature() {
        let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
        register(&mut stages).unwrap();
        let host = TestHost::new();
        let config = nurt_contracts::config::Config::default();
        for stage in &stages {
            let descriptor = stage.descriptor();
            let spec = testing::spec(&descriptor.command);
            assert!(spec.check().is_empty(), "{:?}", spec.check());
            assert_eq!(spec.input, [IoSpec::None], "{}", spec.name);
            assert!(descriptor.source);
            assert_eq!(descriptor.input, InputKinds::None);
            let reads = spec.effect == EffectKind::Read;
            assert_eq!(stage.as_read().is_some(), reads, "{}", spec.name);
            assert_eq!(stage.as_effect().is_some(), !reads, "{}", spec.name);

            let defaults = testing::args(&spec, &[]);
            let ctx = nurt_contracts::stage::CheckCtx::new(&spec, &host, &config);
            if let Err(error) = stage.check(&defaults, &ctx) {
                assert_eq!(error.code, ErrorCode::MissingParam, "{}", spec.name);
            }
            assert_eq!(
                parsed(&spec.name, &testing::absent(&spec)),
                parsed(&spec.name, &defaults),
                "{}: an absent argument and the catalog default differ",
                spec.name
            );
            check_parameters(stage.as_ref(), &spec);
        }
    }

    /// Covers the case: a stage without an argument entry fails.
    #[test]
    fn a_stage_without_an_argument_entry_fails() {
        let args = BoundArgs::new("log.status");
        let error = status::parse(&args).unwrap_err();
        assert_eq!(error.code, ErrorCode::StageFailed);
    }

    /// Covers the case: rejects operation numbers below one.
    #[test]
    fn rejects_operation_numbers_below_one() {
        let args = testing::call("redo", &[("id", Value::Int(0))]);
        assert_eq!(
            redo::parse(&args).unwrap_err().code,
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: resolves relative paths against the base option.
    #[test]
    fn resolves_relative_paths_against_the_base_option() {
        let env = testing::Env::new();
        let ctx = env.ctx_with("log.status", |options| {
            options.base = Some(nurt_testkit::paths::abs("/home/user"));
        });
        assert_eq!(
            super::resolve(&ctx, "docs").unwrap(),
            testing::path("/home/user/docs")
        );
        let ctx = env.ctx("log.status");
        let error = super::resolve(&ctx, "docs").unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
    }

    /// Covers the case: absolute paths ignore the base option and multibyte names are kept.
    #[test]
    fn absolute_paths_ignore_the_base_option_and_multibyte_names_are_kept() {
        let env = testing::Env::new();
        let ctx = env.ctx_with("log.status", |options| {
            options.base = Some(nurt_testkit::paths::abs("/home/użytkownik"));
        });
        assert_eq!(
            super::resolve(&ctx, "docs/zażółć.txt").unwrap(),
            testing::path("/home/użytkownik/docs/zażółć.txt")
        );
        assert_eq!(
            super::resolve(&ctx, "/srv/data").unwrap(),
            testing::path("/srv/data")
        );
        assert_eq!(super::resolve_opt(&ctx, None).unwrap(), None);
        assert_eq!(
            super::resolve_opt(&ctx, Some("/srv/data")).unwrap(),
            Some(testing::path("/srv/data"))
        );
        let relative_base = env.ctx_with("log.status", |options| {
            options.base = Some("relative".to_owned());
        });
        let error = super::resolve(&relative_base, "docs").unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
    }

    /// Covers the case: the session of the request is taken from its options.
    #[test]
    fn the_session_of_the_request_is_taken_from_its_options() {
        let env = testing::Env::new();
        let with = env.ctx("log.status");
        assert_eq!(
            super::session(&with).map(|session| session.0),
            Some("s1".to_owned())
        );
        let without = env.ctx_with("log.status", |options| options.session = None);
        assert_eq!(super::session(&without), None);
    }

    /// Checks that a context without a log store fails.
    #[test]
    fn a_context_without_a_log_store_fails() {
        let ctx = testing::bare_ctx("log.status");
        let error = super::store(&ctx).err().unwrap();
        assert_eq!(error.code, ErrorCode::StageFailed);
        assert!(error.message.contains("log store"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
