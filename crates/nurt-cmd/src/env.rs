// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::env
// Responsibility:   Environment variables of the cmd interpreter and its dynamic variables.
// Dependencies:     jiff, limits
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Environment variables of the cmd interpreter and its dynamic variables.
//!
//! [`Environment`] stores the variables that a batch file sets. Names are
//! compared without regard to case, the spelling of the first definition is
//! kept, and listings are in alphabetical order, as in `cmd.exe`. Names that
//! begin with `=` (`=C:`, `=ExitCode`) are hidden: they are stored and can be
//! read but [`Environment::visible`] omits them, which is how `set` omits them.
//!
//! The variables that `cmd.exe` computes on every read (`CD`, `DATE`,
//! `TIME`, `RANDOM`, `ERRORLEVEL`, `CMDEXTVERSION`, `CMDCMDLINE`,
//! `HIGHESTNUMANODENUMBER`) come from a [`DynamicVariables`] provider and
//! apply only while no stored variable has the same name.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::limits::{MAX_VARIABLE_LENGTH, utf16_length};

/// Source of the variables that `cmd.exe` computes on every read.
///
/// The names passed to [`DynamicVariables::value`] are in upper case.
pub trait DynamicVariables {
    /// Value of the dynamic variable `name`, or `None` when `name` is not a
    /// dynamic variable of this provider.
    fn value(&self, name: &str) -> Option<String>;
}

/// Provider without dynamic variables.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoDynamicVariables;

impl DynamicVariables for NoDynamicVariables {
    /// Returns no value, because the source holds no variables.
    fn value(&self, _name: &str) -> Option<String> {
        None
    }
}

/// Provider of the dynamic variables of `cmd.exe` backed by the process.
///
/// `ERRORLEVEL` and `CMDCMDLINE` are state of the interpreter and are set
/// with [`SystemDynamicVariables::set_error_level`] and
/// [`SystemDynamicVariables::set_command_line`]; the other variables are
/// read from the system on every call.
#[derive(Debug)]
pub struct SystemDynamicVariables {
    error_level: i32,
    command_line: String,
    random_state: AtomicU32,
}

impl SystemDynamicVariables {
    /// Creates a provider with `ERRORLEVEL` 0 and an empty `CMDCMDLINE`.
    #[must_use]
    pub fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9, |elapsed| elapsed.subsec_nanos());
        Self {
            error_level: 0,
            command_line: String::new(),
            random_state: AtomicU32::new(seed | 1),
        }
    }

    /// Sets the value read as `%ERRORLEVEL%`.
    pub fn set_error_level(&mut self, error_level: i32) {
        self.error_level = error_level;
    }

    /// Sets the value read as `%CMDCMDLINE%`.
    pub fn set_command_line(&mut self, command_line: &str) {
        command_line.clone_into(&mut self.command_line);
    }

    /// Next pseudo-random number in `0..=32767`, the range of `%RANDOM%`.
    fn next_random(&self) -> u32 {
        let mut state = self.random_state.load(Ordering::Relaxed);
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        self.random_state.store(state, Ordering::Relaxed);
        state % 32768
    }
}

impl Default for SystemDynamicVariables {
    /// Creates the default environment.
    fn default() -> Self {
        Self::new()
    }
}

impl DynamicVariables for SystemDynamicVariables {
    /// Returns the value of the dynamic variable of the name.
    fn value(&self, name: &str) -> Option<String> {
        match name {
            "CD" => std::env::current_dir()
                .ok()
                .map(|directory| directory.to_string_lossy().into_owned()),
            "DATE" => Some(
                jiff::ZonedDateTime::now()
                    .strftime("%a %m/%d/%Y")
                    .to_string(),
            ),
            "TIME" => Some(current_time()),
            "RANDOM" => Some(self.next_random().to_string()),
            "ERRORLEVEL" => Some(self.error_level.to_string()),
            "CMDEXTVERSION" => Some("2".to_owned()),
            "CMDCMDLINE" => Some(self.command_line.clone()),
            "HIGHESTNUMANODENUMBER" => Some("0".to_owned()),
            _ => None,
        }
    }
}

/// Local time in the form of `%TIME%`: `H:MM:SS.CC` with a leading space for
/// hours below 10.
fn current_time() -> String {
    let now = jiff::ZonedDateTime::now();
    format!(
        "{:>2}:{:02}:{:02}.{:02}",
        now.hour(),
        now.minute(),
        now.second(),
        now.subsec_nanosecond() / 10_000_000
    )
}

/// Reason why a variable cannot be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvironmentError {
    /// The name is empty.
    EmptyName,
    /// The name contains `=` after its first character.
    InvalidName,
    /// The value is longer than [`MAX_VARIABLE_LENGTH`] UTF-16 code units.
    ValueTooLong,
}

impl fmt::Display for EnvironmentError {
    /// Writes the description of the error.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::EmptyName => "The syntax of the command is incorrect.",
            Self::InvalidName => "The syntax of the command is incorrect.",
            Self::ValueTooLong => "Environment variable value is too long.",
        };
        formatter.write_str(text)
    }
}

impl std::error::Error for EnvironmentError {}

/// One stored variable: the spelling of the name and the value.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    name: String,
    value: String,
}

/// Environment variables of one interpreter state.
///
/// The type is cheap to clone, which `setlocal` relies on to save a
/// snapshot.
///
/// # Examples
///
/// ```
/// use nurt_cmd::env::Environment;
///
/// let mut environment = Environment::new();
/// environment.set("Path", "C:\\bin").unwrap();
/// assert_eq!(environment.get("PATH"), Some("C:\\bin"));
/// environment.set("path", "C:\\other").unwrap();
/// let names: Vec<&str> = environment.iter().map(|(name, _)| name).collect();
/// assert_eq!(names, ["Path"]);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Environment {
    entries: BTreeMap<String, Entry>,
}

impl Environment {
    /// Creates an empty environment.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an environment from name and value pairs. Pairs with an
    /// invalid name or a value that is too long are skipped, as the system
    /// skips them when it builds an environment block.
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut environment = Self::new();
        for (name, value) in pairs {
            environment.set(name.as_ref(), value.as_ref()).ok();
        }
        environment
    }

    /// Creates an environment from the variables of the current process.
    #[must_use]
    pub fn from_process() -> Self {
        Self::from_pairs(std::env::vars_os().map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        }))
    }

    /// Key under which `name` is stored: the name in upper case.
    fn key(name: &str) -> String {
        name.to_uppercase()
    }

    /// Value of the stored variable `name`, ignoring dynamic variables.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .get(&Self::key(name))
            .map(|entry| entry.value.as_str())
    }

    /// Spelling under which the stored variable `name` was first defined.
    #[must_use]
    pub fn spelling(&self, name: &str) -> Option<&str> {
        self.entries
            .get(&Self::key(name))
            .map(|entry| entry.name.as_str())
    }

    /// Value of `name`: the stored variable when it is defined, otherwise the
    /// dynamic variable of `dynamic` with that name.
    #[must_use]
    pub fn lookup(&self, name: &str, dynamic: &dyn DynamicVariables) -> Option<String> {
        if let Some(value) = self.get(name) {
            return Some(value.to_owned());
        }
        dynamic.value(&Self::key(name))
    }

    /// Whether a variable `name` is stored.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(&Self::key(name))
    }

    /// Defines the variable `name`. An empty `value` removes the variable, as
    /// `set name=` does. A variable that exists keeps its spelling.
    ///
    /// # Errors
    ///
    /// Returns [`EnvironmentError`] when the name is empty or contains `=`
    /// after its first character, or when the value is longer than
    /// [`MAX_VARIABLE_LENGTH`] UTF-16 code units.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), EnvironmentError> {
        if name.is_empty() {
            return Err(EnvironmentError::EmptyName);
        }
        if name.chars().skip(1).any(|c| c == '=') {
            return Err(EnvironmentError::InvalidName);
        }
        if utf16_length(value) > MAX_VARIABLE_LENGTH {
            return Err(EnvironmentError::ValueTooLong);
        }
        let key = Self::key(name);
        if value.is_empty() {
            self.entries.remove(&key);
            return Ok(());
        }
        match self.entries.get_mut(&key) {
            Some(entry) => value.clone_into(&mut entry.value),
            None => {
                self.entries.insert(
                    key,
                    Entry {
                        name: name.to_owned(),
                        value: value.to_owned(),
                    },
                );
            }
        }
        Ok(())
    }

    /// Removes the variable `name`; returns whether it was defined.
    pub fn remove(&mut self, name: &str) -> bool {
        self.entries.remove(&Self::key(name)).is_some()
    }

    /// Number of stored variables, hidden ones included.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no variable is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// All stored variables in alphabetical order, hidden ones included.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .values()
            .map(|entry| (entry.name.as_str(), entry.value.as_str()))
    }

    /// Stored variables whose name does not begin with `=`, in alphabetical
    /// order: the listing of `set` without arguments.
    pub fn visible(&self) -> impl Iterator<Item = (&str, &str)> {
        self.iter().filter(|(name, _)| !name.starts_with('='))
    }

    /// Visible variables whose name begins with `prefix`, without regard to
    /// case: the listing of `set prefix`.
    #[must_use]
    pub fn with_prefix(&self, prefix: &str) -> Vec<(&str, &str)> {
        let wanted = Self::key(prefix);
        self.visible()
            .filter(|(name, _)| Self::key(name).starts_with(&wanted))
            .collect()
    }

    /// Current directory stored for `drive` in the hidden variable `=X:`.
    #[must_use]
    pub fn drive_directory(&self, drive: char) -> Option<&str> {
        self.get(&drive_variable(drive))
    }

    /// Stores `directory` as the current directory of `drive`.
    pub fn set_drive_directory(&mut self, drive: char, directory: &str) {
        self.set(&drive_variable(drive), directory).ok();
    }

    /// Stores the exit code of the last `exit` in the hidden variable
    /// `=ExitCode` as eight hexadecimal digits, and `=ExitCodeAscii` when the
    /// code is a printable ASCII character.
    pub fn set_exit_code(&mut self, code: i32) {
        self.set("=ExitCode", &format!("{code:08X}")).ok();
        let ascii = u8::try_from(code)
            .ok()
            .filter(|byte| (0x20..0x7F).contains(byte))
            .map(|byte| char::from(byte).to_string())
            .unwrap_or_default();
        self.set("=ExitCodeAscii", &ascii).ok();
    }
}

/// Name of the hidden variable that holds the current directory of `drive`.
fn drive_variable(drive: char) -> String {
    format!("={}:", drive.to_ascii_uppercase())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
