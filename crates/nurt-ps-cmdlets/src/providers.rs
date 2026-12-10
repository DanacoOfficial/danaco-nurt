// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::providers
// Responsibility:   Providers of the session: path parsing and the items of the Environment, Variable, Function and Alias providers.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Providers of the session.
//!
//! A path written in a script belongs to a provider: the file system
//! (`/tmp/a`, `C:\a`, `Microsoft.PowerShell.Core\FileSystem::/tmp`), the
//! environment (`Env:PATH`), the variables (`Variable:x`), the functions
//! (`Function:f`), the aliases (`Alias:ls`) or the registry (`HKLM:\SOFTWARE`,
//! `HKCU:\Software`). [`parse_path`] finds the provider and the path inside
//! it. The file system and the registry reach the system through the Nurt
//! engine (the registry as `registry:/HKLM/…` paths); the other providers
//! work on the state of the session. The `Certificate` provider is not
//! available.

use nurt_ps_runtime::cmdlet::CommandKind;
use nurt_ps_runtime::{CmdletContext, Platform, RuntimeError, Value};

use crate::support::unsupported;
use crate::values::{custom_typed, wildcard_match};

/// A provider of the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    /// `FileSystem`.
    FileSystem,
    /// `Environment` (`Env:`).
    Environment,
    /// `Variable` (`Variable:`).
    Variable,
    /// `Function` (`Function:`).
    Function,
    /// `Alias` (`Alias:`).
    Alias,
    /// `Registry` (`HKLM:`, `HKCU:`), Windows only.
    Registry,
    /// `Certificate` (`Cert:`), not available.
    Certificate,
}

impl ProviderKind {
    /// Short name: `FileSystem`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            ProviderKind::FileSystem => "FileSystem",
            ProviderKind::Environment => "Environment",
            ProviderKind::Variable => "Variable",
            ProviderKind::Function => "Function",
            ProviderKind::Alias => "Alias",
            ProviderKind::Registry => "Registry",
            ProviderKind::Certificate => "Certificate",
        }
    }

    /// Name with the module: `Microsoft.PowerShell.Core\FileSystem`.
    #[must_use]
    pub fn qualified_name(self) -> String {
        match self {
            ProviderKind::Certificate => "Microsoft.PowerShell.Security\\Certificate".to_owned(),
            other => format!("Microsoft.PowerShell.Core\\{}", other.name()),
        }
    }

    /// The provider named `name`, without regard to case.
    #[must_use]
    pub fn from_name(name: &str) -> Option<ProviderKind> {
        let all = [
            ProviderKind::FileSystem,
            ProviderKind::Environment,
            ProviderKind::Variable,
            ProviderKind::Function,
            ProviderKind::Alias,
            ProviderKind::Registry,
            ProviderKind::Certificate,
        ];
        all.into_iter()
            .find(|kind| kind.name().eq_ignore_ascii_case(name))
    }

    /// The drive names the provider has by default.
    #[must_use]
    pub fn default_drives(self) -> &'static [&'static str] {
        match self {
            ProviderKind::FileSystem => &["/"],
            ProviderKind::Environment => &["Env"],
            ProviderKind::Variable => &["Variable"],
            ProviderKind::Function => &["Function"],
            ProviderKind::Alias => &["Alias"],
            ProviderKind::Registry => &["HKLM", "HKCU"],
            ProviderKind::Certificate => &["Cert"],
        }
    }

    /// Whether the provider has items that are containers of other items.
    #[must_use]
    pub fn hierarchical(self) -> bool {
        matches!(self, ProviderKind::FileSystem | ProviderKind::Registry)
    }
}

/// A path split into its provider, drive and the path inside the drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsPath {
    /// The provider.
    pub provider: ProviderKind,
    /// The drive name, empty for a file system path without a drive.
    pub drive: String,
    /// For the file system the absolute path; for the others the path
    /// inside the drive without a leading separator.
    pub path: String,
    /// The text as the script wrote it.
    pub original: String,
}

/// Returns whether the character can be a part of a drive name.
fn drive_name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '.' || character == '-'
}

/// Returns the kind of the built-in provider of the drive.
fn builtin_drive(name: &str) -> Option<ProviderKind> {
    match name.to_ascii_lowercase().as_str() {
        "env" => Some(ProviderKind::Environment),
        "variable" => Some(ProviderKind::Variable),
        "function" => Some(ProviderKind::Function),
        "alias" => Some(ProviderKind::Alias),
        "hklm" | "hkcu" => Some(ProviderKind::Registry),
        "cert" => Some(ProviderKind::Certificate),
        _ => None,
    }
}

/// Returns the rest of the path without the leading separators.
fn inner(rest: &str) -> String {
    rest.trim_start_matches(['/', '\\']).to_owned()
}

/// Returns the registry root of the name.
fn registry_root(name: &str) -> String {
    match name.to_ascii_uppercase().as_str() {
        "HKEY_LOCAL_MACHINE" => "HKLM".to_owned(),
        "HKEY_CURRENT_USER" => "HKCU".to_owned(),
        "HKEY_CLASSES_ROOT" => "HKCR".to_owned(),
        "HKEY_USERS" => "HKU".to_owned(),
        "HKEY_CURRENT_CONFIG" => "HKCC".to_owned(),
        other => other.to_owned(),
    }
}

/// Builds the file system path of the text.
fn file_system(cx: &mut dyn CmdletContext, original: &str, text: &str) -> PsPath {
    PsPath {
        provider: ProviderKind::FileSystem,
        drive: String::new(),
        path: cx.resolve_path(text).to_string_lossy().into_owned(),
        original: original.to_owned(),
    }
}

/// Finds the provider of a path and the path inside it.
///
/// Relative file system paths are resolved against the location of the
/// session and a leading `~` is expanded.
pub fn parse_path(cx: &mut dyn CmdletContext, text: &str) -> PsPath {
    if let Some(index) = text.find("::") {
        let prefix = &text[..index];
        let name = prefix.rsplit('\\').next().unwrap_or(prefix);
        if let Some(kind) = ProviderKind::from_name(name) {
            let rest = &text[index + 2..];
            return match kind {
                ProviderKind::FileSystem => file_system(cx, text, rest),
                ProviderKind::Registry => {
                    let cleaned = inner(rest);
                    let (root, tail) = match cleaned.split_once(['\\', '/']) {
                        Some((root, tail)) => (registry_root(root), tail.to_owned()),
                        None => (registry_root(&cleaned), String::new()),
                    };
                    PsPath {
                        provider: kind,
                        drive: root,
                        path: tail,
                        original: text.to_owned(),
                    }
                }
                other => PsPath {
                    provider: other,
                    drive: other
                        .default_drives()
                        .first()
                        .copied()
                        .unwrap_or_default()
                        .to_owned(),
                    path: inner(rest),
                    original: text.to_owned(),
                },
            };
        }
    }
    if let Some(index) = text.find(':') {
        let name = &text[..index];
        let rest = &text[index + 1..];
        if !name.is_empty() && name.chars().all(drive_name_char) {
            if let Some(kind) = builtin_drive(name) {
                return PsPath {
                    provider: kind,
                    drive: name.to_owned(),
                    path: inner(rest),
                    original: text.to_owned(),
                };
            }
            if name.len() == 1 && cx.platform() == Platform::Windows {
                return file_system(cx, text, text);
            }
            let drives = cx.session().drives();
            for drive in drives {
                if drive.name.eq_ignore_ascii_case(name) {
                    return match ProviderKind::from_name(&drive.provider) {
                        Some(ProviderKind::FileSystem) | None => {
                            let joined = if rest.is_empty() {
                                drive.root.clone()
                            } else {
                                let separator =
                                    if drive.root.contains('\\') && !drive.root.contains('/') {
                                        "\\"
                                    } else {
                                        "/"
                                    };
                                format!(
                                    "{}{}{}",
                                    drive.root.trim_end_matches(['/', '\\']),
                                    separator,
                                    inner(rest)
                                )
                            };
                            file_system(cx, text, &joined)
                        }
                        Some(kind) => PsPath {
                            provider: kind,
                            drive: drive.name.clone(),
                            path: inner(rest),
                            original: text.to_owned(),
                        },
                    };
                }
            }
        }
    }
    file_system(cx, text, text)
}

/// The Nurt path of a registry path: `registry:/HKLM/SOFTWARE/Vendor`.
#[must_use]
pub fn registry_nurt_path(path: &PsPath) -> String {
    let tail = path.path.replace('\\', "/");
    let tail = tail.trim_matches('/');
    if tail.is_empty() {
        format!("registry:/{}", path.drive.to_ascii_uppercase())
    } else {
        format!("registry:/{}/{}", path.drive.to_ascii_uppercase(), tail)
    }
}

/// An item of a flat provider: its name, the object `Get-Item` returns and
/// the value `Get-Content` or `$env:NAME` gives.
#[derive(Clone, Debug)]
pub struct FlatItem {
    /// Name of the item.
    pub name: String,
    /// The object of the item.
    pub object: Value,
    /// The value of the item.
    pub value: Value,
}

/// Returns the qualified path of the drive.
fn drive_path(kind: ProviderKind, name: &str) -> String {
    format!("{}::{}", kind.qualified_name(), name)
}

/// Builds the dictionary entry of the name and the value.
fn dictionary_entry(name: &str, value: Value) -> Value {
    custom_typed(
        &[
            "System.Collections.DictionaryEntry",
            "System.ValueType",
            "System.Object",
        ],
        vec![
            ("Name", Value::from(name)),
            ("Key", Value::from(name)),
            ("Value", value),
            (
                "PSPath",
                Value::from(drive_path(ProviderKind::Environment, name)),
            ),
            (
                "PSProvider",
                Value::from(ProviderKind::Environment.qualified_name()),
            ),
            ("PSIsContainer", Value::Bool(false)),
        ],
    )
}

/// The items of the Environment, Variable, Function or Alias provider.
///
/// # Errors
///
/// `PlatformNotSupportedException`-like errors for the Certificate
/// provider; the file system and the registry are not flat.
pub fn flat_items(
    cx: &mut dyn CmdletContext,
    kind: ProviderKind,
) -> Result<Vec<FlatItem>, RuntimeError> {
    let mut items: Vec<FlatItem> = Vec::new();
    match kind {
        ProviderKind::Environment => {
            for (name, value) in cx.environment() {
                items.push(FlatItem {
                    object: dictionary_entry(&name, Value::from(value.clone())),
                    value: Value::from(value),
                    name,
                });
            }
        }
        ProviderKind::Variable => {
            for variable in cx.session().variables(None) {
                let object = custom_typed(
                    &["System.Management.Automation.PSVariable", "System.Object"],
                    vec![
                        ("Name", Value::from(variable.name.as_str())),
                        (
                            "Description",
                            Value::from(variable.options.description.clone().unwrap_or_default()),
                        ),
                        ("Value", variable.value.clone()),
                        ("Visibility", Value::from("Public")),
                        ("Module", Value::Null),
                        ("ModuleName", Value::from("")),
                        (
                            "Options",
                            Value::from(variable_options_text(
                                variable.options.read_only,
                                variable.options.constant,
                                variable.options.private,
                                variable.options.all_scope,
                            )),
                        ),
                        ("Attributes", Value::array(Vec::new())),
                    ],
                );
                items.push(FlatItem {
                    name: variable.name.clone(),
                    object,
                    value: variable.value,
                });
            }
        }
        ProviderKind::Function => {
            let found = cx
                .session()
                .find_commands("*", &[CommandKind::Function, CommandKind::Filter]);
            for summary in found {
                let block = cx.session().get_function(&summary.name);
                let (script, definition) = match &block {
                    Some(block) => (Value::ScriptBlock(block.clone()), block.source.to_string()),
                    None => (Value::Null, String::new()),
                };
                let object = custom_typed(
                    &[
                        "System.Management.Automation.FunctionInfo",
                        "System.Management.Automation.CommandInfo",
                        "System.Object",
                    ],
                    vec![
                        ("Name", Value::from(summary.name.as_str())),
                        ("CommandType", Value::from("Function")),
                        ("Definition", Value::from(definition)),
                        ("ScriptBlock", script.clone()),
                        ("Source", Value::from(summary.module.as_str())),
                    ],
                );
                items.push(FlatItem {
                    name: summary.name.clone(),
                    object,
                    value: script,
                });
            }
        }
        ProviderKind::Alias => {
            for (name, target) in cx.session().aliases() {
                let object = custom_typed(
                    &[
                        "System.Management.Automation.AliasInfo",
                        "System.Management.Automation.CommandInfo",
                        "System.Object",
                    ],
                    vec![
                        ("Name", Value::from(name.as_str())),
                        ("CommandType", Value::from("Alias")),
                        ("Definition", Value::from(target.as_str())),
                        ("ResolvedCommandName", Value::from(target.as_str())),
                    ],
                );
                items.push(FlatItem {
                    name,
                    object,
                    value: Value::from(target),
                });
            }
        }
        ProviderKind::Certificate => {
            return Err(unsupported("The Certificate provider"));
        }
        ProviderKind::FileSystem | ProviderKind::Registry => {}
    }
    items.sort_by_key(|a| a.name.to_lowercase());
    Ok(items)
}

/// Returns the text of the options of the variable.
fn variable_options_text(
    read_only: bool,
    constant: bool,
    private: bool,
    all_scope: bool,
) -> String {
    let mut names: Vec<&str> = Vec::new();
    if read_only {
        names.push("ReadOnly");
    }
    if private {
        names.push("Private");
    }
    if all_scope {
        names.push("AllScope");
    }
    if constant {
        names.push("Constant");
    }
    if names.is_empty() {
        "None".to_owned()
    } else {
        names.join(", ")
    }
}

/// The items of a flat provider whose names match `pattern` (a wildcard
/// pattern; an empty pattern selects every item).
///
/// # Errors
///
/// As [`flat_items`].
pub fn flat_matching(
    cx: &mut dyn CmdletContext,
    kind: ProviderKind,
    pattern: &str,
) -> Result<Vec<FlatItem>, RuntimeError> {
    let items = flat_items(cx, kind)?;
    if pattern.is_empty() {
        return Ok(items);
    }
    Ok(items
        .into_iter()
        .filter(|item| wildcard_match(pattern, &item.name))
        .collect())
}

/// Sets the value of an item of a flat provider, creating it when needed.
///
/// # Errors
///
/// The error of the session for a read-only variable or alias.
pub fn flat_set(
    cx: &mut dyn CmdletContext,
    kind: ProviderKind,
    name: &str,
    value: Value,
) -> Result<(), RuntimeError> {
    match kind {
        ProviderKind::Environment => {
            let text = cx.to_text(&value);
            cx.set_env_var(name, Some(text));
            Ok(())
        }
        ProviderKind::Variable => {
            let options = crate::support::plain_variable();
            cx.session().set_variable(name, value, &options)
        }
        ProviderKind::Alias => {
            let target = cx.to_text(&value);
            let options = crate::support::plain_variable();
            cx.session().set_alias(name, &target, &options)
        }
        ProviderKind::Function => match value {
            Value::ScriptBlock(block) => {
                cx.session().set_function(name, block);
                Ok(())
            }
            other => {
                let text = cx.to_text(&other);
                let script = format!("function global:{name} {{ {text} }}");
                cx.session().invoke_text(&script).map(|_| ())
            }
        },
        ProviderKind::Certificate => Err(unsupported("The Certificate provider")),
        ProviderKind::FileSystem | ProviderKind::Registry => Ok(()),
    }
}

/// Removes an item of a flat provider; returns whether it existed.
///
/// # Errors
///
/// The error of the session for a constant variable.
pub fn flat_remove(
    cx: &mut dyn CmdletContext,
    kind: ProviderKind,
    name: &str,
) -> Result<bool, RuntimeError> {
    match kind {
        ProviderKind::Environment => {
            let existed = cx.env_var(name).is_some();
            cx.set_env_var(name, None);
            Ok(existed)
        }
        ProviderKind::Variable => cx.session().remove_variable(name, None),
        ProviderKind::Alias => Ok(cx.session().remove_alias(name)),
        ProviderKind::Function => Ok(cx.session().remove_function(name)),
        ProviderKind::Certificate => Err(unsupported("The Certificate provider")),
        ProviderKind::FileSystem | ProviderKind::Registry => Ok(false),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
