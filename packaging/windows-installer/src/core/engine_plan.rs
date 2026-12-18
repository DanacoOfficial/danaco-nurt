// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_plan.rs
// Responsibility:   Texts of the installation plan and of the entries of the setup log, as the review screen and the log of the undo show them.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Texts of the plan and of the entries of the setup log.

use crate::model::{Layout, Options, UserPaths};
use crate::registry::ValueRecord;
use crate::setup_log::{Entry, FileRecord};
use crate::{location, paths};

/// Planned entries of an installation, in the order of the setup log; the interface shows them
/// on the review screen and the engine writes exactly these entries.
pub(crate) fn plan(options: &Options, user: &UserPaths) -> Vec<String> {
    let layout = Layout::of(&location::resolve(options, user), options.docs);
    let mut items = vec![
        format!("create folder {}", layout.bin.display()),
        format!("copy nurt.exe to {}", layout.bin.display()),
    ];
    items.push(texts_text(
        &layout.root.display().to_string(),
        layout.dedicated,
    ));
    if layout.docs {
        items.push(format!(
            "copy the documentation to {}",
            layout.doc().display()
        ));
    }
    if options.interpreters {
        items.push(format!(
            "create the interpreter names in {}",
            layout.bin.display()
        ));
    }
    items.push(format!(
        "copy the uninstaller and the icon to {}",
        layout.root.display()
    ));
    items.push("register Danaco Nurt in Windows".to_string());
    if options.path {
        items.push(format!(
            "add {} to the {} PATH",
            layout.bin.display(),
            options.scope.name()
        ));
    }
    if options.interpreters {
        items.push(COMSPEC_TEXT.to_string());
        items.push(FILE_TYPES_TEXT.to_string());
        if options.replaces_cmd() {
            items.push(IFEO_TEXT.to_string());
        }
    }
    plan_integration(options, user, &mut items);
    items.push("close the setup log".to_string());
    items
}

/// Planned entries of the optional parts: shortcuts, Windows Terminal, completion and configuration.
fn plan_integration(options: &Options, user: &UserPaths, items: &mut Vec<String>) {
    if options.start_menu {
        items.push("create the Start Menu shortcuts Danaco Nurt".to_string());
    }
    if options.desktop {
        items.push("create the desktop shortcut Danaco Nurt".to_string());
    }
    if options.quick_launch {
        items.push("create the Quick Launch shortcut Danaco Nurt".to_string());
    }
    if options.terminal_profile {
        items.push("add the Windows Terminal profile Danaco Nurt".to_string());
        if options.terminal_default && !paths::terminal_settings(user).is_empty() {
            items.push("make Danaco Nurt the default profile of Windows Terminal".to_string());
        }
    }
    if options.completions {
        items.push("add the tab completion to the PowerShell profiles".to_string());
    }
    if options.write_config && !paths::user_config(user).exists() {
        items.push(format!(
            "write the first configuration {}",
            paths::user_config(user).display()
        ));
    }
}

/// Text of an entry of the setup log, as the review screen and the log of the undo show it.
pub(crate) fn describe(entry: &Entry) -> String {
    match entry {
        Entry::Begin { .. } => "open the setup log".to_string(),
        Entry::CreateDirs { paths } => describe_dirs(paths),
        Entry::WriteFiles { dir, files } => describe_files(dir, files),
        Entry::InterpreterNames { dir, .. } => format!("create the interpreter names in {dir}"),
        Entry::RegistryValues { values, .. } => describe_kind(values_kind(values)).to_string(),
        Entry::Registry { .. } => "register Danaco Nurt in Windows".to_string(),
        Entry::SetPath { scope, entry, .. } => format!("add {entry} to the {} PATH", scope.name()),
        Entry::Shortcuts { paths, .. } => describe_shortcuts(paths),
        Entry::TerminalFragment { .. } => {
            "add the Windows Terminal profile Danaco Nurt".to_string()
        }
        Entry::TerminalDefault { .. } => {
            "make Danaco Nurt the default profile of Windows Terminal".to_string()
        }
        Entry::PowershellProfile { .. } => {
            "add the tab completion to the PowerShell profiles".to_string()
        }
        Entry::ConfigFile { path, .. } => format!("write the first configuration {path}"),
        Entry::KeepPrevious { dir, version, .. } if version.is_empty() => {
            format!("keep the earlier installation in {dir}")
        }
        Entry::KeepPrevious { dir, version, .. } => {
            format!("keep Danaco Nurt {version} in {dir}")
        }
        Entry::End { .. } => "close the setup log".to_string(),
    }
}

/// Text of an entry that creates folders, named after the `bin` folder or the last folder.
fn describe_dirs(paths: &[String]) -> String {
    let main = paths
        .iter()
        .find(|path| path.to_ascii_lowercase().ends_with("\\bin"))
        .or_else(|| paths.last());
    format!("create folder {}", main.map_or("", String::as_str))
}

/// Text of an entry that writes files, from its files and its folder.
fn describe_files(dir: &str, files: &[FileRecord]) -> String {
    if files
        .iter()
        .any(|file| file.path.eq_ignore_ascii_case("nurt.exe"))
    {
        format!("copy nurt.exe to {dir}")
    } else if files
        .iter()
        .any(|file| file.path.eq_ignore_ascii_case("uninstall.exe"))
    {
        format!("copy the uninstaller and the icon to {dir}")
    } else if dir.to_ascii_lowercase().ends_with("\\doc") {
        format!("copy the documentation to {dir}")
    } else if dir.to_ascii_lowercase().ends_with("\\completions") {
        format!("copy the tab completion scripts to {dir}")
    } else {
        texts_text(
            dir,
            files
                .iter()
                .any(|file| file.path.eq_ignore_ascii_case("README.md")),
        )
    }
}

/// Text of the entry of the license texts and, in a root of Nurt alone, of the product texts.
fn texts_text(dir: &str, product: bool) -> String {
    if product {
        format!("copy README.md, CHANGELOG.md, SECURITY.md and the license texts to {dir}")
    } else {
        format!("copy LICENSE, NOTICE and THIRD-PARTY-NOTICES to {dir}")
    }
}

/// Text of an entry of shortcuts, from the folder of its first shortcut.
fn describe_shortcuts(paths: &[String]) -> String {
    let first = paths
        .first()
        .map(|path| path.to_ascii_lowercase())
        .unwrap_or_default();
    if first.contains("\\desktop\\") {
        "create the desktop shortcut Danaco Nurt".to_string()
    } else if first.contains("quick launch") {
        "create the Quick Launch shortcut Danaco Nurt".to_string()
    } else {
        "create the Start Menu shortcuts Danaco Nurt".to_string()
    }
}

/// Text of the entry that sets `ComSpec`.
pub(super) const COMSPEC_TEXT: &str = "set ComSpec to the cmd.exe of Nurt";

/// Text of the entry that associates the file types.
pub(super) const FILE_TYPES_TEXT: &str = "associate .bat, .cmd and .ps1 files with Nurt";

/// Text of the entry that replaces `cmd.exe`.
pub(super) const IFEO_TEXT: &str = "replace cmd.exe through Image File Execution Options";

/// What a group of registry values of an entry sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ValuesKind {
    /// The variable `ComSpec`.
    ComSpec,
    /// The commands of the file types.
    FileTypes,
    /// The debugger of `cmd.exe`.
    Ifeo,
}

/// Text of the entry that sets the values of a kind.
pub(super) fn describe_kind(kind: ValuesKind) -> &'static str {
    match kind {
        ValuesKind::ComSpec => COMSPEC_TEXT,
        ValuesKind::FileTypes => FILE_TYPES_TEXT,
        ValuesKind::Ifeo => IFEO_TEXT,
    }
}

/// The kind of a group of values, from the key of the first one.
pub(super) fn values_kind(values: &[ValueRecord]) -> ValuesKind {
    let key = values
        .first()
        .map(|value| value.key.to_ascii_lowercase())
        .unwrap_or_default();
    if key.contains("image file execution options") {
        ValuesKind::Ifeo
    } else if key.contains("classes") {
        ValuesKind::FileTypes
    } else {
        ValuesKind::ComSpec
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
