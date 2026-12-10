// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/terminal.rs
// Responsibility:   Integration with terminals: the profile of Windows Terminal, its default profile and the tab completion of PowerShell.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-28
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Integration with terminals.
//!
//! Every function that changes a file returns what the setup log needs to undo the
//! change, and every undo function takes those records back. The files of the user
//! are edited as text and written back with the bytes outside the edit unchanged.

use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use crate::setup_log::{ProfileRecord, SettingsRecord};
use crate::model::UserPaths;
use crate::paths;
use crate::shortcuts::CREATE_NO_WINDOW;
use crate::textedit::{
    POWERSHELL_GUID, PROFILE_GUID, default_profile, profile_with_block, profile_without_block,
    remove_default_profile, set_default_profile, terminal_fragment,
};

/// Name of the file of the fragment.
pub(crate) const FRAGMENT_FILE: &str = "nurt.json";

/// Byte order mark of UTF-8.
const BOM: char = '\u{feff}';

/// Writes the fragment with the profile; `directory` is the folder `Danaco Nurt` below `Fragments`.
pub(crate) fn write_fragment(directory: &Path, exe: &Path, icon: &Path) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    fs::write(
        directory.join(FRAGMENT_FILE),
        terminal_fragment(&exe.display().to_string(), &icon.display().to_string()),
    )
}

/// The error of a file that cannot be edited as text.
fn invalid(path: &Path, reason: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {reason}", path.display()),
    )
}

/// Result of the work on several files: what changed, or the first error when nothing changed.
fn settle<T>(changed: Vec<T>, failure: Option<io::Error>) -> io::Result<Vec<T>> {
    match failure {
        Some(error) if changed.is_empty() => Err(error),
        _ => Ok(changed),
    }
}

/// Makes the profile the default profile in one `settings.json`; `None` when it already is.
fn set_default_in(path: &Path) -> io::Result<Option<SettingsRecord>> {
    let text = fs::read_to_string(path)?;
    let previous = default_profile(&text);
    if previous.as_deref() == Some(PROFILE_GUID) {
        return Ok(None);
    }
    let updated = set_default_profile(&text, PROFILE_GUID)
        .ok_or_else(|| invalid(path, "the settings are not a JSON object"))?;
    fs::write(path, updated)?;
    Ok(Some(SettingsRecord {
        path: path.display().to_string(),
        previous,
    }))
}

/// Makes the profile the default profile in every `settings.json` of Windows Terminal that exists.
///
/// A file that cannot be edited does not stop the others; its error is returned only when no
/// file changed.
pub(crate) fn set_default(user: &UserPaths) -> io::Result<Vec<SettingsRecord>> {
    let mut changed = Vec::new();
    let mut failure = None;
    for path in paths::terminal_settings(user) {
        match set_default_in(&path) {
            Ok(Some(record)) => changed.push(record),
            Ok(None) => {}
            Err(error) => {
                failure.get_or_insert(error);
            }
        }
    }
    settle(changed, failure)
}

/// Gives the default profile back in one file, where it is still the profile of the program.
fn release_default_in(record: &SettingsRecord) -> io::Result<()> {
    let path = Path::new(&record.path);
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(());
    };
    if default_profile(&text).as_deref() != Some(PROFILE_GUID) {
        return Ok(());
    }
    let updated = match record.previous.as_deref() {
        Some(previous) => set_default_profile(&text, previous),
        None => remove_default_profile(&text, PROFILE_GUID)
            .or_else(|| set_default_profile(&text, POWERSHELL_GUID)),
    };
    match updated {
        Some(updated) => fs::write(path, updated),
        None => Ok(()),
    }
}

/// Gives the default profile back where it is still the profile of the program.
///
/// When the file named no default profile before, the line that the setup inserted is removed;
/// when the user has edited the file since, the default becomes Windows PowerShell.
pub(crate) fn release_default(files: &[SettingsRecord]) -> io::Result<()> {
    let mut failure = None;
    for record in files {
        if let Err(error) = release_default_in(record) {
            failure.get_or_insert(error);
        }
    }
    failure.map_or(Ok(()), Err)
}

/// Text of a profile of PowerShell, with the way to write it back.
///
/// A profile that is not UTF-8 is read byte by byte (each byte is one character), so that the
/// bytes outside the block come back unchanged; the block itself is ASCII.
struct ProfileText {
    /// The text to edit.
    text: String,
    /// Each byte of the file is one character of the text.
    bytes: bool,
}

impl ProfileText {
    /// Reads a profile; a file in UTF-16 is refused, because the block would corrupt it.
    fn read(path: &Path) -> io::Result<Self> {
        let raw = fs::read(path)?;
        if raw.starts_with(&[0xFF, 0xFE]) || raw.starts_with(&[0xFE, 0xFF]) {
            return Err(invalid(path, "the profile is encoded in UTF-16"));
        }
        Ok(match String::from_utf8(raw) {
            Ok(text) => Self { text, bytes: false },
            Err(error) => Self {
                text: error.into_bytes().into_iter().map(char::from).collect(),
                bytes: true,
            },
        })
    }

    /// The bytes of `text` in the encoding that the profile was read in.
    fn encode(&self, text: &str) -> Vec<u8> {
        if self.bytes {
            text.chars()
                .map(|character| u8::try_from(u32::from(character)).unwrap_or(b'?'))
                .collect()
        } else {
            text.as_bytes().to_vec()
        }
    }
}

/// Adds the block to one profile; `None` when the profile has it already.
fn add_completion_in(path: &Path, script: &str) -> io::Result<Option<ProfileRecord>> {
    let existing = if path.is_file() {
        Some(ProfileText::read(path)?)
    } else {
        None
    };
    let before = existing
        .as_ref()
        .map_or("", |profile| profile.text.as_str());
    let updated = profile_with_block(before, script);
    if existing.is_some() && updated == before {
        return Ok(None);
    }
    let bytes = match &existing {
        Some(profile) => profile.encode(&updated),
        // A new file gets a byte order mark: Windows PowerShell 5.1 reads a file without it as ANSI.
        None => format!("{BOM}{updated}").into_bytes(),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)?;
    Ok(Some(ProfileRecord {
        path: path.display().to_string(),
        existed: existing.is_some(),
    }))
}

/// Adds the block that loads the completion to the given profiles of PowerShell.
///
/// A profile that cannot be edited does not stop the others; its error is returned only when no
/// profile changed.
pub(crate) fn add_completion_to(
    profiles: &[std::path::PathBuf],
    script: &Path,
) -> io::Result<Vec<ProfileRecord>> {
    let script = script.display().to_string();
    let mut changed = Vec::new();
    let mut failure = None;
    for path in profiles {
        match add_completion_in(path, &script) {
            Ok(Some(record)) => changed.push(record),
            Ok(None) => {}
            Err(error) => {
                failure.get_or_insert(error);
            }
        }
    }
    settle(changed, failure)
}

/// The execution policy lets PowerShell run an unsigned profile of the user.
fn policy_runs_profiles(policy: &str) -> bool {
    matches!(
        policy.trim().to_ascii_lowercase().as_str(),
        "remotesigned" | "unrestricted" | "bypass"
    )
}

/// Tells whether PowerShell runs the profile `profile` of the user. The host of
/// `Documents\WindowsPowerShell` is Windows PowerShell, the host of `Documents\PowerShell` is
/// PowerShell 7; the effective execution policy of the host must allow an unsigned script. Windows
/// sets Restricted by default, and then every start of PowerShell reports that the profile cannot be
/// loaded. A PowerShell 7 that is not installed never reads its profile, so the block is harmless
/// there.
pub(crate) fn profile_runs(profile: &Path) -> bool {
    let windows_powershell = profile
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name.eq_ignore_ascii_case("WindowsPowerShell"));
    let host = if windows_powershell {
        crate::shortcuts::powershell()
    } else {
        std::path::PathBuf::from("pwsh.exe")
    };
    let output = Command::new(host)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-ExecutionPolicy).ToString()",
        ])
        // The policy of a process scope comes from this variable of the parent; a PowerShell that
        // the user opens has none, so the probe asks without it.
        .env_remove("PSExecutionPolicyPreference")
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(output) if output.status.success() => {
            policy_runs_profiles(&String::from_utf8_lossy(&output.stdout))
        }
        Ok(_) => false,
        Err(_) => !windows_powershell,
    }
}

/// Removes the block from one profile; a profile that the setup created and that holds nothing
/// else is deleted.
fn remove_completion_in(record: &ProfileRecord) -> io::Result<()> {
    let path = Path::new(&record.path);
    let Ok(profile) = ProfileText::read(path) else {
        return Ok(());
    };
    let stripped = profile_without_block(&profile.text);
    if stripped == profile.text {
        return Ok(());
    }
    if !record.existed && stripped.trim_start_matches(BOM).trim().is_empty() {
        fs::remove_file(path)?;
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
        return Ok(());
    }
    fs::write(path, profile.encode(&stripped))
}

/// Removes the block of the completion from the profiles of PowerShell.
pub(crate) fn remove_completion(files: &[ProfileRecord]) -> io::Result<()> {
    let mut failure = None;
    for record in files {
        if let Err(error) = remove_completion_in(record) {
            failure.get_or_insert(error);
        }
    }
    failure.map_or(Ok(()), Err)
}

#[cfg(test)]
#[path = "tests/terminal.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
