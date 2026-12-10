// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::hyperv::model
// Responsibility:   Names of the virtualization provider, the states of a machine, the codes of its requests and the writing of WQL literals.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Names of the virtualization provider, the states of a machine, the codes
//! of its requests and the writing of WQL literals.
//!
//! The provider of Hyper-V (`root\virtualization\v2`) describes a machine as
//! an instance of `Msvm_ComputerSystem` whose `Name` is a GUID and whose
//! `ElementName` is the name that the user sees. Every value that a command
//! writes into a condition goes through [`literal`], so a name cannot change
//! the structure of the query.

use nurt_contracts::error::{Error, ErrorCode, Result};

/// Namespace of the provider, written with `/` separators.
#[allow(
    dead_code,
    reason = "kept for the platform backends and the next stages of this module"
)]
pub(crate) const NAMESPACE: &str = "root/virtualization/v2";

/// Class of a machine (and of the host, which has another `Caption`).
pub(crate) const COMPUTER_SYSTEM: &str = "Msvm_ComputerSystem";
/// Class of a virtual switch.
pub(crate) const SWITCH: &str = "Msvm_VirtualEthernetSwitch";
/// Class of the settings of a machine or of a checkpoint.
pub(crate) const SYSTEM_SETTINGS: &str = "Msvm_VirtualSystemSettingData";
/// Class of the memory of a machine.
pub(crate) const MEMORY_SETTINGS: &str = "Msvm_MemorySettingData";
/// Class of the processors of a machine.
pub(crate) const PROCESSOR_SETTINGS: &str = "Msvm_ProcessorSettingData";
/// Class of a disk attached to a machine.
pub(crate) const DISK_SETTINGS: &str = "Msvm_StorageAllocationSettingData";
/// Class of a network adapter of a machine.
pub(crate) const ADAPTER_SETTINGS: &str = "Msvm_SyntheticEthernetPortSettingData";
/// Class of the settings of a virtual hard disk.
pub(crate) const DISK_IMAGE_SETTINGS: &str = "Msvm_VirtualHardDiskSettingData";
/// Service that defines, changes and destroys machines.
pub(crate) const MANAGEMENT_SERVICE: &str = "Msvm_VirtualSystemManagementService";
/// Service that creates, applies and destroys checkpoints.
pub(crate) const SNAPSHOT_SERVICE: &str = "Msvm_VirtualSystemSnapshotService";
/// Service that creates virtual hard disks.
pub(crate) const IMAGE_SERVICE: &str = "Msvm_ImageManagementService";
/// Component that shuts a machine down through its integration services.
pub(crate) const SHUTDOWN_COMPONENT: &str = "Msvm_ShutdownComponent";

/// Association between a machine and its active settings.
pub(crate) const SETTINGS_DEFINE_STATE: &str = "Msvm_SettingsDefineState";
/// Association between the settings of a machine and its resources.
pub(crate) const SETTINGS_COMPONENT: &str = "Msvm_VirtualSystemSettingDataComponent";
/// Association between a machine and its checkpoints.
pub(crate) const SNAPSHOT_OF_SYSTEM: &str = "Msvm_SnapshotOfVirtualSystem";

/// `Caption` of the instances of [`COMPUTER_SYSTEM`] that are machines.
pub(crate) const MACHINE_CAPTION: &str = "Virtual Machine";

/// `RequestedState` of `RequestStateChange`: running.
pub(crate) const REQUEST_RUNNING: i64 = 2;
/// `RequestedState`: turned off.
pub(crate) const REQUEST_OFF: i64 = 3;
/// `RequestedState`: saved.
pub(crate) const REQUEST_SAVED: i64 = 6;
/// `RequestedState`: paused.
pub(crate) const REQUEST_PAUSED: i64 = 9;
/// `RequestedState`: reset.
pub(crate) const REQUEST_RESET: i64 = 11;

/// `SnapshotType` of `CreateSnapshot`: a full checkpoint.
pub(crate) const SNAPSHOT_FULL: i64 = 2;

/// Longest name of a machine or a checkpoint, in characters.
pub(crate) const MAX_NAME_LENGTH: usize = 100;

/// State of a machine, from `EnabledState` of `Msvm_ComputerSystem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VmState {
    /// Running.
    Running,
    /// Turned off.
    Off,
    /// Paused.
    Paused,
    /// Saved.
    Saved,
    /// A transition: starting, saving, stopping, pausing, resuming or a
    /// checkpoint being taken.
    Busy,
    /// Another value.
    Unknown,
}

impl VmState {
    /// The state of an `EnabledState` value.
    ///
    /// ```text
    /// 2 running, 3 off, 32768 paused, 32769 saved,
    /// 32770..=32777 busy (starting, snapshotting, saving, stopping, pausing, resuming)
    /// ```
    /// The example shows the use of `from_code`.
    #[must_use]
    pub(crate) const fn from_code(code: i64) -> Self {
        match code {
            2 => Self::Running,
            3 => Self::Off,
            32_768 => Self::Paused,
            32_769 => Self::Saved,
            32_770..=32_777 => Self::Busy,
            _ => Self::Unknown,
        }
    }

    /// The word that reports and the log show.
    #[must_use]
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Off => "off",
            Self::Paused => "paused",
            Self::Saved => "saved",
            Self::Busy => "busy",
            Self::Unknown => "unknown",
        }
    }

    /// The state that a word names.
    #[must_use]
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Parses the word as a state of a machine.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        [Self::Running, Self::Off, Self::Paused, Self::Saved]
            .into_iter()
            .find(|state| state.word() == word)
    }
}

/// Builds the error of an invalid argument.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// A string literal of WQL: single quotes, with `\` and `'` escaped.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a value with a control character.
///
/// ```text
/// it's -> 'it\'s'
/// ```
/// The example shows the use of `literal`.
pub(crate) fn literal(value: &str) -> Result<String> {
    if value.chars().any(char::is_control) {
        return Err(invalid("a name must not have a control character").with_found(value));
    }
    Ok(format!(
        "'{}'",
        value.replace('\\', "\\\\").replace('\'', "\\'")
    ))
}

/// A pattern for `LIKE`: `*` becomes `%`, and the characters that `LIKE`
/// treats as wildcards (`%`, `_` and `[`) are matched literally.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a pattern with a control character.
pub(crate) fn like_pattern(pattern: &str) -> Result<String> {
    if pattern.chars().any(char::is_control) {
        return Err(invalid("a name must not have a control character").with_found(pattern));
    }
    let mut out = String::with_capacity(pattern.len() + 2);
    for c in pattern.chars() {
        match c {
            '*' => out.push('%'),
            '%' => out.push_str("[%]"),
            '_' => out.push_str("[_]"),
            '[' => out.push_str("[[]"),
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            _ => out.push(c),
        }
    }
    Ok(format!("'{out}'"))
}

/// Checks the name of a machine or a checkpoint.
///
/// # Errors
///
/// `E_INVALID_VALUE` for an empty name, one longer than [`MAX_NAME_LENGTH`]
/// or one with a control character.
pub(crate) fn check_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(invalid("the name is empty"));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(invalid(format!(
            "the name is longer than {MAX_NAME_LENGTH} characters"
        ))
        .with_found(name));
    }
    if name.chars().any(char::is_control) {
        return Err(invalid("the name must not have a control character").with_found(name));
    }
    Ok(())
}

/// The value of the key `key` in a WMI object path: the text of `Name="..."`
/// in `Msvm_ComputerSystem.CreationClassName="...",Name="..."`. The key is
/// found only as a whole name, so `Name` is not found in `CreationClassName`.
#[must_use]
pub(crate) fn key_of_path(path: &str, key: &str) -> Option<String> {
    let pattern = format!("{key}=\"");
    let at = path
        .match_indices(&pattern)
        .map(|(at, _)| at)
        .find(|at| path[..*at].ends_with([',', '.']))?;
    let rest = &path[at + pattern.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

/// The `Name` of the object that a WMI path ends with.
#[must_use]
pub(crate) fn name_of_path(path: &str) -> Option<String> {
    key_of_path(path, "Name")
}

/// The `InstanceID` of the object that a WMI path names.
#[must_use]
pub(crate) fn instance_id_of_path(path: &str) -> Option<String> {
    key_of_path(path, "InstanceID").map(|id| id.replace("\\\\", "\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: states come from the enabled state.
    #[test]
    fn states_come_from_the_enabled_state() {
        assert_eq!(VmState::from_code(2), VmState::Running);
        assert_eq!(VmState::from_code(3), VmState::Off);
        assert_eq!(VmState::from_code(32_768), VmState::Paused);
        assert_eq!(VmState::from_code(32_769), VmState::Saved);
        assert_eq!(VmState::from_code(32_773), VmState::Busy);
        assert_eq!(VmState::from_code(0), VmState::Unknown);
        for state in [
            VmState::Running,
            VmState::Off,
            VmState::Paused,
            VmState::Saved,
        ] {
            assert_eq!(VmState::parse(state.word()), Some(state));
        }
        assert_eq!(VmState::parse("busy"), None);
    }

    /// Covers the case: literals cannot leave their quotes.
    #[test]
    fn literals_cannot_leave_their_quotes() {
        assert_eq!(literal("it's").unwrap(), "'it\\'s'");
        assert_eq!(literal("a\\b").unwrap(), "'a\\\\b'");
        assert_eq!(
            literal("x' OR Name LIKE '%").unwrap(),
            "'x\\' OR Name LIKE \\'%'"
        );
        assert!(literal("a\nb").is_err());
    }

    /// Covers the case: patterns turn stars into wildcards only.
    #[test]
    fn patterns_turn_stars_into_wildcards_only() {
        assert_eq!(like_pattern("web-*").unwrap(), "'web-%'");
        assert_eq!(like_pattern("a_b%c[d").unwrap(), "'a[_]b[%]c[[]d'");
        assert!(like_pattern("a\tb").is_err());
    }

    /// Covers the case: names are checked.
    #[test]
    fn names_are_checked() {
        assert!(check_name("web01").is_ok());
        assert!(check_name("  ").is_err());
        assert!(check_name(&"x".repeat(MAX_NAME_LENGTH + 1)).is_err());
        assert!(check_name("a\0b").is_err());
    }

    /// Covers the case: the keys of a path are found as whole names.
    #[test]
    fn the_keys_of_a_path_are_found_as_whole_names() {
        let path = "\\\\HOST\\root\\virtualization\\v2:Msvm_ComputerSystem.CreationClassName=\"Msvm_ComputerSystem\",Name=\"ABC-1\"";
        assert_eq!(name_of_path(path).as_deref(), Some("ABC-1"));
        assert_eq!(name_of_path("Msvm_ComputerSystem"), None);
        assert_eq!(
            key_of_path(path, "CreationClassName").as_deref(),
            Some("Msvm_ComputerSystem")
        );
        let snapshot = "Msvm_VirtualSystemSettingData.InstanceID=\"Microsoft:SNAP\\\\1\"";
        assert_eq!(
            instance_id_of_path(snapshot).as_deref(),
            Some("Microsoft:SNAP\\1")
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
