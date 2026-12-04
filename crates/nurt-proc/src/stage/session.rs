// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::session
// Responsibility:   The `session` command: base directory, environment and virtual environment of a session.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `session` command: base directory, environment and virtual
//! environment of a session.
//!
//! Without parameters the command shows the state. The state is kept in the
//! state directory and read by the engine (`base`) and by `run` (`env`,
//! `venv`); it does not pass to other sessions and does not enter the
//! journal. The result names the variables but never shows their values.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::session_state::{self, SessionLimits, SessionState, parse_umask};

/// Stages of the session group.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Session)]
}

/// The `session` command.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Session;

impl StageImpl for Session {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "session".to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        path_of(args, "base")?;
        path_of(args, "venv")?;
        names(args)?;
        args.bool("reset")?;
        limits_of(args, SessionLimits::default())?;
        Ok(StaticInfo::default())
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Session {
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let state_dir = ctx.state_dir().ok_or_else(|| {
            Error::new(
                ErrorCode::Config,
                "the state of a session needs a state directory; configure the state directory of the engine",
            )
        })?;
        let id = ctx.options().session.as_deref().ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                "`session` needs a session; give the call parameter `session`",
            )
        })?;
        let mut state = session_state::load(state_dir, id);
        let mut changed = false;
        if args.bool("reset")?.unwrap_or(false) {
            changed = !state.is_empty();
            state = SessionState::default();
        }
        if let Some(base) = path_of(args, "base")? {
            state.base = Some(directory(ctx, "base", &base)?);
            changed = true;
        }
        if let Some(venv) = path_of(args, "venv")? {
            state.venv = Some(directory(ctx, "venv", &venv)?);
            changed = true;
        }
        for (name, value) in names(args)? {
            state.env.insert(name, value);
            changed = true;
        }
        let limits = limits_of(args, state.limits)?;
        if limits != state.limits {
            if ctx.host().info().os == Os::Windows {
                reject_unix_limits(&limits)?;
            }
            state.limits = limits;
            changed = true;
        }
        if changed {
            session_state::store(state_dir, id, &state)?;
        }
        Ok(StageOutput::records(RecordStream::once(record(
            id, &state, changed,
        ))))
    }
}

/// Result of the command: the session, the base, the names of the variables
/// and the virtual environment; values of variables are not part of it.
fn record(id: &str, state: &SessionState, changed: bool) -> Record {
    let text = |value: &Option<String>| value.clone().map_or(Value::Null, Value::Text);
    let names = state
        .env
        .iter()
        .map(|(name, value)| {
            Value::Text(if value.is_some() {
                name.clone()
            } else {
                format!("-{name}")
            })
        })
        .collect();
    Record::new(RecordKind::Map)
        .with("session", Value::Text(id.to_owned()))
        .with("base", text(&state.base))
        .with("env_keys", Value::List(names))
        .with("venv", text(&state.venv))
        .with("limits", limit_list(&state.limits))
        .with("changed", Value::Bool(changed))
}

/// The limits of the state with the values the call gives; a parameter that
/// the call does not give keeps its value.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value of another type and `E_INVALID_VALUE` for
/// a value out of range.
fn limits_of(args: &BoundArgs, current: SessionLimits) -> Result<SessionLimits> {
    let mut limits = current;
    match args.value("umask") {
        None | Some(Value::Null) => {}
        Some(Value::Int(number)) => limits.umask = Some(umask_of(&number.to_string())?),
        Some(Value::Text(text) | Value::Enum(text)) => limits.umask = Some(umask_of(text)?),
        Some(other) => return Err(wrong("umask", "text or int", other)),
    }
    for (name, slot) in [
        ("max_open_files", &mut limits.max_open_files),
        ("max_processes", &mut limits.max_processes),
    ] {
        match args.value(name) {
            None | Some(Value::Null) => {}
            Some(Value::Int(number)) => {
                *slot = Some(
                    u64::try_from(*number)
                        .ok()
                        .filter(|count| *count > 0)
                        .ok_or_else(|| out_of_range(name, "must be 1 or more"))?,
                );
            }
            Some(other) => return Err(wrong(name, "int", other)),
        }
    }
    match args.value("max_cpu") {
        None | Some(Value::Null) => {}
        Some(Value::Duration(duration)) => {
            let limit = duration
                .to_std()
                .filter(|limit| !limit.is_zero())
                .ok_or_else(|| out_of_range("max_cpu", "must be a positive duration"))?;
            let seconds = limit.as_secs() + u64::from(limit.subsec_nanos() > 0);
            limits.max_cpu_seconds = Some(seconds);
        }
        Some(other) => return Err(wrong("max_cpu", "duration", other)),
    }
    for (name, slot) in [
        ("max_file_size", &mut limits.max_file_size),
        ("max_stack", &mut limits.max_stack),
        ("max_memory", &mut limits.max_memory),
    ] {
        match args.value(name) {
            None | Some(Value::Null) => {}
            Some(Value::Size(size)) => *slot = Some(size.bytes()),
            Some(other) => return Err(wrong(name, "size", other)),
        }
    }
    match args.value("core_dump") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(flag)) => limits.core_dump = Some(*flag),
        Some(other) => return Err(wrong("core_dump", "bool", other)),
    }
    match args.value("priority") {
        None | Some(Value::Null) => {}
        Some(Value::Int(number)) => {
            limits.niceness = Some(
                i8::try_from(*number)
                    .ok()
                    .filter(|niceness| (-20..=19).contains(niceness))
                    .ok_or_else(|| out_of_range("priority", "a niceness is from -20 to 19"))?,
            );
        }
        Some(Value::Enum(name) | Value::Text(name)) => {
            limits.niceness = Some(match name.as_str() {
                "low" => LOW_NICENESS,
                "normal" => 0,
                "high" => HIGH_NICENESS,
                _ => {
                    return Err(out_of_range(
                        "priority",
                        "must be low, normal, high or a niceness from -20 to 19",
                    ));
                }
            });
        }
        Some(other) => return Err(wrong("priority", "text or int", other)),
    }
    Ok(limits)
}

/// Niceness of the priority `low`, as `run` gives it on Unix systems.
const LOW_NICENESS: i8 = 10;
/// Niceness of the priority `high`, as `run` gives it on Unix systems.
const HIGH_NICENESS: i8 = -5;

/// Mask of octal digits.
fn umask_of(text: &str) -> Result<u32> {
    parse_umask(text).ok_or_else(|| out_of_range("umask", "must be octal digits from 000 to 777"))
}

/// Windows has no mask, no limit of open files, of the size of a file and of
/// the stack; the session cannot keep them there.
///
/// # Errors
///
/// Fails with `E_OS_ONLY` for such a limit.
fn reject_unix_limits(limits: &SessionLimits) -> Result<()> {
    for (name, set) in [
        ("umask", limits.umask.is_some()),
        ("max_open_files", limits.max_open_files.is_some()),
        ("max_file_size", limits.max_file_size.is_some()),
        ("max_stack", limits.max_stack.is_some()),
    ] {
        if set {
            return Err(Error::new(
                ErrorCode::OsOnly,
                format!("`{name}` has no equivalent on Windows"),
            )
            .with_found(name));
        }
    }
    Ok(())
}

/// The limits that are set, as `name=value` texts.
fn limit_list(limits: &SessionLimits) -> Value {
    let mut items = Vec::new();
    if let Some(mask) = limits.umask {
        items.push(format!("umask={mask:03o}"));
    }
    for (name, value) in [
        ("max_open_files", limits.max_open_files),
        ("max_processes", limits.max_processes),
        ("max_file_size", limits.max_file_size),
        ("max_stack", limits.max_stack),
        ("max_memory", limits.max_memory),
    ] {
        if let Some(value) = value {
            items.push(format!("{name}={value}"));
        }
    }
    if let Some(seconds) = limits.max_cpu_seconds {
        items.push(format!("max_cpu={seconds}s"));
    }
    if limits.core_dump == Some(false) {
        items.push("core_dump=false".to_owned());
    }
    if let Some(niceness) = limits.niceness {
        items.push(format!("priority={niceness}"));
    }
    Value::List(items.into_iter().map(Value::Text).collect())
}

fn wrong(name: &str, expected: &str, found: &Value) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "`session` expects {expected} for `{name}`, not {}",
            found.type_name()
        ),
    )
}

fn out_of_range(name: &str, reason: &str) -> Error {
    Error::new(ErrorCode::InvalidValue, format!("`{name}` {reason}"))
}

/// Text of the path parameter `name`, `None` when absent.
fn path_of(args: &BoundArgs, name: &str) -> Result<Option<String>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Path(text) | Value::Text(text)) => Ok(Some(text.clone())),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`session` expects a path for `{name}`, not {}",
                other.type_name()
            ),
        )),
    }
}

/// Variables of `env` with their values; an empty value, `null` or an empty
/// text, removes the variable from the programs of the session.
fn names(args: &BoundArgs) -> Result<Vec<(String, Option<String>)>> {
    let fields = match args.value("env") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Map(fields)) => fields,
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`session` expects map<text> for `env`, not {}",
                    other.type_name()
                ),
            ));
        }
    };
    let mut variables = Vec::with_capacity(fields.len());
    for (name, value) in fields {
        if name.is_empty() || name.contains(['=', '\0']) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!("`env` names a variable `{name}` that cannot exist; a name has no `=`"),
            )
            .with_found(name.clone()));
        }
        let value = match value {
            Value::Null => None,
            Value::Text(text) | Value::Enum(text) | Value::Path(text) if text.is_empty() => None,
            Value::Text(text) | Value::Enum(text) | Value::Path(text) => Some(text.clone()),
            Value::Int(number) => Some(number.to_string()),
            Value::Bool(flag) => Some(flag.to_string()),
            other => {
                return Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`env` expects text values or null, `{name}` is {}",
                        other.type_name()
                    ),
                ));
            }
        };
        variables.push((name.clone(), value));
    }
    Ok(variables)
}

/// Absolute existing directory named by `text`; a relative path is taken
/// against the call parameter `base`.
fn directory(ctx: &ExecCtx, name: &str, text: &str) -> Result<String> {
    let given = PathBuf::from(text);
    let full: PathBuf = if given.is_absolute() {
        given
    } else if let Some(base) = ctx.options().base.as_deref() {
        Path::new(base).join(given)
    } else {
        return Err(Error::new(
            ErrorCode::PathRelative,
            format!(
                "`{name}` is the relative path {text}; give an absolute path or the call parameter `base`"
            ),
        ));
    };
    if !full.is_dir() {
        return Err(Error::new(
            ErrorCode::NotFound,
            format!("`{name}` {} is not a directory", full.display()),
        )
        .with_found(full.to_string_lossy().into_owned()));
    }
    Ok(full.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use nurt_contracts::envelope::RequestOptions;
    use nurt_contracts::stage::ArgValue;

    use super::*;
    use crate::spawn::testing::{TestClock, TestHost};

    fn ctx(state: &Path, session: Option<&str>) -> ExecCtx {
        let options = RequestOptions {
            session: session.map(str::to_owned),
            ..RequestOptions::default()
        };
        ExecCtx::builder(Arc::new(TestClock::new()), Arc::new(TestHost::current(&[])))
            .state_dir(state.to_path_buf())
            .options(Arc::new(options))
            .build()
    }

    fn call(ctx: &ExecCtx, items: Vec<(&str, Value)>) -> Result<Record> {
        let mut args = BoundArgs::new("session");
        for (name, value) in items {
            args.insert(name, ArgValue::Value(value), false);
        }
        let output = Session.execute(&args, StageInput::none(), ctx)?;
        let mut records = StageInput::from(output).into_records()?;
        Ok(records.next().unwrap().unwrap())
    }

    fn path(dir: &Path) -> Value {
        Value::Path(dir.to_string_lossy().into_owned())
    }

    fn env(items: &[(&str, Value)]) -> Value {
        Value::Map(
            items
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
        )
    }

    #[test]
    fn without_parameters_the_command_shows_the_state_and_changes_nothing() {
        let state = tempfile::tempdir().unwrap();
        let ctx = ctx(state.path(), Some("s-1"));
        let shown = call(&ctx, Vec::new()).unwrap();
        assert_eq!(shown.get("changed"), Some(&Value::Bool(false)));
        assert_eq!(shown.get("base"), Some(&Value::Null));
        assert!(!session_state::path(state.path(), "s-1").exists());
    }

    #[test]
    fn the_parameters_set_the_state_and_the_result_names_no_value() {
        let state = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let venv = tempfile::tempdir().unwrap();
        let ctx = ctx(state.path(), Some("s-1"));
        let record = call(
            &ctx,
            vec![
                ("base", path(work.path())),
                ("venv", path(venv.path())),
                (
                    "env",
                    env(&[
                        ("TOKEN", Value::Text("s3cret".to_owned())),
                        ("GONE", Value::Text(String::new())),
                    ]),
                ),
            ],
        )
        .unwrap();
        assert_eq!(record.get("changed"), Some(&Value::Bool(true)));
        assert_eq!(
            record.get("env_keys"),
            Some(&Value::List(vec![
                Value::Text("-GONE".to_owned()),
                Value::Text("TOKEN".to_owned()),
            ]))
        );
        assert!(!format!("{record:?}").contains("s3cret"));
        let kept = session_state::load(state.path(), "s-1");
        assert_eq!(kept.base.as_deref(), Some(work.path().to_str().unwrap()));
        assert_eq!(kept.venv.as_deref(), Some(venv.path().to_str().unwrap()));
        assert_eq!(kept.env["TOKEN"].as_deref(), Some("s3cret"));
        assert_eq!(kept.env["GONE"], None);
        let again = call(&ctx, Vec::new()).unwrap();
        assert_eq!(again.get("changed"), Some(&Value::Bool(false)));
        assert_eq!(again.get("base"), record.get("base"));
    }

    #[test]
    fn a_later_call_adds_to_the_state_and_reset_clears_it() {
        let state = tempfile::tempdir().unwrap();
        let ctx = ctx(state.path(), Some("s-1"));
        call(
            &ctx,
            vec![("env", env(&[("A", Value::Text("1".to_owned()))]))],
        )
        .unwrap();
        call(
            &ctx,
            vec![("env", env(&[("B", Value::Text("2".to_owned()))]))],
        )
        .unwrap();
        let kept = session_state::load(state.path(), "s-1");
        assert_eq!(kept.env.len(), 2);
        let cleared = call(&ctx, vec![("reset", Value::Bool(true))]).unwrap();
        assert_eq!(cleared.get("changed"), Some(&Value::Bool(true)));
        assert!(session_state::load(state.path(), "s-1").is_empty());
        assert!(!session_state::path(state.path(), "s-1").exists());
    }

    #[test]
    fn the_state_of_a_session_does_not_reach_another_session() {
        let state = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        call(
            &ctx(state.path(), Some("s-1")),
            vec![("base", path(work.path()))],
        )
        .unwrap();
        let other = call(&ctx(state.path(), Some("s-2")), Vec::new()).unwrap();
        assert_eq!(other.get("base"), Some(&Value::Null));
    }

    #[test]
    fn a_missing_session_directory_or_name_is_refused() {
        let state = tempfile::tempdir().unwrap();
        let ctx = ctx(state.path(), Some("s-1"));
        let missing = state.path().join("missing");
        assert_eq!(
            call(&ctx, vec![("base", path(&missing))])
                .unwrap_err()
                .code(),
            ErrorCode::NotFound
        );
        assert_eq!(
            call(&ctx, vec![("venv", Value::Path("relative".to_owned()))])
                .unwrap_err()
                .code(),
            ErrorCode::PathRelative
        );
        assert_eq!(
            call(
                &ctx,
                vec![("env", env(&[("A=B", Value::Text("1".to_owned()))]))]
            )
            .unwrap_err()
            .code(),
            ErrorCode::InvalidValue
        );
        let no_session = self::ctx(state.path(), None);
        assert_eq!(
            call(&no_session, Vec::new()).unwrap_err().code(),
            ErrorCode::MissingParam
        );
    }

    #[test]
    fn the_descriptor_makes_session_a_source_without_input() {
        let descriptor = Session.descriptor();
        assert_eq!(descriptor.command, "session");
        assert!(descriptor.source);
        assert_eq!(descriptor.input, InputKinds::None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
