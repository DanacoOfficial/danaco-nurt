// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::scope
// Responsibility:   Variables, functions, aliases, drives and locations of the session.
// Dependencies:     nurt_ps_syntax, indexmap
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Variables, scopes, functions, aliases, drives and locations.
//!
//! The scope stack is dynamic, as in PowerShell: a function sees the
//! variables of its caller. Assigning to a name that exists only in a parent
//! scope creates a variable in the current scope; `$script:` and `$global:`
//! select the scope explicitly.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use nurt_ps_syntax::{ScopeQualifier, VariablePath};

use crate::cmdlet::{
    CommandKind, CommandSummary, DriveInfo, PsLocation, SessionAccess, VariableInfo,
    VariableOptions,
};
use crate::error::{ErrorCategory, RuntimeError};
use crate::interp::{FunctionDef, Interp, Scope, VarOptions, Variable};
use crate::psobject::PsObject;
use crate::value::{PsArray, PsHashtable, ScriptBlockRef, Value, fold_case, new_cell};

/// Lexically normalizes a path: removes `.` and resolves `..`.
pub(crate) fn normalize_path(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let popped = result.pop();
                if !popped && !result.has_root() {
                    result.push("..");
                }
            }
            other => result.push(other.as_os_str()),
        }
    }
    if result.as_os_str().is_empty() {
        result.push(".");
    }
    result
}

/// Builds the error for the variable that is read only.
fn read_only_error(name: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.SessionStateUnauthorizedAccessException",
        format!("Cannot overwrite variable {name} because it is read-only or constant."),
    )
    .with_id("VariableNotWritable")
    .with_category(ErrorCategory::WriteError)
}

impl Interp {
    /// Pushes a new scope.
    pub(crate) fn push_scope(&mut self, is_script: bool) {
        self.scopes.push(Scope::new(is_script));
    }

    /// Pops the innermost scope; the global scope stays.
    pub(crate) fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    /// The scope selected by a qualifier.
    pub(crate) fn scope_for(&self, qualifier: Option<ScopeQualifier>) -> Scope {
        match qualifier {
            Some(ScopeQualifier::Global) => self.global_scope(),
            Some(ScopeQualifier::Script) => self
                .scopes
                .iter()
                .rev()
                .find(|scope| scope.is_script)
                .cloned()
                .unwrap_or_else(|| self.global_scope()),
            _ => self.current_scope(),
        }
    }

    /// The scope selected by the name used with `-Scope`: `Global`,
    /// `Script`, `Local`, `Private` or a number of parents.
    pub(crate) fn scope_by_name(&self, name: Option<&str>) -> Option<Scope> {
        match name.map(str::to_ascii_lowercase).as_deref() {
            None | Some("local") | Some("private") => Some(self.current_scope()),
            Some("global") => Some(self.global_scope()),
            Some("script") => Some(self.scope_for(Some(ScopeQualifier::Script))),
            Some(number) => {
                let parents: usize = number.parse().ok()?;
                let index = self.scopes.len().checked_sub(1 + parents)?;
                self.scopes.get(index).cloned()
            }
        }
    }

    /// Finds the variable in the scopes by the key and the qualifier.
    fn find_in_scopes(&self, key: &str, qualifier: Option<ScopeQualifier>) -> Option<Variable> {
        match qualifier {
            Some(ScopeQualifier::Global | ScopeQualifier::Script | ScopeQualifier::Local)
            | Some(ScopeQualifier::Private) => {
                let scope = self.scope_for(qualifier);

                scope.data.read().vars.get(key).cloned()
            }
            _ => {
                let top = self.scopes.len() - 1;
                for (index, scope) in self.scopes.iter().enumerate().rev() {
                    if let Some(found) = scope.data.read().vars.get(key) {
                        if found.options.private && index != top {
                            continue;
                        }
                        return Some(found.clone());
                    }
                }
                None
            }
        }
    }

    /// The variable named by `path`, from the scopes.
    pub(crate) fn find_variable(&self, path: &VariablePath) -> Option<Variable> {
        self.find_in_scopes(&fold_case(&path.name), path.scope)
    }

    /// Value of the variable named by `path`, with the automatic variables
    /// and the drives `env:`, `function:`, `variable:` and `alias:`.
    pub(crate) fn lookup_path(&self, path: &VariablePath) -> Option<Value> {
        if let Some(drive) = &path.drive {
            return match drive.to_ascii_lowercase().as_str() {
                "env" => self.env_get(&path.name).map(Value::from),
                "function" => self
                    .find_function(&path.name)
                    .map(|def| Value::ScriptBlock(def.block)),
                "variable" => self
                    .find_in_scopes(&fold_case(&path.name), None)
                    .map(|variable| variable.cell.read().clone()),
                "alias" => self
                    .aliases
                    .get(&fold_case(&path.name))
                    .map(|(_, t)| Value::from(t.as_str())),
                _ => None,
            };
        }
        if path.scope.is_none()
            && let Some(special) = self.special_variable(&path.name)
        {
            return Some(special);
        }
        let variable = self.find_variable(path)?;
        let value = variable.cell.read().clone();
        Some(value)
    }

    /// Value of a variable named by text, which may carry a qualifier.
    pub(crate) fn lookup_var(&self, name: &str) -> Option<Value> {
        let path = VariablePath::parse(name, false);
        self.lookup_path(&path)
    }

    /// Automatic variables computed from the state of the interpreter.
    fn special_variable(&self, name: &str) -> Option<Value> {
        let lower = name.to_ascii_lowercase();
        Some(match lower.as_str() {
            "null" => Value::Null,
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            "?" => Value::Bool(self.last_ok),
            "pwd" => {
                let text = self.location_text();
                Value::from(text)
            }
            "pid" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(std::process::id())),
            "home" => Value::from(self.home_dir().to_string_lossy().into_owned()),
            "args" => Value::array(self.frame().args.clone()),
            // Without pipeline input the host may give the script its own
            // `$input`, such as the lines of the standard input of `pwsh`.
            "input" => match &self.frame().input {
                Some(items) if !items.is_empty() => Value::array(items.clone()),
                _ => self.find_in_scopes(&fold_case("input"), None).map_or_else(
                    || Value::array(Vec::new()),
                    |variable| variable.cell.read().clone(),
                ),
            },
            "psboundparameters" => Value::Hashtable(self.frame().bound.clone()),
            "pscmdlet" => return self.frame().cmdlet.clone(),
            "this" => return self.frame().this.clone(),
            "psscriptroot" => {
                let file = self.frame().file.clone()?;
                let parent = file.parent()?.to_string_lossy().into_owned();
                Value::from(parent)
            }
            "pscommandpath" => {
                let file = self.frame().file.clone()?;
                Value::from(file.to_string_lossy().into_owned())
            }
            "myinvocation" => self.my_invocation(),
            "psculture" | "psuiculture" => Value::from("en-US"),
            _ => return None,
        })
    }

    /// `$MyInvocation` of the running frame.
    fn my_invocation(&self) -> Value {
        let frame = self.frame();
        let object = PsObject::custom();
        let command = PsObject::custom();
        command.set_note("Name", Value::from(frame.command.as_str()));
        command.set_note(
            "Path",
            match &frame.file {
                Some(file) => Value::from(file.to_string_lossy().into_owned()),
                None => Value::Null,
            },
        );
        command.set_note(
            "Definition",
            match &frame.file {
                Some(file) => Value::from(file.to_string_lossy().into_owned()),
                None => Value::from(frame.command.as_str()),
            },
        );
        let name = frame.command.clone();
        object.set_note("MyCommand", Value::Object(Arc::new(command)));
        object.set_note("InvocationName", Value::from(name.as_str()));
        object.set_note("BoundParameters", Value::Hashtable(frame.bound.clone()));
        object.set_note("UnboundArguments", Value::array(frame.args.clone()));
        object.set_note("ExpectingInput", Value::Bool(frame.expecting_input));
        object.set_note(
            "ScriptLineNumber",
            Value::Int32(num_traits::AsPrimitive::<i32>::as_(frame.span.start.line)),
        );
        object.set_note(
            "OffsetInLine",
            Value::Int32(num_traits::AsPrimitive::<i32>::as_(frame.span.start.column)),
        );
        object.set_note(
            "ScriptName",
            match &frame.file {
                Some(file) => Value::from(file.to_string_lossy().into_owned()),
                None => Value::from(""),
            },
        );
        object.set_note(
            "PSScriptRoot",
            match frame.file.as_ref().and_then(|file| file.parent()) {
                Some(parent) => Value::from(parent.to_string_lossy().into_owned()),
                None => Value::from(""),
            },
        );
        object.set_note(
            "PSCommandPath",
            match &frame.file {
                Some(file) => Value::from(file.to_string_lossy().into_owned()),
                None => Value::Null,
            },
        );
        object.set_note("Line", Value::from(self.current_position().line_text));
        Value::Object(Arc::new(object))
    }

    /// The home directory of the user.
    pub(crate) fn home_dir(&self) -> PathBuf {
        if let Some(home) = self.env_get("HOME") {
            return PathBuf::from(home);
        }
        if let Some(profile) = self.env_get("USERPROFILE") {
            return PathBuf::from(profile);
        }
        PathBuf::from("/")
    }

    /// The text of the current location, as `$PWD` prints it.
    pub(crate) fn location_text(&self) -> String {
        if self.location.provider == "FileSystem" {
            return self.location.path.clone();
        }
        format!("{}:{}", self.location.drive, self.location.path)
    }

    /// Defines or replaces a variable of the current scope without checks.
    pub(crate) fn set_plain(&mut self, name: &str, value: Value) {
        let scope = self.current_scope();
        let mut data = scope.data.write();
        let key = fold_case(name);
        match data.vars.get(&key) {
            Some(existing) => {
                *existing.cell.write() = value;
            }
            None => {
                data.vars.insert(
                    key,
                    Variable {
                        name: name.to_owned(),
                        cell: new_cell(value),
                        options: VarOptions::default(),
                        constraint: None,
                        validators: Vec::new(),
                        description: None,
                    },
                );
            }
        }
    }

    /// Defines a variable in the global scope.
    pub(crate) fn set_global(&mut self, name: &str, value: Value, options: VarOptions) {
        let scope = self.global_scope();
        scope.data.write().vars.insert(
            fold_case(name),
            Variable {
                name: name.to_owned(),
                cell: new_cell(value),
                options,
                constraint: None,
                validators: Vec::new(),
                description: None,
            },
        );
    }

    /// Declares a variable with options in a scope (`New-Variable`,
    /// `Set-Variable`).
    pub(crate) fn declare_var(
        &mut self,
        name: &str,
        value: Value,
        options: &VariableOptions,
    ) -> Result<(), RuntimeError> {
        let path = VariablePath::parse(name, false);
        if let Some(drive) = &path.drive {
            return self.assign_drive(drive, &path.name, value);
        }
        let scope = match &options.scope {
            Some(scope_name) => self
                .scope_by_name(Some(scope_name))
                .unwrap_or_else(|| self.scope_for(path.scope)),
            None => self.scope_for(path.scope),
        };
        let key = fold_case(&path.name);
        let mut data = scope.data.write();
        if let Some(existing) = data.vars.get(&key)
            && (existing.options.constant || (existing.options.read_only && !options.force))
        {
            return Err(read_only_error(&path.name));
        }
        let (constraint, validators) = match data.vars.get(&key) {
            Some(existing) => (existing.constraint.clone(), existing.validators.clone()),
            None => (None, Vec::new()),
        };
        data.vars.insert(
            key,
            Variable {
                name: path.name.clone(),
                cell: new_cell(value),
                options: Interp::var_options(options),
                constraint,
                validators,
                description: options.description.clone(),
            },
        );
        Ok(())
    }

    /// Assigns the value to the item of the drive.
    fn assign_drive(&mut self, drive: &str, name: &str, value: Value) -> Result<(), RuntimeError> {
        match drive.to_ascii_lowercase().as_str() {
            "env" => {
                let text = match &value {
                    Value::Null | Value::AutomationNull => None,
                    other => Some(self.text_of(other)),
                };
                self.env_set(name, text);
                Ok(())
            }
            "function" => match value {
                Value::ScriptBlock(block) => {
                    self.define_function(name, block, false);
                    Ok(())
                }
                other => {
                    let text = self.text_of(&other);
                    let converted = self.script_block_from_text(&text)?;
                    if let Value::ScriptBlock(block) = converted {
                        self.define_function(name, block, false);
                    }
                    Ok(())
                }
            },
            "alias" => {
                let target = self.text_of(&value);
                self.aliases
                    .insert(fold_case(name), (name.to_owned(), target));
                Ok(())
            }
            "variable" => {
                self.assign_var(&VariablePath::parse(name, false), value)?;
                Ok(())
            }
            other => Err(RuntimeError::new(
                "System.Management.Automation.DriveNotFoundException",
                format!("Cannot find drive. A drive with the name '{other}' does not exist."),
            )
            .with_id("DriveNotFound")
            .with_category(ErrorCategory::ObjectNotFound)),
        }
    }

    /// Assigns `value` to the variable named by `path`: converts to the
    /// type constraint, runs the validation attributes and creates the
    /// variable in the target scope when it does not exist there.
    pub(crate) fn assign_var(
        &mut self,
        path: &VariablePath,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if let Some(drive) = &path.drive {
            return self.assign_drive(drive, &path.name, value);
        }
        let key = fold_case(&path.name);
        if matches!(
            key.as_str(),
            "?" | "NULL" | "TRUE" | "FALSE" | "PID" | "PWD" | "HOME"
        ) {
            if key == "NULL" {
                return Ok(());
            }
            return Err(read_only_error(&path.name));
        }
        let target_scope = match path.scope {
            Some(ScopeQualifier::Global) => self.global_scope(),
            Some(ScopeQualifier::Script) => self.scope_for(Some(ScopeQualifier::Script)),
            _ => self.current_scope(),
        };
        let existing = target_scope.data.read().vars.get(&key).cloned();
        match existing {
            Some(variable) => {
                if variable.options.constant || variable.options.read_only {
                    return Err(read_only_error(&path.name));
                }
                let mut value = value;
                if let Some(constraint) = &variable.constraint {
                    value = self.convert_value(&value, constraint)?;
                }
                for validator in &variable.validators {
                    self.run_validator(validator, &mut value)?;
                }
                *variable.cell.write() = value;
                Ok(())
            }
            None => {
                target_scope.data.write().vars.insert(
                    key,
                    Variable {
                        name: path.name.clone(),
                        cell: new_cell(value),
                        options: VarOptions::default(),
                        constraint: None,
                        validators: Vec::new(),
                        description: None,
                    },
                );
                Ok(())
            }
        }
    }

    /// Adds a type constraint and validators to a variable of the current
    /// scope (`[int]$x = 1`).
    pub(crate) fn constrain_var(
        &mut self,
        name: &str,
        constraint: Option<crate::types::TypeRef>,
        validators: Vec<Arc<crate::binder::Validator>>,
    ) {
        let scope = self.current_scope();
        let mut data = scope.data.write();
        let key = fold_case(name);
        let entry = data.vars.entry(key).or_insert_with(|| Variable {
            name: name.to_owned(),
            cell: new_cell(Value::Null),
            options: VarOptions::default(),
            constraint: None,
            validators: Vec::new(),
            description: None,
        });
        if constraint.is_some() {
            entry.constraint = constraint;
        }
        entry.validators.extend(validators);
    }

    /// Removes a variable; returns whether it existed.
    pub(crate) fn remove_var(
        &mut self,
        name: &str,
        scope: Option<&str>,
    ) -> Result<bool, RuntimeError> {
        let path = VariablePath::parse(name, false);
        if let Some(drive) = &path.drive {
            return Ok(match drive.to_ascii_lowercase().as_str() {
                "env" => {
                    let existed = self.env_get(&path.name).is_some();
                    self.env_set(&path.name, None);
                    existed
                }
                "function" => self.remove_function_named(&path.name),
                "alias" => self.aliases.shift_remove(&fold_case(&path.name)).is_some(),
                _ => false,
            });
        }
        let key = fold_case(&path.name);
        let targets: Vec<Scope> = match scope {
            Some(_) => self.scope_by_name(scope).into_iter().collect(),
            None => match path.scope {
                Some(qualifier) => vec![self.scope_for(Some(qualifier))],
                None => self.scopes.iter().rev().cloned().collect(),
            },
        };
        for target in targets {
            let mut data = target.data.write();
            if let Some(existing) = data.vars.get(&key) {
                if existing.options.constant {
                    return Err(RuntimeError::new(
                        "System.Management.Automation.SessionStateUnauthorizedAccessException",
                        format!(
                            "Cannot remove variable {} because it is constant or read-only. If the variable is read-only, try the operation again specifying the Force option.",
                            path.name
                        ),
                    )
                    .with_id("VariableNotRemovable")
                    .with_category(ErrorCategory::WriteError));
                }
                data.vars.remove(&key);
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The variables visible in a scope.
    pub(crate) fn variable_list(&self, scope: Option<&str>) -> Vec<VariableInfo> {
        let mut seen = std::collections::HashSet::new();
        let mut result = Vec::new();
        let scopes: Vec<Scope> = match scope {
            Some(_) => self.scope_by_name(scope).into_iter().collect(),
            None => self.scopes.iter().rev().cloned().collect(),
        };
        for scope in scopes {
            let data = scope.data.read();
            let mut entries: Vec<(&String, &Variable)> = data.vars.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for (key, variable) in entries {
                if seen.insert(key.clone()) {
                    result.push(VariableInfo {
                        name: variable.name.clone(),
                        value: variable.cell.read().clone(),
                        options: VariableOptions {
                            read_only: variable.options.read_only,
                            constant: variable.options.constant,
                            private: variable.options.private,
                            all_scope: variable.options.all_scope,
                            scope: None,
                            description: variable.description.clone(),
                            force: false,
                        },
                    });
                }
            }
        }
        result
    }

    /// The function named `name`, which may carry a scope qualifier.
    pub(crate) fn find_function(&self, name: &str) -> Option<FunctionDef> {
        let (qualifier, bare) = split_function_name(name);
        let key = fold_case(bare);
        match qualifier {
            Some(ScopeQualifier::Global)
            | Some(ScopeQualifier::Script)
            | Some(ScopeQualifier::Local) => {
                let scope = self.scope_for(qualifier);

                scope.data.read().funcs.get(&key).cloned()
            }
            _ => {
                for scope in self.scopes.iter().rev() {
                    if let Some(found) = scope.data.read().funcs.get(&key) {
                        return Some(found.clone());
                    }
                }
                None
            }
        }
    }

    /// Defines a function in the current scope, or in the scope the name
    /// qualifier selects.
    pub(crate) fn define_function(&mut self, name: &str, block: ScriptBlockRef, is_filter: bool) {
        let (qualifier, bare) = split_function_name(name);
        let scope = self.scope_for(qualifier);
        scope.data.write().funcs.insert(
            fold_case(bare),
            FunctionDef {
                name: bare.to_owned(),
                block,
                is_filter,
                module: None,
            },
        );
    }

    /// Removes a function from the innermost scope that defines it.
    pub(crate) fn remove_function_named(&mut self, name: &str) -> bool {
        let (_, bare) = split_function_name(name);
        let key = fold_case(bare);
        for scope in self.scopes.iter().rev() {
            if scope.data.write().funcs.remove(&key).is_some() {
                return true;
            }
        }
        false
    }

    /// Every function visible from the current scope.
    pub(crate) fn function_list(&self) -> Vec<FunctionDef> {
        let mut seen = std::collections::HashSet::new();
        let mut result = Vec::new();
        for scope in self.scopes.iter().rev() {
            let data = scope.data.read();
            let mut entries: Vec<(&String, &FunctionDef)> = data.funcs.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for (key, def) in entries {
                if seen.insert(key.clone()) {
                    result.push(def.clone());
                }
            }
        }
        result
    }

    /// The target of the alias `name`.
    pub(crate) fn alias_target(&self, name: &str) -> Option<String> {
        if let Some((_, target)) = self.aliases.get(&fold_case(name)) {
            return Some(target.clone());
        }
        None
    }

    /// Resolves a file system path as a script writes it.
    pub(crate) fn resolve_fs_path(&self, path: &str) -> PathBuf {
        let expanded: PathBuf = if path == "~" {
            self.home_dir()
        } else if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
            self.home_dir().join(rest)
        } else {
            PathBuf::from(path)
        };
        let absolute = if expanded.is_absolute() {
            expanded
        } else {
            self.fs_dir.join(expanded)
        };
        normalize_path(&absolute)
    }

    /// Creates the drives of a new session.
    pub(crate) fn initial_drives(platform: crate::context::Platform) -> Vec<DriveInfo> {
        let mut drives = Vec::new();
        if platform == crate::context::Platform::Windows {
            drives.push(DriveInfo {
                name: "C".to_owned(),
                provider: "FileSystem".to_owned(),
                root: "C:\\".to_owned(),
                description: String::new(),
            });
        } else {
            drives.push(DriveInfo {
                name: "/".to_owned(),
                provider: "FileSystem".to_owned(),
                root: "/".to_owned(),
                description: "root".to_owned(),
            });
        }
        for (name, provider, description) in [
            ("Alias", "Alias", ""),
            ("Env", "Environment", ""),
            ("Function", "Function", ""),
            ("Variable", "Variable", ""),
        ] {
            drives.push(DriveInfo {
                name: name.to_owned(),
                provider: provider.to_owned(),
                root: String::new(),
                description: description.to_owned(),
            });
        }
        drives
    }
}

/// Splits `global:name` into the qualifier and the name.
pub(crate) fn split_function_name(name: &str) -> (Option<ScopeQualifier>, &str) {
    if let Some((prefix, rest)) = name.split_once(':')
        && let Some(qualifier) = ScopeQualifier::from_name(prefix)
    {
        return (Some(qualifier), rest);
    }
    (None, name)
}

impl SessionAccess for Interp {
    /// Returns the value of the variable.
    fn get_variable(&self, name: &str) -> Option<Value> {
        self.lookup_var(name)
    }

    /// Sets the value of the variable.
    fn set_variable(
        &mut self,
        name: &str,
        value: Value,
        options: &VariableOptions,
    ) -> Result<(), RuntimeError> {
        let path = VariablePath::parse(name, false);
        let simple = options == &VariableOptions::default();
        if simple && path.drive.is_none() {
            return self.assign_var(&path, value);
        }
        self.declare_var(name, value, options)
    }

    /// Removes the variable and returns whether it existed.
    fn remove_variable(&mut self, name: &str, scope: Option<&str>) -> Result<bool, RuntimeError> {
        self.remove_var(name, scope)
    }

    /// Returns the variables of the scope.
    fn variables(&self, scope: Option<&str>) -> Vec<VariableInfo> {
        self.variable_list(scope)
    }

    /// Returns the current location.
    fn location(&self) -> PsLocation {
        self.location.clone()
    }

    /// Sets the current location.
    fn set_location(&mut self, location: PsLocation) {
        if location.provider == "FileSystem" {
            self.fs_dir = PathBuf::from(&location.path);
        }
        self.location = location;
    }

    /// Returns the location stack with the name.
    fn location_stack(&mut self, name: Option<&str>) -> &mut Vec<PsLocation> {
        self.stacks
            .entry(name.unwrap_or("").to_ascii_lowercase())
            .or_default()
    }

    /// Returns the drives of the session.
    fn drives(&self) -> Vec<DriveInfo> {
        self.drives.clone()
    }

    /// Adds the drive to the session.
    fn add_drive(&mut self, drive: DriveInfo) -> Result<(), RuntimeError> {
        if self
            .drives
            .iter()
            .any(|existing| existing.name.eq_ignore_ascii_case(&drive.name))
        {
            return Err(RuntimeError::new(
                "System.Management.Automation.SessionStateException",
                format!("A drive with the name '{}' already exists.", drive.name),
            )
            .with_id("DriveAlreadyExists")
            .with_category(ErrorCategory::ResourceExists));
        }
        self.drives.push(drive);
        Ok(())
    }

    /// Removes the drive and returns whether it existed.
    fn remove_drive(&mut self, name: &str) -> bool {
        let before = self.drives.len();
        self.drives
            .retain(|drive| !drive.name.eq_ignore_ascii_case(name));
        before != self.drives.len()
    }

    /// Returns the target of the alias.
    fn get_alias(&self, name: &str) -> Option<String> {
        self.alias_target(name)
            .or_else(|| self.shared.commands.alias_target(name).map(str::to_owned))
    }

    /// Sets the alias to the target.
    fn set_alias(
        &mut self,
        name: &str,
        target: &str,
        options: &VariableOptions,
    ) -> Result<(), RuntimeError> {
        let _ = options;
        self.aliases
            .insert(fold_case(name), (name.to_owned(), target.to_owned()));
        Ok(())
    }

    /// Removes the alias and returns whether it existed.
    fn remove_alias(&mut self, name: &str) -> bool {
        self.aliases.shift_remove(&fold_case(name)).is_some()
    }

    /// Returns the aliases of the session.
    fn aliases(&self) -> Vec<(String, String)> {
        let mut list: Vec<(String, String)> = self
            .shared
            .commands
            .aliases()
            .map(|(alias, target)| (alias.to_owned(), target.to_owned()))
            .collect();
        for (alias, target) in self.aliases.values() {
            list.retain(|(existing, _)| !existing.eq_ignore_ascii_case(alias));
            list.push((alias.clone(), target.clone()));
        }
        list
    }

    /// Returns the function with the name.
    fn get_function(&self, name: &str) -> Option<ScriptBlockRef> {
        self.find_function(name).map(|def| def.block)
    }

    /// Defines the function with the body.
    fn set_function(&mut self, name: &str, body: ScriptBlockRef) {
        let is_filter = body.is_filter;
        self.define_function(name, body, is_filter);
    }

    /// Removes the function and returns whether it existed.
    fn remove_function(&mut self, name: &str) -> bool {
        self.remove_function_named(name)
    }

    /// Returns the commands that match the pattern and the kinds.
    fn find_commands(&self, pattern: &str, kinds: &[CommandKind]) -> Vec<CommandSummary> {
        self.discover_commands(pattern, kinds)
    }

    /// Runs the script text and returns its output.
    fn invoke_text(&mut self, script: &str) -> Result<Vec<Value>, RuntimeError> {
        self.run_text_in_scope(script)
            .map_err(|flow| flow.into_error())
    }

    /// Invokes the command with the arguments.
    fn invoke_command(
        &mut self,
        name: &str,
        args: Vec<Value>,
        input: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        self.call_command_by_name(name, args, input)
            .map_err(|flow| flow.into_error())
    }
}

/// An array value of the items.
pub(crate) fn array_of(items: Vec<Value>) -> Value {
    Value::Array(PsArray::new(items))
}

/// An empty hashtable value.
pub(crate) fn new_table() -> PsHashtable {
    PsHashtable::new(false)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
