// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-pester
// Responsibility:   Subset of the Pester 5 test framework as a module of the PowerShell interpreter.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Subset of the Pester 5 test framework as a module of the PowerShell
//! interpreter of Danaco Nurt.
//!
//! The framework is a PowerShell module written for this project: the files
//! `module/Pester.psd1` and `module/Pester.psm1` are embedded in the program
//! with `include_str!`. The interpreter installs them as the module `Pester`
//! below `$PSHOME/Modules`, so `Import-Module Pester`, `#requires -Modules
//! Pester` and the automatic loading by the first use of `Describe` find it
//! through the normal module path.
//!
//! The subset has `Describe`, `Context`, `It`, `BeforeAll`, `AfterAll`,
//! `BeforeEach`, `AfterEach`, `BeforeDiscovery`, `Should` with the operators
//! `-Be -BeExactly -Not -BeNullOrEmpty -BeTrue -BeFalse -BeOfType
//! -BeGreaterThan -BeLessThan -BeGreaterOrEqual -BeLessOrEqual -Match
//! -MatchExactly -Like -Contain -HaveCount -Throw -Exist -FileContentMatch
//! -BeIn -HaveParameter -Invoke`, `Mock`, `InModuleScope`, `Set-ItResult`,
//! `$TestDrive` and `Invoke-Pester` (`-Path -Output -PassThru -Tag
//! -ExcludeTag`).

#![deny(missing_docs)]
#![forbid(unsafe_code)]
#![allow(
    dead_code,
    unused_imports,
    clippy::enum_variant_names,
    clippy::result_large_err,
    clippy::cognitive_complexity,
    clippy::type_complexity,
    reason = "the error of the PowerShell runtime carries the full error record, and the members follow the .NET API one to one; parts wait for the platforms and cmdlets that use them"
)]

use nurt_ps_runtime::module::ModuleSpec;

/// Name of the module.
pub const MODULE_NAME: &str = "Pester";

/// Version of the module, as the manifest states it.
pub const MODULE_VERSION: &str = "5.5.0";

/// Text of the manifest `Pester.psd1`.
const MANIFEST: &str = include_str!("../module/Pester.psd1");

/// Text of the script module `Pester.psm1`.
const SCRIPT_MODULE: &str = include_str!("../module/Pester.psm1");

/// The files of the module as relative path and content.
///
/// The paths are relative to the directory `$PSHOME/Modules` and use `/` as
/// the separator; the facade writes or serves them under that directory.
#[must_use]
pub fn module_files() -> &'static [(&'static str, &'static str)] {
    &[
        ("Pester/Pester.psd1", MANIFEST),
        ("Pester/Pester.psm1", SCRIPT_MODULE),
    ]
}

/// The specification with which the runtime asks the module loader for the
/// module.
#[must_use]
pub fn module_spec() -> ModuleSpec {
    ModuleSpec {
        name: MODULE_NAME.to_owned(),
        ..ModuleSpec::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{MODULE_NAME, MODULE_VERSION, module_files, module_spec};

    const COMMANDS: [&str; 12] = [
        "Describe",
        "Context",
        "It",
        "BeforeAll",
        "AfterAll",
        "BeforeEach",
        "AfterEach",
        "Should",
        "Mock",
        "InModuleScope",
        "Set-ItResult",
        "Invoke-Pester",
    ];

    const OPERATORS: [&str; 21] = [
        "Be",
        "BeExactly",
        "BeNullOrEmpty",
        "BeTrue",
        "BeFalse",
        "BeOfType",
        "BeGreaterThan",
        "BeLessThan",
        "BeGreaterOrEqual",
        "BeLessOrEqual",
        "Match",
        "MatchExactly",
        "Like",
        "Contain",
        "HaveCount",
        "Throw",
        "Exist",
        "FileContentMatch",
        "BeIn",
        "HaveParameter",
        "Invoke",
    ];

    /// Covers the case: the module consists of the manifest and the script module, both not empty.
    #[test]
    fn files_are_the_manifest_and_the_script_module() {
        let names: Vec<&str> = module_files().iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["Pester/Pester.psd1", "Pester/Pester.psm1"]);
        assert!(module_files().iter().all(|(_, text)| !text.is_empty()));
    }

    /// Covers the case: the manifest names the root module and the version of the module.
    #[test]
    fn manifest_names_the_root_module_and_the_version() {
        let (_, manifest) = module_files()[0];
        assert!(manifest.contains("'Pester.psm1'"));
        assert!(manifest.contains(&format!("'{MODULE_VERSION}'")));
    }

    /// Covers the case: the manifest exports every command of the subset.
    #[test]
    fn manifest_exports_every_command_of_the_subset() {
        let (_, manifest) = module_files()[0];
        for command in COMMANDS {
            assert!(manifest.contains(&format!("'{command}'")), "{command}");
        }
    }

    /// Covers the case: the script module defines every exported function.
    #[test]
    fn script_module_defines_every_exported_function() {
        let (_, script) = module_files()[1];
        for command in COMMANDS {
            assert!(
                script.contains(&format!("\nfunction {command} {{")),
                "{command}"
            );
        }
    }

    /// Covers the case: the script module implements every operator of the subset.
    #[test]
    fn script_module_implements_every_operator_of_the_subset() {
        let (_, script) = module_files()[1];
        for operator in OPERATORS {
            assert!(
                script.contains(&format!("[switch] ${operator},")),
                "{operator}"
            );
            assert!(script.contains(&format!("'{operator}'")), "{operator}");
        }
    }

    /// Covers the case: the specification selects the module by name without a version.
    #[test]
    fn spec_selects_the_module_by_name() {
        let spec = module_spec();
        assert_eq!(spec.name, MODULE_NAME);
        assert_eq!(spec.required_version, None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
