// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::errors
// Responsibility:   Errors of the module loader as PowerShell exceptions.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors of the module loader as PowerShell exceptions.
//!
//! Each constructor builds the exception type, the error identifier and the
//! category that `Import-Module` and `Test-ModuleManifest` report for the
//! same situation.

use std::path::Path;

use nurt_ps_runtime::error::E_BINARY_MODULE;
use nurt_ps_runtime::{ErrorCategory, RuntimeError, Value};

use crate::manifest::ManifestError;

/// No module file matches the name and the version limits.
pub(crate) fn not_found(name: &str, detail: &str) -> RuntimeError {
    RuntimeError::new(
        "System.IO.FileNotFoundException",
        format!(
            "The specified module '{name}' was not loaded because no valid module file was found{detail} in any module directory."
        ),
    )
    .with_id("Modules_ModuleNotFound")
    .with_category(ErrorCategory::ResourceUnavailable)
    .with_target(Value::from(name))
}

/// The manifest cannot be read or fails validation.
pub(crate) fn invalid_manifest(file: &Path, error: &ManifestError) -> RuntimeError {
    RuntimeError::runtime(format!(
        "The module manifest '{}' is not valid: {error}",
        file.display()
    ))
    .with_id("Modules_InvalidManifest")
    .with_category(ErrorCategory::InvalidData)
    .with_target(Value::from(file.display().to_string()))
}

/// A file named by a manifest does not exist.
pub(crate) fn missing_file(manifest: &Path, key: &str, reference: &str) -> RuntimeError {
    RuntimeError::new(
        "System.IO.FileNotFoundException",
        format!(
            "The module manifest '{}' names the file '{reference}' in {key}, but the file does not exist.",
            manifest.display()
        ),
    )
    .with_id("Modules_FileNotFound")
    .with_category(ErrorCategory::ObjectNotFound)
    .with_target(Value::from(reference))
}

/// A binary module (`.dll`), which needs the .NET runtime.
pub(crate) fn binary_module(file: &str) -> RuntimeError {
    RuntimeError::new(
        "System.NotSupportedException",
        format!("The binary module '{file}' needs the .NET runtime and cannot be loaded."),
    )
    .with_id("Modules_BinaryModuleNotSupported")
    .with_category(ErrorCategory::NotImplemented)
    .with_nurt_code(E_BINARY_MODULE)
    .with_target(Value::from(file))
}

/// A file cannot be read.
pub(crate) fn read_failed(file: &Path, error: &std::io::Error) -> RuntimeError {
    RuntimeError::new(
        "System.IO.IOException",
        format!("The file '{}' cannot be read: {error}", file.display()),
    )
    .with_id("Modules_ReadFailed")
    .with_category(ErrorCategory::ReadError)
    .with_target(Value::from(file.display().to_string()))
}

/// The module needs a newer PowerShell than the interpreter reports.
pub(crate) fn version_too_new(name: &str, required: &str) -> RuntimeError {
    RuntimeError::runtime(format!(
        "The module '{name}' requires a minimum PowerShell version of '{required}', but the interpreter is version '7.5.0'."
    ))
    .with_id("Modules_InsufficientPowerShellVersion")
    .with_category(ErrorCategory::ResourceUnavailable)
    .with_target(Value::from(name))
}

/// The module does not list the edition `Core`.
pub(crate) fn edition_not_supported(name: &str, editions: &[String]) -> RuntimeError {
    RuntimeError::runtime(format!(
        "The module '{name}' does not support the PowerShell edition 'Core'. Its supported editions are '{}'.",
        editions.join(", ")
    ))
    .with_id("Modules_PSEditionNotSupported")
    .with_category(ErrorCategory::ResourceUnavailable)
    .with_target(Value::from(name))
}

/// A version limit of a module specification is not a version.
pub(crate) fn bad_version(text: &str) -> RuntimeError {
    RuntimeError::argument(format!("The value '{text}' is not a valid module version."))
        .with_id("Modules_InvalidVersion")
}

/// Nested modules refer to each other without end.
pub(crate) fn too_deep(name: &str) -> RuntimeError {
    RuntimeError::invalid_operation(format!(
        "The module '{name}' nests modules too deeply or refers to itself."
    ))
    .with_id("Modules_NestingTooDeep")
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
