// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::error
// Responsibility:   Errors raised while a PowerShell script runs.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors raised while a PowerShell script runs.
//!
//! A [`RuntimeError`] is the emulation of a .NET exception together with the
//! fields of the `ErrorRecord` PowerShell builds from it. The runtime turns
//! it into an `ErrorRecord` value for `$Error`, `$_` in `catch` and the error
//! stream; cmdlets and emulated types return it for terminating errors and
//! pass it to `CmdletContext::write_error` for non-terminating ones.

use std::fmt;
use std::path::PathBuf;

use nurt_ps_syntax::Span;

use crate::value::Value;

/// Nurt code of a .NET type or member that is not emulated.
pub const E_DOTNET_UNAVAILABLE: &str = "E_DOTNET_UNAVAILABLE";
/// Nurt code of a binary module (`.dll`), which needs .NET.
pub const E_BINARY_MODULE: &str = "E_BINARY_MODULE";
/// Nurt code of `Add-Type` with source code or a .NET assembly.
pub const E_ADD_TYPE_UNSUPPORTED: &str = "E_ADD_TYPE_UNSUPPORTED";
/// Nurt code of the PowerShell remoting protocol (WSMan, `-ServerMode`).
pub const E_PSRP_UNSUPPORTED: &str = "E_PSRP_UNSUPPORTED";
/// Nurt code of a command or member that exists only on another system.
pub const E_PLATFORM: &str = "E_PLATFORM";
/// Nurt code of a cmdlet whose native Nurt command is not available.
pub const E_NOT_IMPLEMENTED: &str = "E_NOT_IMPLEMENTED";
/// Nurt code of a COM class (`ProgID`) that is not emulated.
pub const E_COM_UNSUPPORTED: &str = "E_COM_UNSUPPORTED";

/// Category of an error: `System.Management.Automation.ErrorCategory`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ErrorCategory {
    /// `NotSpecified`.
    #[default]
    NotSpecified,
    /// `OpenError`.
    OpenError,
    /// `CloseError`.
    CloseError,
    /// `DeviceError`.
    DeviceError,
    /// `DeadlockDetected`.
    DeadlockDetected,
    /// `InvalidArgument`.
    InvalidArgument,
    /// `InvalidData`.
    InvalidData,
    /// `InvalidOperation`.
    InvalidOperation,
    /// `InvalidResult`.
    InvalidResult,
    /// `InvalidType`.
    InvalidType,
    /// `MetadataError`.
    MetadataError,
    /// `NotImplemented`.
    NotImplemented,
    /// `NotInstalled`.
    NotInstalled,
    /// `ObjectNotFound`.
    ObjectNotFound,
    /// `OperationStopped`.
    OperationStopped,
    /// `OperationTimeout`.
    OperationTimeout,
    /// `SyntaxError`.
    SyntaxError,
    /// `ParserError`.
    ParserError,
    /// `PermissionDenied`.
    PermissionDenied,
    /// `ResourceBusy`.
    ResourceBusy,
    /// `ResourceExists`.
    ResourceExists,
    /// `ResourceUnavailable`.
    ResourceUnavailable,
    /// `ReadError`.
    ReadError,
    /// `WriteError`.
    WriteError,
    /// `FromStdErr`.
    FromStdErr,
    /// `SecurityError`.
    SecurityError,
    /// `ProtocolError`.
    ProtocolError,
    /// `ConnectionError`.
    ConnectionError,
    /// `AuthenticationError`.
    AuthenticationError,
    /// `LimitsExceeded`.
    LimitsExceeded,
    /// `QuotaExceeded`.
    QuotaExceeded,
    /// `NotEnabled`.
    NotEnabled,
}

impl ErrorCategory {
    /// Name of the category as PowerShell prints it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            ErrorCategory::NotSpecified => "NotSpecified",
            ErrorCategory::OpenError => "OpenError",
            ErrorCategory::CloseError => "CloseError",
            ErrorCategory::DeviceError => "DeviceError",
            ErrorCategory::DeadlockDetected => "DeadlockDetected",
            ErrorCategory::InvalidArgument => "InvalidArgument",
            ErrorCategory::InvalidData => "InvalidData",
            ErrorCategory::InvalidOperation => "InvalidOperation",
            ErrorCategory::InvalidResult => "InvalidResult",
            ErrorCategory::InvalidType => "InvalidType",
            ErrorCategory::MetadataError => "MetadataError",
            ErrorCategory::NotImplemented => "NotImplemented",
            ErrorCategory::NotInstalled => "NotInstalled",
            ErrorCategory::ObjectNotFound => "ObjectNotFound",
            ErrorCategory::OperationStopped => "OperationStopped",
            ErrorCategory::OperationTimeout => "OperationTimeout",
            ErrorCategory::SyntaxError => "SyntaxError",
            ErrorCategory::ParserError => "ParserError",
            ErrorCategory::PermissionDenied => "PermissionDenied",
            ErrorCategory::ResourceBusy => "ResourceBusy",
            ErrorCategory::ResourceExists => "ResourceExists",
            ErrorCategory::ResourceUnavailable => "ResourceUnavailable",
            ErrorCategory::ReadError => "ReadError",
            ErrorCategory::WriteError => "WriteError",
            ErrorCategory::FromStdErr => "FromStdErr",
            ErrorCategory::SecurityError => "SecurityError",
            ErrorCategory::ProtocolError => "ProtocolError",
            ErrorCategory::ConnectionError => "ConnectionError",
            ErrorCategory::AuthenticationError => "AuthenticationError",
            ErrorCategory::LimitsExceeded => "LimitsExceeded",
            ErrorCategory::QuotaExceeded => "QuotaExceeded",
            ErrorCategory::NotEnabled => "NotEnabled",
        }
    }
}

/// Place in a script where an error was raised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptPosition {
    /// Script file; `None` for `-Command` text and interactive input.
    pub file: Option<PathBuf>,
    /// Extent of the failing element.
    pub span: Span,
    /// Text of the line that contains the start of the extent.
    pub line_text: String,
}

/// A .NET exception and the error record built from it.
#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeError {
    /// Full name of the .NET exception type, for example
    /// `System.Management.Automation.RuntimeException`,
    /// `System.IO.FileNotFoundException`,
    /// `System.Management.Automation.ItemNotFoundException`. `catch [T]`
    /// matches it against `T` and its base classes.
    pub exception_type: String,
    /// `Exception.Message`.
    pub message: String,
    /// `ErrorRecord.FullyQualifiedErrorId` without the command name part, for
    /// example `PathNotFound`.
    pub error_id: String,
    /// `ErrorRecord.CategoryInfo.Category`.
    pub category: ErrorCategory,
    /// `ErrorRecord.TargetObject`.
    pub target: Option<Value>,
    /// Nurt code for a feature Nurt does not provide, such as
    /// [`E_DOTNET_UNAVAILABLE`]; shown after the message.
    pub nurt_code: Option<&'static str>,
    /// `Exception.InnerException`.
    pub inner: Option<Box<RuntimeError>>,
    /// Where the error was raised; filled by the runtime.
    pub position: Option<ScriptPosition>,
    /// The thrown value of `throw <value>` when it is not an exception, or
    /// the exception object of a script class deriving from an exception.
    pub thrown: Option<Value>,
}

impl RuntimeError {
    /// Creates an error of exception type `exception_type` with `message`;
    /// the error identifier is the short name of the exception type.
    #[must_use]
    pub fn new(exception_type: impl Into<String>, message: impl Into<String>) -> Self {
        let exception_type = exception_type.into();
        let error_id = exception_type
            .rsplit('.')
            .next()
            .unwrap_or(exception_type.as_str())
            .to_owned();
        RuntimeError {
            exception_type,
            message: message.into(),
            error_id,
            category: ErrorCategory::NotSpecified,
            target: None,
            nurt_code: None,
            inner: None,
            position: None,
            thrown: None,
        }
    }

    /// A `System.Management.Automation.RuntimeException`, the exception of
    /// `throw "text"` and of most language errors.
    #[must_use]
    pub fn runtime(message: impl Into<String>) -> Self {
        RuntimeError::new("System.Management.Automation.RuntimeException", message)
    }

    /// A `System.ArgumentException`.
    #[must_use]
    pub fn argument(message: impl Into<String>) -> Self {
        RuntimeError::new("System.ArgumentException", message)
            .with_category(ErrorCategory::InvalidArgument)
    }

    /// A `System.InvalidOperationException`.
    #[must_use]
    pub fn invalid_operation(message: impl Into<String>) -> Self {
        RuntimeError::new("System.InvalidOperationException", message)
            .with_category(ErrorCategory::InvalidOperation)
    }

    /// A `System.Management.Automation.PSInvalidCastException` for a failed
    /// conversion of `value_text` (the value as text) from `from_type` to
    /// `to_type`, worded as PowerShell words it.
    #[must_use]
    pub fn invalid_cast(value_text: &str, from_type: &str, to_type: &str) -> Self {
        RuntimeError::new(
            "System.Management.Automation.PSInvalidCastException",
            format!(
                "Cannot convert value \"{value_text}\" of type \"{from_type}\" to type \"{to_type}\"."
            ),
        )
        .with_id("ConvertToFinalInvalidCastException")
        .with_category(ErrorCategory::InvalidArgument)
    }

    /// The error of a .NET type or member that Nurt does not emulate.
    #[must_use]
    pub fn dotnet_unavailable(name: &str) -> Self {
        RuntimeError::new(
            "System.Management.Automation.RuntimeException",
            format!(
                "The .NET type or member '{name}' is not available in Danaco Nurt; use a cmdlet or a Nurt command instead."
            ),
        )
        .with_id("DotNetUnavailable")
        .with_category(ErrorCategory::NotImplemented)
        .with_nurt_code(E_DOTNET_UNAVAILABLE)
    }

    /// The error of a feature that exists only on `platform` (`Windows`,
    /// `Linux`, `macOS`).
    #[must_use]
    pub fn platform(feature: &str, platform: &str) -> Self {
        RuntimeError::new(
            "System.PlatformNotSupportedException",
            format!("'{feature}' is available only on {platform}."),
        )
        .with_id("PlatformNotSupported")
        .with_category(ErrorCategory::NotImplemented)
        .with_nurt_code(E_PLATFORM)
    }

    /// Replaces the error identifier.
    #[must_use]
    pub fn with_id(mut self, error_id: impl Into<String>) -> Self {
        self.error_id = error_id.into();
        self
    }

    /// Replaces the category.
    #[must_use]
    pub fn with_category(mut self, category: ErrorCategory) -> Self {
        self.category = category;
        self
    }

    /// Sets the target object.
    #[must_use]
    pub fn with_target(mut self, target: Value) -> Self {
        self.target = Some(target);
        self
    }

    /// Sets the Nurt code.
    #[must_use]
    pub fn with_nurt_code(mut self, code: &'static str) -> Self {
        self.nurt_code = Some(code);
        self
    }

    /// Sets the inner exception.
    #[must_use]
    pub fn with_inner(mut self, inner: RuntimeError) -> Self {
        self.inner = Some(Box::new(inner));
        self
    }

    /// Sets the position, unless one is already set.
    #[must_use]
    pub fn at(mut self, position: ScriptPosition) -> Self {
        if self.position.is_none() {
            self.position = Some(position);
        }
        self
    }
}

impl fmt::Display for RuntimeError {
    /// Writes the message of the error and its cause to the formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(code) = self.nurt_code {
            write!(f, " ({code})")?;
        }
        Ok(())
    }
}

impl std::error::Error for RuntimeError {}

#[cfg(test)]
mod tests {
    use super::{E_DOTNET_UNAVAILABLE, ErrorCategory, RuntimeError};

    /// Covers the case: identifier defaults to the short type name.
    #[test]
    fn identifier_defaults_to_the_short_type_name() {
        let error = RuntimeError::new("System.IO.FileNotFoundException", "missing");
        assert_eq!(error.error_id, "FileNotFoundException");
        assert_eq!(error.category, ErrorCategory::NotSpecified);
    }

    /// Covers the case: unavailable type names the type and the code.
    #[test]
    fn unavailable_type_names_the_type_and_the_code() {
        let error = RuntimeError::dotnet_unavailable("System.Windows.Forms.Form");
        assert!(error.message.contains("System.Windows.Forms.Form"));
        assert_eq!(error.nurt_code, Some(E_DOTNET_UNAVAILABLE));
        assert!(error.to_string().ends_with("(E_DOTNET_UNAVAILABLE)"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
