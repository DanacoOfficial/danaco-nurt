// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::module
// Responsibility:   Interface between the runtime and the module loader.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Interface between the runtime and the module loader.
//!
//! `Import-Module`, `using module`, `#requires -Modules` and the automatic
//! loading of a module when one of its commands is first used all go through
//! a [`ModuleLoader`]. The loader (crate `nurt-ps-modules`) finds a module
//! in `$env:PSModulePath` or by path, reads its manifest and returns a
//! [`ModulePlan`]: which files run, in which scope and what is exported. The
//! runtime executes the plan, because only the runtime runs scripts.

use std::path::PathBuf;

use crate::error::RuntimeError;
use crate::value::Value;

/// Kind of a module: `PSModuleInfo.ModuleType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModuleType {
    /// A `.psm1` file, or a manifest whose root module is one.
    Script,
    /// A manifest without a root module.
    Manifest,
    /// A `.dll` module; rejected with `E_BINARY_MODULE`.
    Binary,
    /// A module built by `New-Module` from a script block.
    Dynamic,
}

/// Which module to load: the value of `-Name`, `-FullyQualifiedName` or a
/// `#requires -Modules` entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleSpec {
    /// Module name, or a path to a `.psd1`, `.psm1`, `.ps1` file or a module
    /// directory.
    pub name: String,
    /// `RequiredVersion`.
    pub required_version: Option<String>,
    /// `MinimumVersion` (`ModuleVersion` in a module specification).
    pub minimum_version: Option<String>,
    /// `MaximumVersion`.
    pub maximum_version: Option<String>,
    /// `GUID`.
    pub guid: Option<String>,
}

/// Description of a module: the fields of `PSModuleInfo` shown by
/// `Get-Module`.
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleInfo {
    /// `Name`.
    pub name: String,
    /// `Path`: the manifest, or the root module when there is no manifest.
    pub path: PathBuf,
    /// `ModuleBase`: the directory of the module.
    pub module_base: PathBuf,
    /// `Version`, as written; `0.0` when the module has no manifest.
    pub version: String,
    /// `ModuleType`.
    pub module_type: ModuleType,
    /// `Guid`.
    pub guid: Option<String>,
    /// `Description`.
    pub description: Option<String>,
    /// `Author`.
    pub author: Option<String>,
    /// `CompanyName`.
    pub company_name: Option<String>,
    /// `Copyright`.
    pub copyright: Option<String>,
    /// `PowerShellVersion` required by the manifest.
    pub powershell_version: Option<String>,
    /// `CompatiblePSEditions`.
    pub compatible_ps_editions: Vec<String>,
    /// `PrivateData`, as a hashtable value.
    pub private_data: Value,
    /// Names of the commands the manifest declares as exported
    /// (`FunctionsToExport`, `CmdletsToExport`, `AliasesToExport`), for
    /// `Get-Module -ListAvailable` and command discovery; `None` when the
    /// manifest leaves them open (`*` or missing).
    pub declared_commands: Option<Vec<String>>,
}

/// Export patterns of a manifest. Each list holds wildcard patterns; `None`
/// means the key is missing, so the exports of the module scripts apply
/// unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportFilter {
    /// `FunctionsToExport`.
    pub functions: Option<Vec<String>>,
    /// `CmdletsToExport`.
    pub cmdlets: Option<Vec<String>>,
    /// `VariablesToExport`.
    pub variables: Option<Vec<String>>,
    /// `AliasesToExport`.
    pub aliases: Option<Vec<String>>,
}

/// What the runtime does to load one module.
#[derive(Clone, Debug, PartialEq)]
pub struct ModulePlan {
    /// Description of the module.
    pub info: ModuleInfo,
    /// Modules to import first (`RequiredModules`), into the global scope.
    pub required_modules: Vec<ModuleSpec>,
    /// Scripts run in the scope of the caller before the module
    /// (`ScriptsToProcess`).
    pub scripts_to_process: Vec<PathBuf>,
    /// Nested modules (`NestedModules`), loaded into the scope of this
    /// module, in order.
    pub nested_modules: Vec<ModulePlan>,
    /// The script that forms the module (`RootModule`, or the `.psm1` or
    /// `.ps1` itself); `None` for a manifest-only module.
    pub root_script: Option<PathBuf>,
    /// Export patterns of the manifest.
    pub exports: ExportFilter,
    /// Type and format files of the manifest (`TypesToProcess`,
    /// `FormatsToProcess`), loaded when the runtime supports them.
    pub type_files: Vec<PathBuf>,
    /// Format files of the manifest.
    pub format_files: Vec<PathBuf>,
}

/// Finds modules and reads manifests.
pub trait ModuleLoader: Send + Sync {
    /// Builds the plan to load the module of `spec`. `module_path` is the
    /// value of `$env:PSModulePath`; `base` is the directory relative paths
    /// are resolved against (the location, or `$PSScriptRoot` for `using
    /// module` and `#requires`).
    ///
    /// # Errors
    ///
    /// `System.IO.FileNotFoundException` (`Modules_ModuleNotFound`) when no
    /// module matches, `E_BINARY_MODULE` for a binary module, and the errors
    /// of `Test-ModuleManifest` for an invalid manifest.
    fn plan(
        &self,
        spec: &ModuleSpec,
        module_path: &str,
        base: &std::path::Path,
    ) -> Result<ModulePlan, RuntimeError>;

    /// Every module found in `module_path`, newest version first for each
    /// name, as `Get-Module -ListAvailable` lists them; `name_patterns`
    /// filters by wildcard (empty lists every module).
    fn list_available(&self, module_path: &str, name_patterns: &[String]) -> Vec<ModuleInfo>;

    /// The available module that declares the command `command_name`, for
    /// the automatic loading of modules; `None` when no manifest in
    /// `module_path` declares it.
    fn find_command(&self, module_path: &str, command_name: &str) -> Option<ModuleSpec>;

    /// The default value of `$env:PSModulePath` for the platform: the user
    /// directory, the shared directory and `$PSHOME/Modules`.
    fn default_module_path(&self) -> String;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
