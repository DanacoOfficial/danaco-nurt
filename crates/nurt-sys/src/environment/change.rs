// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::environment::change
// Responsibility:   The commands `environment.set` and `environment.unset`: persistent variables of the account and of the machine.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `environment.set` and `environment.unset`: persistent
//! variables of the account (`scope: user`) and of the machine
//! (`scope: machine`).
//!
//! | System | `user` | `machine` |
//! |---|---|---|
//! | Windows | value of `HKCU\Environment` | value of `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment` |
//! | Linux | line `export NAME='value'` of `~/.profile` | line `NAME="value"` of `/etc/environment` |
//! | macOS | line `export NAME='value'` of `~/.zshenv` | not available |
//!
//! Every change is one target of the log, so `undo` restores the file or
//! the registry value. On Windows the registry provider announces the change
//! to the running programs with `WM_SETTINGCHANGE`. A variable of the running
//! session is set with `session env:`, which these commands do not touch.

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, ProviderKey, ProviderValue};
use nurt_contracts::log::{
    Expect, Mutation, MutationTx, TargetAction, TargetIndex, TargetPath, TargetSpec,
};
use nurt_contracts::record::{Change, ChangeAction, EffectStatus, EnvironmentScope};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};

use nurt_contracts::value::Value;

use super::{persistent_location, persistent_variables};
use crate::admin::effects::{effect_record, state_change, unchanged};

/// Name of the command that sets a variable.
pub(crate) const SET: &str = "environment.set";
/// Name of the command that removes a variable.
pub(crate) const UNSET: &str = "environment.unset";
/// Parameter with the name of the variable.
pub(crate) const NAME: &str = "name";
/// Parameter with the value of the variable.
pub(crate) const VALUE: &str = "value";
/// Parameter with the scope.
pub(crate) const SCOPE: &str = "scope";
/// Parameter that stores the value with references to other variables.
pub(crate) const EXPAND: &str = "expand";
/// File of the variables of the account on Linux.
const LINUX_PROFILE: &str = ".profile";
/// File of the variables of the account on macOS.
const MACOS_PROFILE: &str = ".zshenv";
/// File of the variables of the machine on Linux.
const MACHINE_FILE: &str = "/etc/environment";

/// The commands `environment.set` and `environment.unset`.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_sys::environment::EnvironmentChange;
///
/// assert_eq!(EnvironmentChange::set().descriptor().command, "environment.set");
/// assert_eq!(EnvironmentChange::unset().descriptor().command, "environment.unset");
/// ```
#[derive(Debug, Clone, Copy)]
pub struct EnvironmentChange {
    remove: bool,
}

impl EnvironmentChange {
    /// The command `environment.set`.
    #[must_use]
    pub fn set() -> Self {
        Self { remove: false }
    }

    /// The command `environment.unset`.
    #[must_use]
    pub fn unset() -> Self {
        Self { remove: true }
    }

    /// Returns the name of the command of the change.
    fn command(self) -> &'static str {
        if self.remove { UNSET } else { SET }
    }
}

/// The arguments of a call.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    name: String,
    value: Option<String>,
    scope: EnvironmentScope,
    expand: bool,
}

/// Format of a file of variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileStyle {
    /// `export NAME='value'`, read by a shell at login.
    Profile,
    /// `NAME="value"`, read by `pam_env`.
    Machine,
}

/// Where a variable is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// A value of the registry.
    Registry(ProviderKey),
    /// A line of a file.
    File { path: String, style: FileStyle },
}

/// State of the plan that `apply` carries out.
struct Planned {
    spec: TargetSpec,
    mutation: Mutation,
    target: String,
    before: Option<String>,
    after: Option<String>,
}

/// Builds the request from the arguments.
fn request(args: &BoundArgs, remove: bool) -> Result<Request> {
    let command = if remove { UNSET } else { SET };
    let name = args
        .text(NAME)?
        .ok_or_else(|| Error::new(ErrorCode::MissingParam, format!("`{command}` needs `name`")))?
        .to_owned();
    let value = if remove {
        None
    } else {
        Some(
            args.text(VALUE)?
                .ok_or_else(|| {
                    Error::new(
                        ErrorCode::MissingParam,
                        format!("`{command}` needs `value`"),
                    )
                })?
                .to_owned(),
        )
    };
    let scope = match args.value(SCOPE) {
        None | Some(Value::Null) => EnvironmentScope::User,
        Some(given) => given
            .as_str()
            .and_then(|text| text.parse().ok())
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    format!("`{command}` expects `user` or `machine` for `scope`"),
                )
            })?,
    };
    if scope == EnvironmentScope::Process {
        let fix = match &value {
            Some(value) => format!("session env: {{\"{name}\": {}}}", quoted(value)),
            None => format!("session env: {{\"{name}\": null}}"),
        };
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!(
                "`{command}` changes persistent variables; a variable of the running session is set with `session env:`"
            ),
        )
        .with_fix(fix)
        .with_help(command));
    }
    if name.is_empty() || name.contains(['=', '\0']) || name.chars().any(char::is_control) {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`{name}` cannot be the name of a variable"),
        )
        .with_found(name));
    }
    if value.as_deref().is_some_and(|value| value.contains('\0')) {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!("the value of `{name}` holds a NUL character"),
        ));
    }
    let expand = args.bool(EXPAND)?.unwrap_or(false);
    Ok(Request {
        name,
        value,
        scope,
        expand,
    })
}

/// Returns the text in double quotes.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Where the variable of `request` is kept on `os`.
fn place_of(request: &Request, os: Os, home: &std::path::Path, command: &str) -> Result<Place> {
    let unsupported = |reason: &str| {
        Error::new(ErrorCode::OsOnly, format!("`{command}`: {reason}")).with_help(command)
    };
    match (os, request.scope) {
        (Os::Windows, scope) => {
            let mut key = persistent_location(scope)
                .ok_or_else(|| unsupported("the scope `process` has no persistent variables"))?;
            key.value = Some(request.name.clone());
            Ok(Place::Registry(key))
        }
        (Os::Linux | Os::Macos, EnvironmentScope::User) => {
            if !is_identifier(&request.name) {
                return Err(Error::new(
                    ErrorCode::InvalidValue,
                    format!(
                        "`{}` is not the name of a variable of a shell: letters, digits and `_`, not starting with a digit",
                        request.name
                    ),
                )
                .with_found(request.name.clone()));
            }
            let file = if os == Os::Macos {
                MACOS_PROFILE
            } else {
                LINUX_PROFILE
            };
            Ok(Place::File {
                path: home.join(file).to_string_lossy().into_owned(),
                style: FileStyle::Profile,
            })
        }
        (Os::Linux, _) => {
            if !is_identifier(&request.name) {
                return Err(Error::new(
                    ErrorCode::InvalidValue,
                    format!(
                        "`{}` is not the name of a variable of the machine",
                        request.name
                    ),
                ));
            }
            Ok(Place::File {
                path: MACHINE_FILE.to_owned(),
                style: FileStyle::Machine,
            })
        }
        _ => Err(unsupported(
            "persistent variables of the machine are kept in a file of Linux and in the registry of Windows; use `scope: user` on this system",
        )),
    }
}

/// Reports whether the name is an identifier.
fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// Whether `line` sets the variable `name` in a file of the style.
fn declares(line: &str, style: FileStyle, name: &str) -> bool {
    let line = line.trim_start();
    let line = match style {
        FileStyle::Profile => line
            .strip_prefix("export")
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .map_or(line, str::trim_start),
        FileStyle::Machine => line,
    };
    line.strip_prefix(name)
        .is_some_and(|rest| rest.starts_with('='))
}

/// The line that sets `name` to `value`, or the reason it cannot be written.
fn render(style: FileStyle, name: &str, value: &str) -> Result<String> {
    match style {
        FileStyle::Profile => Ok(format!("export {name}='{}'", value.replace('\'', "'\\''"))),
        FileStyle::Machine => {
            if value.contains(['"', '\\', '\n', '\r']) {
                return Err(Error::new(
                    ErrorCode::InvalidValue,
                    format!(
                        "the value of `{name}` holds a quote, a backslash or a line break, which `{MACHINE_FILE}` cannot hold"
                    ),
                ));
            }
            Ok(format!("{name}=\"{value}\""))
        }
    }
}

/// The text of the file after the change: the first line of the variable
/// becomes the new line (or disappears for `None`), the other lines of the
/// variable disappear, and a new variable is added at the end.
fn edited(old: &str, style: FileStyle, name: &str, value: Option<&str>) -> Result<String> {
    let line = value.map(|value| render(style, name, value)).transpose()?;
    let mut lines: Vec<String> = Vec::new();
    let mut placed = false;
    for existing in old.lines() {
        if declares(existing, style, name) {
            if let (Some(line), false) = (&line, placed) {
                lines.push(line.clone());
                placed = true;
            }
            continue;
        }
        lines.push(existing.to_owned());
    }
    if let (Some(line), false) = (line, placed) {
        lines.push(line);
    }
    let mut text = lines.join("\n");
    if !lines.is_empty() {
        text.push('\n');
    }
    Ok(text)
}

/// The text a line of the file sets for `name`, for the report.
fn current_in_file(old: &str, style: FileStyle, name: &str) -> Option<String> {
    old.lines()
        .find(|line| declares(line, style, name))
        .map(|line| line.trim().to_owned())
}

impl StageImpl for EnvironmentChange {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command().to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let wanted = request(args, self.remove)?;
        let info = ctx.host().info();
        place_of(&wanted, info.os, &info.home, self.command())?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for EnvironmentChange {
    /// Plans the change of the variable.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let wanted = request(args, self.remove)?;
        let info = ctx.host().info();
        let place = place_of(&wanted, info.os, &info.home, self.command())?;
        let mut plan = EffectPlan::new();
        let planned = match place {
            Place::Registry(key) => self.plan_registry(&wanted, key, &mut plan)?,
            Place::File { path, style } => self.plan_file(&wanted, &path, style, &mut plan)?,
        };
        Ok(match planned {
            Some(planned) => plan.with_state(planned),
            None => plan,
        })
    }

    /// Applies the planned change of the variable.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let mut outcome = EffectOutcome::new(StageOutput::none());
        let Some(planned) = plan.take_state::<Planned>() else {
            outcome.notable = plan.notable;
            return Ok(outcome);
        };
        ctx.checkpoint()?;
        let kept = tx.preserve(std::slice::from_ref(&planned.spec))?;
        let index = kept
            .first()
            .map_or(TargetIndex(0), |preserved| preserved.index);
        tx.apply(index, planned.mutation)?;
        outcome.changes = plan.changes;
        outcome.notable = plan.notable;
        outcome.output = StageOutput::records(RecordStream::from_records(vec![effect_record(
            self.command(),
            &planned.target,
            EffectStatus::Ok,
            planned.before.as_deref(),
            planned.after.as_deref(),
        )]));
        Ok(outcome)
    }
}

impl EnvironmentChange {
    /// Plans the change of a registry value; `None` when nothing changes.
    fn plan_registry(
        self,
        wanted: &Request,
        key: ProviderKey,
        plan: &mut EffectPlan,
    ) -> Result<Option<Planned>> {
        let target = format!("registry:/{}/{}", key.segments.join("/"), wanted.name);
        let existing = persistent_variables(wanted.scope)?
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&wanted.name))
            .map(|(_, value)| value);
        let (action, mutation, after) = match &wanted.value {
            Some(value) => {
                if existing.as_deref() == Some(value.as_str()) && !wanted.expand {
                    plan.notable
                        .push(unchanged(&target, "the variable already has this value"));
                    return Ok(None);
                }
                let stored = if wanted.expand {
                    ProviderValue::ExpandableText(value.clone())
                } else {
                    ProviderValue::Text(value.clone())
                };
                (
                    TargetAction::Modify,
                    Mutation::ProviderSet(stored),
                    Some(value.clone()),
                )
            }
            None => {
                if existing.is_none() {
                    plan.notable
                        .push(unchanged(&target, "the variable is not set"));
                    return Ok(None);
                }
                (TargetAction::Delete, Mutation::ProviderRemove, None)
            }
        };
        plan.changes
            .push(state_change(&target, existing.as_deref(), after.as_deref()));
        plan.preview.push(effect_record(
            self.command(),
            &target,
            EffectStatus::Planned,
            existing.as_deref(),
            after.as_deref(),
        ));
        Ok(Some(Planned {
            spec: TargetSpec {
                path: TargetPath::Provider(key),
                action,
                expect: Expect::Unchecked,
                size_hint: None,
            },
            mutation,
            target,
            before: existing,
            after,
        }))
    }

    /// Plans the change of a file of variables; `None` when nothing changes.
    fn plan_file(
        self,
        wanted: &Request,
        path: &str,
        style: FileStyle,
        plan: &mut EffectPlan,
    ) -> Result<Option<Planned>> {
        let old = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => {
                return Err(Error::new(
                    ErrorCode::Io,
                    format!("`{path}` could not be read: {error}"),
                ));
            }
        };
        let new = edited(&old, style, &wanted.name, wanted.value.as_deref())?;
        if new.trim_end_matches('\n') == old.trim_end_matches('\n') {
            plan.notable.push(unchanged(
                path,
                if wanted.value.is_some() {
                    "the variable already has this value"
                } else {
                    "the variable is not set"
                },
            ));
            return Ok(None);
        }
        let absolute = AbsPath::new(path)
            .map_err(|error| Error::new(ErrorCode::StageFailed, error.to_string()))?;
        let before = current_in_file(&old, style, &wanted.name);
        let after = wanted
            .value
            .as_ref()
            .map(|value| render(style, &wanted.name, value))
            .transpose()?;
        plan.changes
            .push(Change::new(path.to_owned(), ChangeAction::Modify));
        plan.preview.push(effect_record(
            self.command(),
            path,
            EffectStatus::Planned,
            before.as_deref(),
            after.as_deref(),
        ));
        Ok(Some(Planned {
            spec: TargetSpec {
                path: TargetPath::Fs(absolute),
                action: TargetAction::Modify,
                expect: Expect::Unchecked,
                size_hint: u64::try_from(old.len()).ok(),
            },
            mutation: Mutation::WriteBytes(new.into_bytes()),
            target: path.to_owned(),
            before,
            after,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{FileStyle, declares, edited, is_identifier, render};

    /// Covers the case: environment set edits the profile.
    #[test]
    fn environment_set_edits_the_profile() {
        let old = "# profile\nexport PATH=\"$PATH:/opt/bin\"\n";
        let new = edited(old, FileStyle::Profile, "CI", Some("1")).unwrap();
        assert_eq!(
            new,
            "# profile\nexport PATH=\"$PATH:/opt/bin\"\nexport CI='1'\n"
        );
        let again = edited(&new, FileStyle::Profile, "CI", Some("2")).unwrap();
        assert_eq!(
            again,
            "# profile\nexport PATH=\"$PATH:/opt/bin\"\nexport CI='2'\n"
        );
    }

    /// Covers the case: environment unset removes every line of the variable.
    #[test]
    fn environment_unset_removes_every_line_of_the_variable() {
        let old = "export A=1\nB=2\nexport  A='3'\nexport AB=4\n";
        let new = edited(old, FileStyle::Profile, "A", None).unwrap();
        assert_eq!(new, "B=2\nexport AB=4\n");
        assert_eq!(edited(&new, FileStyle::Profile, "A", None).unwrap(), new);
    }

    /// Covers the case: environment set quotes a single quote of the value.
    #[test]
    fn environment_set_quotes_a_single_quote_of_the_value() {
        let new = edited("", FileStyle::Profile, "NOTE", Some("it's")).unwrap();
        assert_eq!(new, "export NOTE='it'\\''s'\n");
    }

    /// Covers the case: environment set writes the machine file in the pam format.
    #[test]
    fn environment_set_writes_the_machine_file_in_the_pam_format() {
        let old = "PATH=\"/usr/bin\"\nLANG=en_US.UTF-8\n";
        let new = edited(old, FileStyle::Machine, "LANG", Some("pl_PL.UTF-8")).unwrap();
        assert_eq!(new, "PATH=\"/usr/bin\"\nLANG=\"pl_PL.UTF-8\"\n");
        assert!(render(FileStyle::Machine, "X", "a\"b").is_err());
        assert!(render(FileStyle::Machine, "X", "a\nb").is_err());
    }

    /// Covers the case: a name is matched whole.
    #[test]
    fn a_name_is_matched_whole() {
        assert!(declares("export CI=1", FileStyle::Profile, "CI"));
        assert!(declares("CI=1", FileStyle::Profile, "CI"));
        assert!(!declares("export CI2=1", FileStyle::Profile, "CI"));
        assert!(!declares("# export CI=1", FileStyle::Profile, "CI"));
        assert!(!declares("export CI=1", FileStyle::Machine, "CI"));
    }

    /// Covers the case: names of shell variables are identifiers.
    #[test]
    fn names_of_shell_variables_are_identifiers() {
        assert!(is_identifier("CI"));
        assert!(is_identifier("_x1"));
        assert!(!is_identifier("1x"));
        assert!(!is_identifier("A-B"));
        assert!(!is_identifier(""));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
