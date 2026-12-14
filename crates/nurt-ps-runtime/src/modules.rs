// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::modules
// Responsibility:   Execution of module plans: import, export, remove, automatic loading.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Modules.
//!
//! The loader of `nurt-ps-modules` finds a module and reads its manifest;
//! this file runs the resulting [`ModulePlan`]: the required modules first,
//! then the scripts of the module in a scope of their own, then the export
//! of the functions, aliases and variables the manifest and
//! `Export-ModuleMember` allow into the scope of the caller.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_ps_syntax::ast::{ScriptRequirements, UsingStatementAst};

use crate::error::{ErrorCategory, RuntimeError};
use crate::interp::{FunctionDef, Interp, LoadedModule, R, Scope};
use crate::module::{ModuleInfo, ModulePlan, ModuleSpec, ModuleType};
use crate::operators::wildcard_match;
use crate::psobject::{PsMember, PsObject};
use crate::value::{ScriptBlockRef, ScriptBlockValue, SessionStateId, Value, fold_case};

/// What `Export-ModuleMember` asked for in the module being loaded.
#[derive(Clone, Debug, Default)]
pub(crate) struct ExportRequest {
    /// Whether the module called `Export-ModuleMember`.
    pub(crate) explicit: bool,
    /// Function name patterns.
    pub(crate) functions: Vec<String>,
    /// Variable name patterns.
    pub(crate) variables: Vec<String>,
    /// Alias name patterns.
    pub(crate) aliases: Vec<String>,
}

/// Options of an import.
#[derive(Clone, Debug, Default)]
pub(crate) struct ImportOptions {
    /// `-Force`.
    pub(crate) force: bool,
    /// `-Global`.
    pub(crate) global: bool,
    /// `-Prefix`.
    pub(crate) prefix: Option<String>,
    /// `-Function`.
    pub(crate) functions: Vec<String>,
    /// `-Variable`.
    pub(crate) variables: Vec<String>,
    /// `-Alias`.
    pub(crate) aliases: Vec<String>,
    /// `-Cmdlet`.
    pub(crate) cmdlets: Vec<String>,
}

/// Builds the error for the module that was not found.
fn not_found(name: &str) -> RuntimeError {
    RuntimeError::new(
        "System.IO.FileNotFoundException",
        format!("The specified module '{name}' was not loaded because no valid module file was found in any module directory."),
    )
    .with_id("Modules_ModuleNotFound")
    .with_category(ErrorCategory::ResourceUnavailable)
}

/// Returns whether the name matches any of the patterns.
fn matches_any(patterns: &[String], name: &str) -> bool {
    patterns
        .iter()
        .any(|pattern| wildcard_match(pattern, name, true))
}

impl Interp {
    /// Returns the module search path.
    fn module_path(&self) -> String {
        self.env_get("PSModulePath").unwrap_or_default()
    }

    /// Imports the commands of a module the first time one of them is used.
    pub(crate) fn try_auto_load_module(&mut self, command: &str) -> R<bool> {
        let Some(loader) = self.shared.module_loader.clone() else {
            return Ok(false);
        };
        if self.flag_preference("PSDisableModuleAutoLoading") {
            return Ok(false);
        }
        let path = self.module_path();
        let Some(spec) = loader.find_command(&path, command) else {
            return Ok(false);
        };
        let already = self
            .shared
            .modules
            .lock()
            .iter()
            .any(|module| module.info.name.eq_ignore_ascii_case(&spec.name));
        if already {
            return Ok(false);
        }
        let options = ImportOptions {
            global: true,
            ..ImportOptions::default()
        };
        self.import_module(&spec, &options)?;
        Ok(true)
    }

    /// `using module`.
    pub(crate) fn using_module(&mut self, statement: &UsingStatementAst) -> R<()> {
        let mut spec = ModuleSpec::default();
        if let Some(name) = &statement.name {
            spec.name = name.value.clone();
        }
        if let Some(table) = &statement.module_specification {
            let value = self.eval_expr(&nurt_ps_syntax::ast::ExpressionAst::Hashtable(
                table.clone(),
            ))?;
            if let Value::Hashtable(table) = value {
                let read = |ip: &mut Interp, key: &str| -> Option<String> {
                    table.get_str(key).map(|v| ip.text_of(&v))
                };
                if let Some(name) = read(self, "ModuleName") {
                    spec.name = name;
                }
                spec.minimum_version = read(self, "ModuleVersion");
                spec.required_version = read(self, "RequiredVersion");
                spec.maximum_version = read(self, "MaximumVersion");
                spec.guid = read(self, "GUID");
            }
        }
        let relative = Path::new(&spec.name);
        if relative.extension().is_some()
            && !relative.is_absolute()
            && let Some(file) = self.frame().file.clone()
            && let Some(parent) = file.parent()
        {
            spec.name = parent.join(relative).to_string_lossy().into_owned();
        }
        let options = ImportOptions {
            global: false,
            ..ImportOptions::default()
        };
        self.import_module(&spec, &options)?;
        Ok(())
    }

    /// `#requires`.
    pub(crate) fn check_requirements(&mut self, requirements: &ScriptRequirements) -> R<()> {
        if let Some(version) = &requirements.required_version {
            let wanted: Vec<u32> = version
                .split('.')
                .filter_map(|part| part.trim().parse().ok())
                .collect();
            let have = [7u32, 5, 0];
            let mut too_new = false;
            for (index, number) in wanted.iter().enumerate() {
                let current = have.get(index).copied().unwrap_or(0);
                if *number > current {
                    too_new = true;
                    break;
                }
                if *number < current {
                    break;
                }
            }
            if too_new {
                return Err(crate::interp::Flow::from(
                    RuntimeError::runtime(format!(
                        "The script cannot be run because it contained a \"#requires\" statement for Windows PowerShell {version}. The version of Windows PowerShell that is installed is 7.5."
                    ))
                    .with_id("ScriptRequiresUnmatchedPSVersion"),
                ));
            }
        }
        if requirements
            .required_ps_editions
            .iter()
            .any(|e| e.eq_ignore_ascii_case("Desktop"))
            && !requirements
                .required_ps_editions
                .iter()
                .any(|e| e.eq_ignore_ascii_case("Core"))
        {
            return Err(crate::interp::Flow::from(
                RuntimeError::runtime(
                    "The script cannot be run because it contained a \"#requires\" statement for the PowerShell edition 'Desktop'. The current edition is 'Core'.",
                )
                .with_id("ScriptRequiresUnmatchedPSEdition"),
            ));
        }
        if !requirements.required_assemblies.is_empty() {
            return Err(crate::interp::Flow::from(RuntimeError::dotnet_unavailable(
                &requirements.required_assemblies.join(","),
            )));
        }
        let mut missing = Vec::new();
        for module in &requirements.required_modules {
            let spec = ModuleSpec {
                name: module.clone(),
                ..ModuleSpec::default()
            };
            let options = ImportOptions {
                global: true,
                ..ImportOptions::default()
            };
            if self.import_module(&spec, &options).is_err() {
                missing.push(module.clone());
            }
        }
        if !missing.is_empty() {
            return Err(crate::interp::Flow::from(
                RuntimeError::runtime(format!(
                    "The script cannot be run because the following modules that are specified by the \"#requires\" statements of the script are missing: {}.",
                    missing.join(", ")
                ))
                .with_id("ScriptRequiresMissingModules"),
            ));
        }
        Ok(())
    }

    /// Returns the exported name with the prefix.
    fn exported_name(prefix: &Option<String>, name: &str) -> String {
        match prefix {
            Some(prefix) if !prefix.is_empty() => match name.split_once('-') {
                Some((verb, noun)) => format!("{verb}-{prefix}{noun}"),
                None => format!("{prefix}{name}"),
            },
            _ => name.to_owned(),
        }
    }

    /// Imports the module `spec` names and returns its description.
    pub(crate) fn import_module(
        &mut self,
        spec: &ModuleSpec,
        options: &ImportOptions,
    ) -> R<ModuleInfo> {
        let Some(loader) = self.shared.module_loader.clone() else {
            return Err(crate::interp::Flow::from(not_found(&spec.name)));
        };
        let existing = self
            .shared
            .modules
            .lock()
            .iter()
            .find(|module| {
                module.info.name.eq_ignore_ascii_case(&spec.name)
                    || module.info.path == Path::new(&spec.name)
            })
            .cloned();
        if let Some(module) = existing {
            if !options.force {
                self.export_into_scope(&module, options);
                return Ok(module.info);
            }
            self.remove_module_named(&module.info.name);
        }
        let base = self.fs_dir.clone();
        let plan = loader.plan(spec, &self.module_path(), &base)?;
        let loaded = self.load_plan(&plan, options)?;
        self.export_into_scope(&loaded, options);
        Ok(loaded.info)
    }

    /// Loads the module of the plan.
    fn load_plan(&mut self, plan: &ModulePlan, options: &ImportOptions) -> R<LoadedModule> {
        if plan.info.module_type == ModuleType::Binary {
            return Err(crate::interp::Flow::from(
                RuntimeError::new(
                    "System.Management.Automation.RuntimeException",
                    format!(
                        "The binary module '{}' needs .NET and cannot be loaded.",
                        plan.info.name
                    ),
                )
                .with_id("BinaryModule")
                .with_nurt_code(crate::error::E_BINARY_MODULE),
            ));
        }
        for required in &plan.required_modules {
            let nested = ImportOptions {
                global: true,
                ..ImportOptions::default()
            };
            self.import_module(required, &nested)?;
        }
        for script in &plan.scripts_to_process {
            let parsed = crate::parse::parse_file(script)?;
            let block = Arc::new(ScriptBlockValue {
                ast: parsed.ast.clone(),
                source: parsed.source.clone(),
                file: Some(script.clone()),
                session_state: Some(self.frame().state),
                is_filter: false,
                captured: None,
            });
            self.run_block_simple(
                &block,
                None,
                None,
                Vec::new(),
                false,
                &mut crate::interp::Discard,
            )?;
        }
        let state = SessionStateId::next();
        let scope = Scope::new(true);
        self.module_state_scopes.insert(state.0, scope.clone());
        self.export_requests.push(ExportRequest::default());
        let result = self.run_module_scripts(plan, state, &scope);
        let request = self.export_requests.pop().unwrap_or_default();
        result?;
        let data = scope.data.read();
        let mut functions: Vec<String> = Vec::new();
        let mut variables: Vec<String> = Vec::new();
        for (key, function) in &data.funcs {
            let _ = key;
            let wanted = match &plan.exports.functions {
                Some(patterns) => matches_any(patterns, &function.name),
                None => !request.explicit || matches_any(&request.functions, &function.name),
            };
            if wanted
                && (!request.explicit
                    || matches_any(&request.functions, &function.name)
                    || plan.exports.functions.is_some())
            {
                functions.push(function.name.clone());
            }
        }
        for variable in data.vars.values() {
            let wanted = match &plan.exports.variables {
                Some(patterns) => matches_any(patterns, &variable.name),
                None => request.explicit && matches_any(&request.variables, &variable.name),
            };
            if wanted {
                variables.push(variable.name.clone());
            }
        }
        drop(data);
        let mut aliases: Vec<(String, String)> = Vec::new();
        for (name, target) in self.aliases.values() {
            let wanted = match &plan.exports.aliases {
                Some(patterns) => matches_any(patterns, name),
                None => request.explicit && matches_any(&request.aliases, name),
            };
            if wanted {
                aliases.push((name.clone(), target.clone()));
            }
        }
        functions.sort_by_key(|name| fold_case(name));
        let loaded = LoadedModule {
            info: plan.info.clone(),
            state,
            scope,
            functions,
            aliases,
            variables,
            prefix: options.prefix.clone(),
        };
        self.shared.modules.lock().push(loaded.clone());
        Ok(loaded)
    }

    /// Runs the scripts of the module.
    fn run_module_scripts(
        &mut self,
        plan: &ModulePlan,
        state: SessionStateId,
        scope: &Scope,
    ) -> R<()> {
        let saved_scopes = std::mem::take(&mut self.scopes);
        if let Some(global) = saved_scopes.first() {
            self.scopes.push(global.clone());
        }
        self.scopes.push(scope.clone());
        let mut result: R<()> = Ok(());
        let mut scripts: Vec<PathBuf> = Vec::new();
        for nested in &plan.nested_modules {
            if let Some(root) = &nested.root_script {
                scripts.push(root.clone());
            }
        }
        if let Some(root) = &plan.root_script {
            scripts.push(root.clone());
        }
        for path in scripts {
            let parsed = match crate::parse::parse_file(&path) {
                Ok(parsed) => parsed,
                Err(error) => {
                    result = Err(crate::interp::Flow::from(error));
                    break;
                }
            };
            let block = Arc::new(ScriptBlockValue {
                ast: parsed.ast.clone(),
                source: parsed.source.clone(),
                file: Some(path.clone()),
                session_state: Some(state),
                is_filter: false,
                captured: None,
            });
            let mut frame = crate::interp::Frame::new(
                parsed.source.clone(),
                Some(path.clone()),
                &plan.info.name,
            );
            frame.state = state;
            self.frames.push(frame);
            let run = self.run_block_simple(
                &block,
                None,
                None,
                Vec::new(),
                false,
                &mut crate::interp::Discard,
            );
            self.frames.pop();
            if let Err(error) = run {
                result = Err(error);
                break;
            }
        }
        self.scopes = saved_scopes;
        result
    }

    /// Makes the exports of a loaded module visible to the caller.
    pub(crate) fn export_into_scope(&mut self, module: &LoadedModule, options: &ImportOptions) {
        let target = if options.global {
            self.global_scope()
        } else {
            self.current_scope()
        };
        let source = module.scope.data.read();
        for name in &module.functions {
            if !options.functions.is_empty() && !matches_any(&options.functions, name) {
                continue;
            }
            if !options.cmdlets.is_empty() && options.functions.is_empty() {
                continue;
            }
            if let Some(function) = source.funcs.get(&fold_case(name)) {
                let shown = Interp::exported_name(&options.prefix, name);
                let mut copy: FunctionDef = function.clone();
                copy.name = shown.clone();
                copy.module = Some(module.info.name.clone());
                target.data.write().funcs.insert(fold_case(&shown), copy);
            }
        }
        for name in &module.variables {
            if !options.variables.is_empty() && !matches_any(&options.variables, name) {
                continue;
            }
            if let Some(variable) = source.vars.get(&fold_case(name)) {
                target
                    .data
                    .write()
                    .vars
                    .insert(fold_case(name), variable.clone());
            }
        }
        drop(source);
        for (alias, definition) in &module.aliases {
            if !options.aliases.is_empty() && !matches_any(&options.aliases, alias) {
                continue;
            }
            let shown = Interp::exported_name(&options.prefix, alias);
            self.aliases
                .insert(fold_case(&shown), (shown, definition.clone()));
        }
    }

    /// Removes a module and the commands it exported.
    pub(crate) fn remove_module_named(&mut self, name: &str) -> bool {
        let removed: Vec<LoadedModule> = {
            let mut modules = self.shared.modules.lock();
            let mut taken = Vec::new();
            modules.retain(|module| {
                if module.info.name.eq_ignore_ascii_case(name) {
                    taken.push(module.clone());
                    false
                } else {
                    true
                }
            });
            taken
        };
        for module in &removed {
            for scope in &self.scopes {
                let mut data = scope.data.write();
                data.funcs.retain(|_, function| {
                    function.module.as_deref() != Some(module.info.name.as_str())
                });
            }
            self.module_state_scopes.remove(&module.state.0);
        }
        !removed.is_empty()
    }

    /// Builds a dynamic module from a script block (`New-Module`).
    pub(crate) fn new_dynamic_module(
        &mut self,
        name: &str,
        block: &ScriptBlockRef,
        args: Vec<Value>,
        options: &ImportOptions,
    ) -> R<ModuleInfo> {
        let state = SessionStateId::next();
        let scope = Scope::new(true);
        self.module_state_scopes.insert(state.0, scope.clone());
        let module_block = Arc::new(ScriptBlockValue {
            ast: block.ast.clone(),
            source: block.source.clone(),
            file: block.file.clone(),
            session_state: Some(state),
            is_filter: false,
            captured: None,
        });
        self.export_requests.push(ExportRequest::default());
        let saved_scopes = std::mem::take(&mut self.scopes);
        if let Some(global) = saved_scopes.first() {
            self.scopes.push(global.clone());
        }
        self.scopes.push(scope.clone());
        let mut frame = crate::interp::Frame::new(block.source.clone(), block.file.clone(), name);
        frame.state = state;
        self.frames.push(frame);
        let run = self.run_block_simple(
            &module_block,
            None,
            None,
            args,
            false,
            &mut crate::interp::Discard,
        );
        self.frames.pop();
        self.scopes = saved_scopes;
        let request = self.export_requests.pop().unwrap_or_default();
        run?;
        let data = scope.data.read();
        let functions: Vec<String> = data
            .funcs
            .values()
            .filter(|f| !request.explicit || matches_any(&request.functions, &f.name))
            .map(|f| f.name.clone())
            .collect();
        let variables: Vec<String> = data
            .vars
            .values()
            .filter(|v| request.explicit && matches_any(&request.variables, &v.name))
            .map(|v| v.name.clone())
            .collect();
        drop(data);
        let info = ModuleInfo {
            name: name.to_owned(),
            path: PathBuf::from(name),
            module_base: self.fs_dir.clone(),
            version: "0.0".to_owned(),
            module_type: ModuleType::Dynamic,
            guid: None,
            description: None,
            author: None,
            company_name: None,
            copyright: None,
            powershell_version: None,
            compatible_ps_editions: Vec::new(),
            private_data: Value::Null,
            declared_commands: None,
        };
        let loaded = LoadedModule {
            info: info.clone(),
            state,
            scope,
            functions,
            aliases: Vec::new(),
            variables,
            prefix: options.prefix.clone(),
        };
        self.export_into_scope(&loaded, options);
        self.shared.modules.lock().push(loaded);
        Ok(info)
    }

    /// The object `Get-Module` and `Import-Module -PassThru` return.
    pub(crate) fn module_object(&self, info: &ModuleInfo, functions: &[String]) -> Value {
        let object = PsObject::custom();
        object.insert_type_name("System.Management.Automation.PSModuleInfo");
        object.set_note("Name", Value::from(info.name.as_str()));
        object.set_note(
            "Path",
            Value::from(info.path.to_string_lossy().into_owned()),
        );
        object.set_note(
            "ModuleBase",
            Value::from(info.module_base.to_string_lossy().into_owned()),
        );
        object.set_note("Version", Value::from(info.version.as_str()));
        object.set_note(
            "ModuleType",
            Value::from(match info.module_type {
                ModuleType::Script => "Script",
                ModuleType::Manifest => "Manifest",
                ModuleType::Binary => "Binary",
                ModuleType::Dynamic => "Script",
            }),
        );
        object.set_note(
            "Description",
            match &info.description {
                Some(text) => Value::from(text.as_str()),
                None => Value::from(""),
            },
        );
        object.set_note(
            "Author",
            match &info.author {
                Some(text) => Value::from(text.as_str()),
                None => Value::Null,
            },
        );
        object.set_note(
            "Guid",
            match &info.guid {
                Some(text) => Value::from(text.as_str()),
                None => Value::Null,
            },
        );
        object.set_note("PrivateData", info.private_data.clone());
        let names: Vec<Value> = functions.iter().map(|n| Value::from(n.as_str())).collect();
        object.set_note("ExportedCommands", Value::array(names.clone()));
        object.set_note("ExportedFunctions", Value::array(names));
        object.set_member(PsMember::MemberSet {
            name: "PSStandardMembers".to_owned(),
            members: vec![PsMember::PropertySet {
                name: "DefaultDisplayPropertySet".to_owned(),
                properties: vec![
                    "ModuleType".to_owned(),
                    "Version".to_owned(),
                    "Name".to_owned(),
                    "ExportedCommands".to_owned(),
                ],
            }],
        });
        Value::Object(Arc::new(object))
    }

    /// `Export-ModuleMember`.
    pub(crate) fn export_members(
        &mut self,
        functions: Vec<String>,
        variables: Vec<String>,
        aliases: Vec<String>,
    ) -> R<()> {
        match self.export_requests.last_mut() {
            Some(request) => {
                request.explicit = true;
                request.functions.extend(functions);
                request.variables.extend(variables);
                request.aliases.extend(aliases);
                Ok(())
            }
            None => Err(crate::interp::Flow::from(
                RuntimeError::runtime(
                    "The Export-ModuleMember cmdlet can only be called from inside a module.",
                )
                .with_id("Modules_CanOnlyExecuteExportModuleMemberInsideAModule")
                .with_category(ErrorCategory::PermissionDenied),
            )),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
