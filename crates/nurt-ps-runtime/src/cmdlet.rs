// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::cmdlet
// Responsibility:   Cmdlets written in Rust and their access to the session.
// Dependencies:     indexmap
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Cmdlets written in Rust and their access to the session.
//!
//! A cmdlet declares its parameters in [`CmdletInfo`]; the runtime binds the
//! arguments of a command (named, positional, splatted, from the pipeline by
//! value and by property name), converts them to the declared types,
//! validates mandatory parameters and parameter sets, handles the common
//! parameters (`-ErrorAction`, `-WhatIf`, `-Verbose`, `-OutVariable` and the
//! others) and calls the blocks of a fresh [`CmdletInstance`]: `begin` once,
//! `process` once per pipeline object (once without input when the command
//! is first in the pipeline), `end` once.

use std::path::PathBuf;

use indexmap::IndexMap;

use crate::context::{CallContext, Platform};
use crate::error::RuntimeError;
use crate::value::{ScriptBlockRef, Value};

/// Bound parameters by their declared names, in binding order; switch
/// parameters are [`Value::Switch`].
pub type BoundParameters = IndexMap<String, Value>;

/// Declaration of one cmdlet parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParameterSpec {
    /// Name without the dash, as `Get-Help` shows it.
    pub name: &'static str,
    /// Other names (`[Alias()]`), such as `PSPath` and `LP` for
    /// `LiteralPath`.
    pub aliases: &'static [&'static str],
    /// Type name as written in a cast: `string`, `string[]`, `switch`,
    /// `int`, `scriptblock`, `object`, `hashtable`, `System.Text.Encoding`.
    pub type_name: &'static str,
    /// Position for positional binding, starting at 0.
    pub position: Option<u32>,
    /// `Mandatory`.
    pub mandatory: bool,
    /// `ValueFromPipeline`.
    pub from_pipeline: bool,
    /// `ValueFromPipelineByPropertyName`.
    pub from_pipeline_by_property_name: bool,
    /// `ValueFromRemainingArguments`.
    pub from_remaining_arguments: bool,
    /// Parameter sets the parameter belongs to; empty means every set.
    pub parameter_sets: &'static [&'static str],
    /// `[ValidateSet()]` values, compared without regard to case; empty
    /// means no restriction.
    pub validate_set: &'static [&'static str],
}

impl ParameterSpec {
    /// A named, optional parameter of type `type_name` in every set.
    #[must_use]
    pub const fn new(name: &'static str, type_name: &'static str) -> Self {
        ParameterSpec {
            name,
            aliases: &[],
            type_name,
            position: None,
            mandatory: false,
            from_pipeline: false,
            from_pipeline_by_property_name: false,
            from_remaining_arguments: false,
            parameter_sets: &[],
            validate_set: &[],
        }
    }

    /// A switch parameter.
    #[must_use]
    pub const fn switch(name: &'static str) -> Self {
        ParameterSpec::new(name, "switch")
    }

    /// Sets the aliases.
    #[must_use]
    pub const fn aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }

    /// Sets the position.
    #[must_use]
    pub const fn position(mut self, position: u32) -> Self {
        self.position = Some(position);
        self
    }

    /// Makes the parameter mandatory.
    #[must_use]
    pub const fn mandatory(mut self) -> Self {
        self.mandatory = true;
        self
    }

    /// Binds the parameter from pipeline objects.
    #[must_use]
    pub const fn from_pipeline(mut self) -> Self {
        self.from_pipeline = true;
        self
    }

    /// Binds the parameter from the property of the same name (or alias) of
    /// pipeline objects.
    #[must_use]
    pub const fn from_property(mut self) -> Self {
        self.from_pipeline_by_property_name = true;
        self
    }

    /// Collects the remaining arguments.
    #[must_use]
    pub const fn remaining(mut self) -> Self {
        self.from_remaining_arguments = true;
        self
    }

    /// Restricts the parameter to parameter sets.
    #[must_use]
    pub const fn sets(mut self, sets: &'static [&'static str]) -> Self {
        self.parameter_sets = sets;
        self
    }

    /// Restricts the values.
    #[must_use]
    pub const fn one_of(mut self, values: &'static [&'static str]) -> Self {
        self.validate_set = values;
        self
    }

    /// Whether the parameter is a switch.
    #[must_use]
    pub fn is_switch(&self) -> bool {
        self.type_name.eq_ignore_ascii_case("switch")
    }
}

/// `ConfirmImpact` of a cmdlet that supports `-WhatIf` and `-Confirm`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConfirmImpact {
    /// `None`.
    None,
    /// `Low`.
    Low,
    /// `Medium`, the default.
    #[default]
    Medium,
    /// `High`: confirmed by default (`$ConfirmPreference` is `High`).
    High,
}

/// Systems on which a cmdlet exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Platforms {
    /// Windows.
    pub windows: bool,
    /// Linux.
    pub linux: bool,
    /// macOS.
    pub macos: bool,
}

impl Platforms {
    /// Every system.
    pub const ALL: Platforms = Platforms {
        windows: true,
        linux: true,
        macos: true,
    };
    /// Windows only.
    pub const WINDOWS: Platforms = Platforms {
        windows: true,
        linux: false,
        macos: false,
    };
    /// Linux and macOS.
    pub const UNIX: Platforms = Platforms {
        windows: false,
        linux: true,
        macos: true,
    };

    /// Whether `platform` is included.
    #[must_use]
    pub const fn contains(self, platform: Platform) -> bool {
        match platform {
            Platform::Windows => self.windows,
            Platform::Linux => self.linux,
            Platform::MacOs => self.macos,
        }
    }
}

/// Declaration of a cmdlet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CmdletInfo {
    /// Name in the form `Verb-Noun`.
    pub name: &'static str,
    /// Module the cmdlet belongs to, such as `Microsoft.PowerShell.Utility`.
    pub module: &'static str,
    /// Built-in aliases (`gci`, `ls`, `dir` for `Get-ChildItem`). Aliases
    /// that PowerShell defines only on Windows (`ls`, `cat`, `cp`, `mv`,
    /// `rm`, `ps`, `kill`, `sort`, `sleep`, `diff`, `tee`, `write`, `man`,
    /// `mount`) are added by the runtime on Windows only.
    pub aliases: &'static [&'static str],
    /// Parameters.
    pub parameters: Vec<ParameterSpec>,
    /// `DefaultParameterSetName`.
    pub default_parameter_set: Option<&'static str>,
    /// `SupportsShouldProcess`: the cmdlet accepts `-WhatIf` and `-Confirm`.
    pub supports_should_process: bool,
    /// `ConfirmImpact`.
    pub confirm_impact: ConfirmImpact,
    /// `[OutputType()]` type names.
    pub output_types: &'static [&'static str],
    /// Systems on which the cmdlet exists; on others it is not visible.
    pub platforms: Platforms,
    /// One-sentence synopsis for `Get-Help`.
    pub synopsis: &'static str,
}

/// A cmdlet written in Rust.
pub trait Cmdlet: Send + Sync {
    /// Declaration of the cmdlet.
    fn info(&self) -> &CmdletInfo;

    /// A fresh instance for one command in one pipeline.
    fn create(&self) -> Box<dyn CmdletInstance>;
}

/// One running command of a cmdlet.
pub trait CmdletInstance: Send {
    /// The `begin` block.
    ///
    /// # Errors
    ///
    /// A terminating error.
    fn begin(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        let _ = cx;
        Ok(())
    }

    /// The `process` block, once per pipeline object; the object is
    /// [`CmdletContext::input`] and the parameters bound from it are in
    /// [`CmdletContext::bound`].
    ///
    /// # Errors
    ///
    /// A terminating error.
    fn process(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError>;

    /// The `end` block.
    ///
    /// # Errors
    ///
    /// A terminating error.
    fn end(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        let _ = cx;
        Ok(())
    }
}

/// A progress message of `Write-Progress`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgressRecord {
    /// `-Id`.
    pub activity_id: i32,
    /// `-ParentId`; `-1` for none.
    pub parent_activity_id: i32,
    /// `-Activity`.
    pub activity: String,
    /// `-Status`.
    pub status: String,
    /// `-CurrentOperation`.
    pub current_operation: Option<String>,
    /// `-PercentComplete`; `-1` for unknown.
    pub percent_complete: i32,
    /// `-SecondsRemaining`; `-1` for unknown.
    pub seconds_remaining: i32,
    /// `-Completed`.
    pub completed: bool,
}

/// Options of a variable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VariableOptions {
    /// `ReadOnly`: can be changed only with `-Force`.
    pub read_only: bool,
    /// `Constant`: cannot be changed or removed.
    pub constant: bool,
    /// `Private`: not visible in child scopes.
    pub private: bool,
    /// `AllScope`: copied into every new scope.
    pub all_scope: bool,
    /// Scope of the operation: `Global`, `Script`, `Local`, `Private` or a
    /// number of parent scopes (`0` is the current scope); `None` is the
    /// current scope.
    pub scope: Option<String>,
    /// `-Description`.
    pub description: Option<String>,
    /// `-Force`: change a read-only variable.
    pub force: bool,
}

/// A variable as `Get-Variable` returns it.
#[derive(Clone, Debug, PartialEq)]
pub struct VariableInfo {
    /// Name.
    pub name: String,
    /// Value.
    pub value: Value,
    /// Options.
    pub options: VariableOptions,
}

/// A location in a drive: `C:\Users`, `/home`, `Env:\`, `HKLM:\SOFTWARE`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsLocation {
    /// Drive name without the colon; `/` for the root drive on Unix.
    pub drive: String,
    /// Provider name: `FileSystem`, `Environment`, `Variable`, `Function`,
    /// `Alias`, `Registry`, `Certificate`.
    pub provider: String,
    /// Provider path: an absolute file system path for `FileSystem`, a path
    /// inside the drive for the others.
    pub path: String,
}

/// A drive as `Get-PSDrive` returns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveInfo {
    /// Name without the colon.
    pub name: String,
    /// Provider name.
    pub provider: String,
    /// Root of the drive.
    pub root: String,
    /// Description.
    pub description: String,
}

/// Kind of a command found by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandKind {
    /// An alias.
    Alias,
    /// A cmdlet written in Rust.
    Cmdlet,
    /// A function.
    Function,
    /// A filter.
    Filter,
    /// A `.ps1` script file.
    ExternalScript,
    /// A program found in `PATH`.
    Application,
}

/// A command as `Get-Command` returns it.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandSummary {
    /// Name.
    pub name: String,
    /// Kind.
    pub kind: CommandKind,
    /// Module name; empty for none.
    pub module: String,
    /// Alias target, script path or program path.
    pub definition: String,
    /// Path of a script or program.
    pub path: Option<PathBuf>,
}

/// Access of cmdlets to the state of the session: variables, aliases,
/// functions, drives, the location and command lookup.
///
/// Variable names may carry a scope qualifier (`global:x`); names are
/// compared without regard to case.
pub trait SessionAccess {
    /// Value of a variable visible in the current scope.
    fn get_variable(&self, name: &str) -> Option<Value>;

    /// Sets a variable.
    ///
    /// # Errors
    ///
    /// `SessionStateUnauthorizedAccessException` for a constant or read-only
    /// variable without `force`.
    fn set_variable(
        &mut self,
        name: &str,
        value: Value,
        options: &VariableOptions,
    ) -> Result<(), RuntimeError>;

    /// Removes a variable; `Ok(false)` when it does not exist.
    ///
    /// # Errors
    ///
    /// `SessionStateUnauthorizedAccessException` for a constant variable.
    fn remove_variable(&mut self, name: &str, scope: Option<&str>) -> Result<bool, RuntimeError>;

    /// Variables visible in the current scope (`scope` selects another
    /// scope as in [`VariableOptions::scope`]).
    fn variables(&self, scope: Option<&str>) -> Vec<VariableInfo>;

    /// Current location.
    fn location(&self) -> PsLocation;

    /// Sets the current location; the caller has validated it with the
    /// provider.
    fn set_location(&mut self, location: PsLocation);

    /// The location stack named `name` (`Push-Location -StackName`); `None`
    /// selects the default stack.
    fn location_stack(&mut self, name: Option<&str>) -> &mut Vec<PsLocation>;

    /// Drives of the session.
    fn drives(&self) -> Vec<DriveInfo>;

    /// Adds a drive (`New-PSDrive`).
    ///
    /// # Errors
    ///
    /// `SessionStateException` when a drive of that name exists.
    fn add_drive(&mut self, drive: DriveInfo) -> Result<(), RuntimeError>;

    /// Removes a drive; returns whether it existed.
    fn remove_drive(&mut self, name: &str) -> bool;

    /// Target of an alias.
    fn get_alias(&self, name: &str) -> Option<String>;

    /// Sets an alias (`Set-Alias`, `New-Alias`).
    ///
    /// # Errors
    ///
    /// `SessionStateUnauthorizedAccessException` for a read-only or constant
    /// alias without `force`.
    fn set_alias(
        &mut self,
        name: &str,
        target: &str,
        options: &VariableOptions,
    ) -> Result<(), RuntimeError>;

    /// Removes an alias; returns whether it existed.
    fn remove_alias(&mut self, name: &str) -> bool;

    /// Every alias and its target.
    fn aliases(&self) -> Vec<(String, String)>;

    /// The function named `name`.
    fn get_function(&self, name: &str) -> Option<ScriptBlockRef>;

    /// Defines or replaces a function.
    fn set_function(&mut self, name: &str, body: ScriptBlockRef);

    /// Removes a function; returns whether it existed.
    fn remove_function(&mut self, name: &str) -> bool;

    /// Commands whose names match the wildcard `pattern`, of the kinds in
    /// `kinds` (every kind when empty), as `Get-Command` lists them.
    fn find_commands(&self, pattern: &str, kinds: &[CommandKind]) -> Vec<CommandSummary>;

    /// Runs PowerShell text in the current scope (`Invoke-Expression`).
    ///
    /// # Errors
    ///
    /// Parse errors and the terminating error of the text.
    fn invoke_text(&mut self, script: &str) -> Result<Vec<Value>, RuntimeError>;

    /// Runs the command `name` with `args` (arguments as a script would
    /// write them, named parameters as `-Name` strings followed by values)
    /// and `input` as pipeline input, and returns its output; used by
    /// cmdlets that delegate (`Out-Host` to `Out-Default`, proxy commands).
    ///
    /// # Errors
    ///
    /// The terminating error of the command.
    fn invoke_command(
        &mut self,
        name: &str,
        args: Vec<Value>,
        input: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError>;
}

/// Context of a running cmdlet.
pub trait CmdletContext: CallContext {
    /// Name of the command as the script wrote it, alias resolved.
    fn command_name(&self) -> &str;

    /// Parameters bound for the current block and pipeline object.
    fn bound(&self) -> &BoundParameters;

    /// Whether the parameter `name` is bound.
    fn is_bound(&self, name: &str) -> bool {
        self.bound().contains_key(name)
    }

    /// Name of the selected parameter set.
    fn parameter_set(&self) -> &str;

    /// The current pipeline object in `process`; `None` when the command has
    /// no pipeline input.
    fn input(&self) -> Option<&Value>;

    /// Whether the command receives pipeline input
    /// (`$MyInvocation.ExpectingInput`).
    fn expecting_input(&self) -> bool;

    /// Writes an object to the success stream (`WriteObject`). An array is
    /// written as one object; use [`Self::write_enumerated`] to write its
    /// elements.
    ///
    /// # Errors
    ///
    /// `PipelineStoppedException` when the downstream commands stopped the
    /// pipeline; the cmdlet returns the error unchanged.
    fn write_object(&mut self, value: Value) -> Result<(), RuntimeError>;

    /// Writes each element of `values` (`WriteObject(x, true)`).
    ///
    /// # Errors
    ///
    /// As [`Self::write_object`].
    fn write_enumerated(&mut self, values: Vec<Value>) -> Result<(), RuntimeError> {
        for value in values {
            self.write_object(value)?;
        }
        Ok(())
    }

    /// Writes a non-terminating error (`WriteError`).
    ///
    /// # Errors
    ///
    /// The error itself when `-ErrorAction Stop` (or the preference) turns
    /// it into a terminating error; the cmdlet returns it unchanged.
    fn write_error(&mut self, error: RuntimeError) -> Result<(), RuntimeError>;

    /// Writes a warning.
    fn write_warning(&mut self, message: &str);

    /// Writes a verbose message.
    fn write_verbose(&mut self, message: &str);

    /// Writes a debug message.
    fn write_debug(&mut self, message: &str);

    /// Writes to the information stream (`Write-Information`, `Write-Host`
    /// with tag `PSHOST`).
    fn write_information(&mut self, data: Value, tags: &[String]);

    /// Writes a progress record.
    fn write_progress(&mut self, record: ProgressRecord);

    /// `ShouldProcess(target, action)`: `false` under `-WhatIf` (after
    /// printing `What if: Performing the operation "action" on target
    /// "target".`) or when the user declines under `-Confirm`.
    ///
    /// # Errors
    ///
    /// `PipelineStoppedException` when the user answers "Suspend" or
    /// presses Ctrl+C.
    fn should_process(&mut self, target: &str, action: &str) -> Result<bool, RuntimeError>;

    /// Whether `-WhatIf` is in effect for this command.
    fn what_if(&self) -> bool;

    /// `ShouldContinue(query, caption)`.
    ///
    /// # Errors
    ///
    /// `PipelineStoppedException` when the user stops the command.
    fn should_continue(&mut self, query: &str, caption: &str) -> Result<bool, RuntimeError>;

    /// Stops the commands before this one in the pipeline; used by
    /// `Select-Object -First` once it has enough objects.
    fn stop_upstream(&mut self);

    /// Access to the session state.
    fn session(&mut self) -> &mut dyn SessionAccess;
}

#[cfg(test)]
mod tests {
    use super::{ParameterSpec, Platforms};
    use crate::context::Platform;

    /// Covers the case: parameter builder sets fields.
    #[test]
    fn parameter_builder_sets_fields() {
        let path = ParameterSpec::new("Path", "string[]")
            .position(0)
            .from_pipeline()
            .from_property()
            .aliases(&["PSPath"]);
        assert_eq!(path.position, Some(0));
        assert!(path.from_pipeline && path.from_pipeline_by_property_name);
        assert!(!path.is_switch());
        assert!(ParameterSpec::switch("Force").is_switch());
    }

    /// Covers the case: platforms contain.
    #[test]
    fn platforms_contain() {
        assert!(Platforms::WINDOWS.contains(Platform::Windows));
        assert!(!Platforms::WINDOWS.contains(Platform::Linux));
        assert!(Platforms::ALL.contains(Platform::MacOs));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
