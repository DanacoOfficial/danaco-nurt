// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::context
// Responsibility:   Services of the runtime available to emulated types and cmdlets.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Services of the runtime available to emulated types and cmdlets.
//!
//! [`CallContext`] is implemented by the runtime and passed to every member
//! of an emulated .NET type and to every cmdlet (through
//! `CmdletContext`). It gives access to the PowerShell conversions, to
//! script block invocation, to the location and environment of the
//! session, to the host user interface and to the system gateway that
//! executes changes through the Nurt engine.
//!
//! The environment of a session is kept by the runtime: Rust 2024 makes
//! changing the process environment `unsafe`, and the workspace denies
//! `unsafe` code. Child processes receive the environment of the session.

use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::Arc;

use crate::error::RuntimeError;
use crate::gateway::SystemGateway;
use crate::types::{TypeRef, TypeRegistry};
use crate::value::{ScriptBlockRef, Value};

/// Operating system the interpreter runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Platform {
    /// Windows: `$IsWindows`, `$PSVersionTable.Platform` = `Win32NT`.
    Windows,
    /// Linux: `$IsLinux`, platform `Unix`.
    Linux,
    /// macOS: `$IsMacOS`, platform `Unix`.
    MacOs,
}

impl Platform {
    /// The platform this program was built for. Other Unix systems are
    /// reported as [`Platform::Linux`].
    #[must_use]
    pub const fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }

    /// `$PSVersionTable.Platform`: `Win32NT` or `Unix`.
    #[must_use]
    pub const fn ps_platform(self) -> &'static str {
        match self {
            Platform::Windows => "Win32NT",
            Platform::Linux | Platform::MacOs => "Unix",
        }
    }

    /// Display name used in error messages: `Windows`, `Linux`, `macOS`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Platform::Windows => "Windows",
            Platform::Linux => "Linux",
            Platform::MacOs => "macOS",
        }
    }
}

/// Output stream of the host user interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostStream {
    /// Formatted output of `Out-Default` and `Out-Host`.
    Output,
    /// Error records.
    Error,
    /// `WARNING:` messages.
    Warning,
    /// `VERBOSE:` messages.
    Verbose,
    /// `DEBUG:` messages.
    Debug,
    /// Information messages and `Write-Host`.
    Information,
    /// Progress messages.
    Progress,
}

/// The host user interface: `$Host` and `$Host.UI`.
///
/// The facade crate implements it on the terminal; tests implement it on
/// buffers.
pub trait PsHost: Send {
    /// `$Host.Name`, `ConsoleHost` for the terminal.
    fn name(&self) -> &str;
    /// Writes text to a stream; `text` contains its own line breaks.
    fn write(&mut self, stream: HostStream, text: &str);
    /// Reads one line (`Read-Host`); `None` at end of input.
    fn read_line(&mut self, prompt: Option<&str>) -> Option<String>;
    /// Reads one line without echo (`Read-Host -AsSecureString`).
    fn read_line_secure(&mut self, prompt: Option<&str>) -> Option<String>;
    /// Width of the window in characters; 120 outside a terminal.
    fn width(&self) -> usize;
    /// Whether a user can answer prompts.
    fn is_interactive(&self) -> bool;
    /// Whether ANSI escape sequences may be written (`$PSStyle`).
    fn supports_ansi(&self) -> bool;
}

/// Services of the runtime for members of emulated types and for cmdlets.
pub trait CallContext {
    /// Registry of the types known to the session.
    fn types(&self) -> &TypeRegistry;

    /// Converts `value` to `target` with the PowerShell conversion rules
    /// (`LanguagePrimitives.ConvertTo`).
    ///
    /// # Errors
    ///
    /// `PSInvalidCastException` when the value cannot be converted.
    fn convert(&mut self, value: &Value, target: &TypeRef) -> Result<Value, RuntimeError>;

    /// Converts `value` to the type named `type_name` (`int`, `string[]`,
    /// `System.IO.FileInfo`), resolved as in a cast.
    ///
    /// # Errors
    ///
    /// `RuntimeException` when the type is unknown, `PSInvalidCastException`
    /// when the value cannot be converted.
    fn convert_to(&mut self, value: &Value, type_name: &str) -> Result<Value, RuntimeError>;

    /// The value as text, as `[string]$value` gives it (arrays joined with
    /// `$OFS`, numbers in the invariant culture).
    fn to_text(&mut self, value: &Value) -> String;

    /// The value as a condition, as `[bool]$value` gives it.
    fn to_bool(&mut self, value: &Value) -> bool;

    /// Compares two values as `-lt`, `-gt` and `Sort-Object` do.
    ///
    /// # Errors
    ///
    /// `RuntimeException` when the values cannot be compared.
    fn compare(
        &mut self,
        left: &Value,
        right: &Value,
        case_sensitive: bool,
    ) -> Result<Ordering, RuntimeError>;

    /// Whether two scalar values are equal as `-eq` decides.
    fn equals(&mut self, left: &Value, right: &Value, case_sensitive: bool) -> bool;

    /// Invokes a script block in a child scope and returns its output.
    /// `this` becomes `$this` (script methods and properties), `input`
    /// becomes `$_` and `$PSItem`, `args` become `$args` and are bound to
    /// its `param` block.
    ///
    /// # Errors
    ///
    /// The terminating error raised by the script block.
    fn invoke_script_block(
        &mut self,
        block: &ScriptBlockRef,
        this: Option<Value>,
        input: Option<Value>,
        args: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError>;

    /// Value of a variable visible in the current scope, such as `$OFS`,
    /// `$ErrorActionPreference` or `$PSCulture`; the name may carry a scope
    /// qualifier (`global:x`).
    fn get_variable(&self, name: &str) -> Option<Value>;

    /// Variables of the current local scope, by name as written, which
    /// `GetNewClosure()` copies into the new block.
    fn local_variables(&self) -> Vec<(String, Value)> {
        Vec::new()
    }

    /// Version of `Set-StrictMode` in effect in the current scope: 0 when
    /// off, 1, 2 or 3 (`Latest`).
    fn strict_mode(&self) -> u32;

    /// Current location of the session (`$PWD`, `Get-Location`) as a file
    /// system path; for a location in another provider (`Env:`), the
    /// location of the file system provider.
    fn location(&self) -> PathBuf;

    /// `[Environment]::CurrentDirectory`, the directory .NET methods resolve
    /// relative paths against. PowerShell does not change it on
    /// `Set-Location`; the runtime keeps the same behaviour.
    fn process_directory(&self) -> PathBuf;

    /// Resolves a file system path written in a script: expands a leading
    /// `~` and makes a relative path absolute against [`Self::location`].
    fn resolve_path(&self, path: &str) -> PathBuf;

    /// Value of an environment variable of the session.
    fn env_var(&self, name: &str) -> Option<String>;

    /// Sets (`Some`) or removes (`None`) an environment variable of the
    /// session.
    fn set_env_var(&mut self, name: &str, value: Option<String>);

    /// Every environment variable of the session, in the order of the
    /// process environment.
    fn environment(&self) -> Vec<(String, String)>;

    /// The operating system.
    fn platform(&self) -> Platform;

    /// The gateway that executes system changes through the Nurt engine;
    /// `None` when the session runs without one (unit tests of the
    /// language).
    fn system(&self) -> Option<Arc<dyn SystemGateway>>;

    /// The host user interface.
    fn host(&mut self) -> &mut dyn PsHost;

    /// Whether the pipeline is being stopped (Ctrl+C, `Select-Object
    /// -First` satisfied); long operations return early when it is.
    fn stopping(&self) -> bool;

    /// The interpreter behind the context, for code of the runtime crate
    /// that needs more than this trait offers (script classes, the core
    /// cmdlets); other implementations return `None`, which is the default.
    fn runtime_any(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::Platform;

    /// Covers the case: platform names.
    #[test]
    fn platform_names() {
        assert_eq!(Platform::Windows.ps_platform(), "Win32NT");
        assert_eq!(Platform::MacOs.ps_platform(), "Unix");
        assert_eq!(Platform::MacOs.name(), "macOS");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
