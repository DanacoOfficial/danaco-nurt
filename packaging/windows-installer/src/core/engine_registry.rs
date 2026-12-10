// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_registry.rs
// Responsibility:   Stage path of an installation: the uninstall entry, App Paths, PATH and the registry values of the interpreter names.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Registry changes of an installation.

use super::engine_previous_installation::entries_of;
use super::engine_plan::{ValuesKind, describe_kind, values_kind};
use super::engine_undo_entry::undo_entry;
use super::{Install, Mode};
use crate::error::{SetupError, SetupResult};
use crate::logfile;
use crate::model::{LogLine, Tone};
use crate::registry::{self, KeyRecord, UninstallEntry, ValueRecord};
use crate::setup_log::Entry;

/// Key of the options of the execution of images, below the hive of the machine.
pub(super) const IFEO_KEY: &str =
    r"Software\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\cmd.exe";

/// The same key in the view of the 32-bit programs.
pub(super) const IFEO_KEY_32: &str = r"Software\Wow6432Node\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\cmd.exe";

/// Keys of the commands that open `.bat`, `.cmd` and `.ps1` files, below the classes of the scope.
pub(super) const BAT_KEY: &str = r"Software\Classes\batfile\shell\open\command";
pub(super) const CMD_KEY: &str = r"Software\Classes\cmdfile\shell\open\command";
pub(super) const PS1_KEY: &str = r"Software\Classes\Microsoft.PowerShellScript.1\Shell\0\Command";

/// First argument with which the debugger value starts `nurt.exe` as `cmd.exe`.
const IFEO_ENTRY: &str = "cmd-ifeo";

/// The values of the commands of the file types: key, name, text and whether the text expands
/// variables. The batch files run in the interpreter `cmd` of Nurt and the scripts of PowerShell
/// in `pwsh`; `/S` makes the interpreter remove the outer quotes whatever the path holds.
fn file_type_values(exe: &str) -> Vec<(String, String, String, bool)> {
    let batch = format!("\"{exe}\" cmd /S /C \"\"%1\" %*\"");
    let script = format!("\"{exe}\" pwsh -File \"%1\" %*");
    vec![
        (BAT_KEY.to_string(), String::new(), batch.clone(), false),
        (CMD_KEY.to_string(), String::new(), batch, false),
        (PS1_KEY.to_string(), String::new(), script, false),
    ]
}

/// The debugger values of `cmd.exe`, in the view of the 64-bit and of the 32-bit programs.
fn ifeo_values(exe: &str) -> Vec<(String, String, String, bool)> {
    let debugger = format!("\"{exe}\" {IFEO_ENTRY}");
    vec![
        (
            IFEO_KEY.to_string(),
            "Debugger".to_string(),
            debugger.clone(),
            false,
        ),
        (
            IFEO_KEY_32.to_string(),
            "Debugger".to_string(),
            debugger,
            false,
        ),
    ]
}

/// A registry value to write: key, name, text and whether the text expands variables.
type Value = (String, String, String, bool);

/// Error of a failed registry write: what was written and the cause.
fn registry_error(what: &str, error: std::io::Error) -> SetupError {
    SetupError::new("registry", format!("{what}: {error}"))
}

impl Install<'_> {
    /// Stage `path`: the uninstall entry and App Paths, then `PATH` and the values of the
    /// interpreter names.
    pub(super) fn registry(&mut self) -> SetupResult<()> {
        let scope = self.scope;
        let entry = UninstallEntry {
            version: self.env.version.to_string(),
            layout: self.layout.clone(),
            size_kib: u32::try_from(self.size / 1024).unwrap_or(u32::MAX),
            date: logfile::today(),
        };
        let uninstall_before = registry::capture(scope, registry::UNINSTALL_KEY)
            .map_err(|error| registry_error("Uninstall", error))?;
        let app_paths_before = registry::capture(scope, registry::APP_PATHS_KEY)
            .map_err(|error| registry_error("App Paths", error))?;
        // The entry is written before the keys, so that a failure in the middle is still undone.
        self.setup_log.push(Entry::Registry {
            scope,
            keys: vec![
                KeyRecord {
                    key: registry::UNINSTALL_KEY.to_string(),
                    previous: uninstall_before,
                },
                KeyRecord {
                    key: registry::APP_PATHS_KEY.to_string(),
                    previous: app_paths_before,
                },
            ],
        });
        registry::write_uninstall(scope, &entry)
            .map_err(|error| registry_error("Uninstall", error))?;
        registry::write_app_paths(scope, &self.layout)
            .map_err(|error| registry_error("App Paths", error))?;
        self.log.push(LogLine::command("register", "Danaco Nurt"));
        self.log.push(LogLine::answer(
            "installed apps and the Run dialog",
            Tone::Plain,
        ));
        self.tick(0.5);
        self.set_path()?;
        self.interpreter_registry()
    }

    /// Adds the folder of `nurt.exe` to `PATH` when the options ask for it.
    fn set_path(&mut self) -> SetupResult<()> {
        let scope = self.scope;
        self.log.push(LogLine::command("path", scope.name()));
        if !self.env.options.path {
            self.log
                .push(LogLine::answer("left unchanged", Tone::Plain));
            return Ok(());
        }
        let bin = self.layout.bin.display().to_string();
        // With the interpreter names the folder goes first, so that `cmd.exe` and the other
        // names are found before the programs of Windows.
        let inserted = if self.env.options.interpreters {
            registry::path_insert_front(scope, &bin)
        } else {
            registry::path_insert(scope, &bin)
        };
        match inserted.map_err(|error| registry_error("PATH", error))? {
            Some(previous) => {
                self.summary.path_changed = true;
                self.setup_log.push(Entry::SetPath {
                    scope,
                    entry: bin.clone(),
                    previous,
                });
                self.log
                    .push(LogLine::answer(format!("added {bin}"), Tone::Plain));
            }
            None => self.log.push(LogLine::answer("already there", Tone::Plain)),
        }
        Ok(())
    }

    /// Registers the program for what it replaces: `ComSpec`, the commands of the file types
    /// `.bat`, `.cmd` and `.ps1` and, when chosen, the debugger of `cmd.exe`.
    ///
    /// What an earlier run of the setup registered and this run does not repeat is undone at once:
    /// a `ComSpec` that points at a name which this run removes would break every program that
    /// reads it.
    fn interpreter_registry(&mut self) -> SetupResult<()> {
        let options = self.env.options;
        let scope = self.scope;
        let earlier = self.earlier_values();
        let groups = self.wanted_values();
        for (entry, kind) in &earlier {
            if !groups.iter().any(|(wanted, _)| wanted == kind)
                && let Err(error) = undo_entry(entry, Mode::Remove)
            {
                self.warn(format!("an earlier registration was not undone: {error}"));
            }
        }
        if groups.is_empty() {
            return Ok(());
        }
        if options.replace_cmd && !options.replaces_cmd() {
            self.warn("cmd.exe is replaced only for all users together with the interpreter names");
        }
        self.log
            .push(LogLine::command("interpreters", scope.name()));
        for (kind, values) in groups {
            self.write_values(kind, &values, &earlier)?;
        }
        Ok(())
    }

    /// The groups of registry values that the options of the run ask for.
    fn wanted_values(&self) -> Vec<(ValuesKind, Vec<Value>)> {
        let options = self.env.options;
        let scope = self.scope;
        let exe = self.layout.exe().display().to_string();
        let mut groups: Vec<(ValuesKind, Vec<Value>)> = Vec::new();
        if options.interpreters {
            let comspec = self.layout.bin.join("cmd.exe").display().to_string();
            groups.push((
                ValuesKind::ComSpec,
                vec![(
                    registry::environment_path(scope).to_string(),
                    "ComSpec".to_string(),
                    comspec,
                    true,
                )],
            ));
            groups.push((ValuesKind::FileTypes, file_type_values(&exe)));
            if options.replaces_cmd() {
                groups.push((ValuesKind::Ifeo, ifeo_values(&exe)));
            }
        }
        groups
    }

    /// Writes one group of values after its entry, so that a failure in the middle is still
    /// undone; a value that an earlier run wrote keeps the state from before that run. A failed
    /// `ComSpec` stops the run, a failure of the other kinds is a warning.
    fn write_values(
        &mut self,
        kind: ValuesKind,
        values: &[Value],
        earlier: &[(Entry, ValuesKind)],
    ) -> SetupResult<()> {
        let scope = self.scope;
        let records: Vec<ValueRecord> = values
            .iter()
            .map(|(key, name, text, _)| {
                let mut record = registry::value_state(scope, key, name, text);
                if let Some(old) = earlier.iter().find_map(|(entry, _)| match entry {
                    Entry::RegistryValues { values, .. } => values
                        .iter()
                        .find(|old| old.key.eq_ignore_ascii_case(key) && old.name == *name),
                    _ => None,
                }) {
                    registry::inherit_previous(&mut record, old);
                }
                record
            })
            .collect();
        self.setup_log.push(Entry::RegistryValues {
            scope,
            values: records,
        });
        let mut failure = None;
        for (key, name, text, expand) in values {
            if let Err(error) = registry::write_text(scope, key, name, text, *expand) {
                failure = Some(format!("{key}: {error}"));
                break;
            }
        }
        match (kind, failure) {
            (ValuesKind::ComSpec, Some(detail)) => {
                return Err(SetupError::new("registry", format!("ComSpec: {detail}")));
            }
            (_, Some(detail)) => {
                self.warn(format!("{}: {detail}", describe_kind(kind)));
            }
            (ValuesKind::ComSpec, None) => {
                crate::sys::broadcast_environment_change();
                self.log.push(LogLine::answer("ComSpec", Tone::Plain));
            }
            (ValuesKind::FileTypes, None) => {
                self.log
                    .push(LogLine::answer(".bat, .cmd and .ps1", Tone::Plain));
            }
            (ValuesKind::Ifeo, None) => {
                self.log
                    .push(LogLine::answer("Image File Execution Options", Tone::Plain));
            }
        }
        Ok(())
    }

    /// The entries of the setup log of an earlier installation that registered values of this scope,
    /// with their kind.
    fn earlier_values(&self) -> Vec<(Entry, ValuesKind)> {
        let scope = self.scope;
        entries_of(&self.layout.setup_log(), |entry| {
            matches!(entry, Entry::RegistryValues { .. })
        })
        .into_iter()
        .filter_map(|entry| match &entry {
            Entry::RegistryValues {
                scope: found,
                values,
            } if *found == scope => {
                let kind = values_kind(values);
                Some((entry, kind))
            }
            _ => None,
        })
        .collect()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
