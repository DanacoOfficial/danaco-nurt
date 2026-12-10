// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::environment
// Responsibility:   Environment variables: the `environment` command.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Environment variables: the `environment` command.
//!
//! `scope: process` lists the environment of the console process as the
//! execution context reports it. On Windows `scope: user` and
//! `scope: machine` list the persistent variables of the account and of the
//! computer, stored in the registry keys returned by [`persistent_location`];
//! values of type `REG_EXPAND_SZ` are listed without expanding references.
//! Values are never masked. A value that is not valid UTF-8 is listed with
//! the invalid bytes replaced by U+FFFD and one `encoding_changed` note per
//! variable.
//!
//! Persistent variables are changed by `environment.set` and
//! `environment.unset` ([`EnvironmentChange`]): a registry value on Windows,
//! a line of a profile file or of `/etc/environment` on Linux and of
//! `~/.zshenv` on macOS, through the log, so `undo` restores them.

mod change;
#[cfg(any(windows, test))]
mod persistent;
#[cfg(test)]
mod tests;

use std::ffi::OsString;

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{ProviderKey, ProviderScheme};
use nurt_contracts::record::{EnvironmentScope, EnvironmentVariable};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, Value};
use regex::{Regex, RegexBuilder};

pub use self::change::EnvironmentChange;
use crate::registry::broadcast::{MACHINE_ENVIRONMENT, USER_ENVIRONMENT};

/// Name of the command.
pub(crate) const COMMAND: &str = "environment";
/// Parameter with the variable name or pattern.
pub(crate) const NAME: &str = "name";
/// Parameter with the scope.
pub(crate) const SCOPE: &str = "scope";
/// Scheme of the registry provider.
const REGISTRY_SCHEME: &str = "registry";
/// Hive of the persistent variables of the account.
const USER_HIVE: &str = "HKCU";
/// Hive of the persistent variables of the computer.
const MACHINE_HIVE: &str = "HKLM";
/// Profile files where persistent variables are set on Linux and macOS.
const PROFILE_FILES: [&str; 3] = ["~/.profile", "~/.bashrc", "~/.zshenv"];

/// Registry key that holds the persistent variables of `scope`; `None` for
/// the process scope.
///
/// The keys below the hive are those of the registry provider, which
/// broadcasts `WM_SETTINGCHANGE` after a write below them.
///
/// ```
/// use nurt_contracts::record::EnvironmentScope;
/// use nurt_sys::environment::persistent_location;
///
/// let key = persistent_location(EnvironmentScope::User).unwrap();
/// assert_eq!(key.segments, ["HKCU", "Environment"]);
/// assert!(persistent_location(EnvironmentScope::Process).is_none());
/// ```
/// The example shows the use of `persistent_location`.
#[must_use]
pub fn persistent_location(scope: EnvironmentScope) -> Option<ProviderKey> {
    let (hive, keys) = match scope {
        EnvironmentScope::User => (USER_HIVE, USER_ENVIRONMENT),
        EnvironmentScope::Machine => (MACHINE_HIVE, MACHINE_ENVIRONMENT),
        _ => return None,
    };
    Some(ProviderKey {
        scheme: ProviderScheme(REGISTRY_SCHEME.to_owned()),
        segments: std::iter::once(hive)
            .chain(keys.iter().copied())
            .map(str::to_owned)
            .collect(),
        value: None,
    })
}

/// The `environment` command.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_sys::environment::EnvironmentStage;
///
/// assert_eq!(EnvironmentStage::new().descriptor().command, "environment");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct EnvironmentStage;

impl EnvironmentStage {
    /// The command.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl StageImpl for EnvironmentStage {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        require_os(scope(args)?, ctx.host().info().os)?;
        NameFilter::from_args(args, ctx.host().info().os)?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for EnvironmentStage {
    /// Runs the command and returns the variables.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let os = ctx.host().info().os;
        let scope = scope(args)?;
        require_os(scope, os)?;
        let filter = NameFilter::from_args(args, os)?;
        let variables = match scope {
            EnvironmentScope::Process => process_variables(ctx, &filter),
            other => persistent_variables(other)?,
        };
        let records: Vec<Record> = variables
            .into_iter()
            .filter(|(name, _)| filter.matches(name))
            .map(|(name, value)| EnvironmentVariable { name, value, scope }.into())
            .collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// Returns the scope of the arguments.
fn scope(args: &BoundArgs) -> Result<EnvironmentScope> {
    match args.value(SCOPE) {
        None | Some(Value::Null) => Ok(EnvironmentScope::Process),
        Some(value) => value
            .as_str()
            .and_then(|text| text.parse().ok())
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::Type,
                    "`environment` expects `process`, `user` or `machine` for `scope`",
                )
            }),
    }
}

/// Checks that the scope is available on the system.
fn require_os(scope: EnvironmentScope, os: Os) -> Result<()> {
    if scope == EnvironmentScope::Process || os == Os::Windows {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::OsOnly,
        format!(
            "scope `{scope}` is read on windows only; persistent variables on this system are \
             set in profile files with `environment.set`"
        ),
    )
    .with_fix("environment scope: process")
    .with_help(COMMAND)
    .with_detail("profiles", serde_json::json!(PROFILE_FILES)))
}

/// Returns the variables of the process that match the filter.
fn process_variables(ctx: &ExecCtx, filter: &NameFilter) -> Vec<(String, String)> {
    ctx.host()
        .env_vars()
        .into_iter()
        .map(|(name, value)| (lossy(name), value))
        .filter(|(name, _)| filter.matches(name))
        .map(|(name, value)| {
            let value = value.into_string().unwrap_or_else(|raw| {
                ctx.note(NotableEntry {
                    path: Some(format!("env:/{name}")),
                    detail: Some(format!(
                        "the value of `{name}` is not valid UTF-8; invalid bytes were replaced"
                    )),
                    ..NotableEntry::new(Notable::EncodingChanged)
                });
                raw.to_string_lossy().into_owned()
            });
            (name, value)
        })
        .collect()
}

/// Converts the text to UTF-8, replacing invalid sequences.
fn lossy(text: OsString) -> String {
    text.into_string()
        .unwrap_or_else(|raw| raw.to_string_lossy().into_owned())
}

/// Returns the persistent variables of the scope.
#[cfg(windows)]
fn persistent_variables(scope: EnvironmentScope) -> Result<Vec<(String, String)>> {
    persistent::read_persistent(&crate::registry::RegistryProvider::system(), scope)
}

/// Reports that persistent variables are not supported on this system.
#[cfg(not(windows))]
fn persistent_variables(scope: EnvironmentScope) -> Result<Vec<(String, String)>> {
    require_os(scope, Os::Linux).map(|()| Vec::new())
}

/// Selection of variables by the `name` parameter.
#[derive(Debug, Clone)]
pub(crate) enum NameFilter {
    /// Every variable.
    All,
    /// The variable with this name; case-insensitive on Windows.
    Exact {
        /// Name.
        name: String,
        /// Names are compared regardless of case.
        ignore_case: bool,
    },
    /// Variables whose name matches the pattern.
    Pattern(Regex),
}

impl NameFilter {
    /// Filter from the `name` argument.
    ///
    /// # Errors
    ///
    /// Fails with `E_REGEX` for an invalid pattern and `E_TYPE` for a value
    /// that is neither text nor a pattern.
    pub(crate) fn from_args(args: &BoundArgs, os: Os) -> Result<Self> {
        match args.value(NAME) {
            None | Some(Value::Null) => Ok(Self::All),
            Some(Value::Text(name)) => Ok(Self::Exact {
                name: name.clone(),
                ignore_case: os == Os::Windows,
            }),
            Some(Value::Regex(pattern)) => RegexBuilder::new(&pattern.pattern)
                .case_insensitive(pattern.flags.case_insensitive)
                .multi_line(pattern.flags.multi_line)
                .dot_matches_new_line(pattern.flags.dot_matches_new_line)
                .ignore_whitespace(pattern.flags.extended)
                .build()
                .map(Self::Pattern)
                .map_err(|error| {
                    Error::new(
                        ErrorCode::Regex,
                        format!("invalid pattern for `name`: {error}"),
                    )
                }),
            Some(_) => Err(Error::new(
                ErrorCode::Type,
                "`environment` expects text or a pattern for `name`",
            )),
        }
    }

    /// Returns `true` when the variable `name` is selected.
    pub(crate) fn matches(&self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Exact {
                name: wanted,
                ignore_case: true,
            } => wanted.eq_ignore_ascii_case(name),
            Self::Exact { name: wanted, .. } => wanted == name,
            Self::Pattern(pattern) => pattern.is_match(name),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
