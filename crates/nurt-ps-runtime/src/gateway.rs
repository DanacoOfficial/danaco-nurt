// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::gateway
// Responsibility:   Execution of system operations through the Nurt engine.
// Dependencies:     serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of system operations through the Nurt engine.
//!
//! Cmdlets and emulated types that read or change the system (files,
//! processes, services, the network) do not call the operating system
//! themselves: they build a program of the Nurt command language and run it
//! through a [`SystemGateway`]. The engine records every change in the
//! operation log, so `nurt undo` reverts the changes of a script, and
//! `-WhatIf` becomes `preview`.
//!
//! `nurt-ps-cmdlets` implements the gateway on `nurt_core::Engine`; the
//! runtime and `nurt-ps-bcl` see only this trait and do not depend on the
//! engine.

use std::path::PathBuf;

use crate::error::RuntimeError;

/// Options of one gateway call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GatewayOptions {
    /// Compute the effect without changing anything (`-WhatIf`).
    pub preview: bool,
    /// Base directory for relative paths of the program; the session
    /// location.
    pub base: Option<PathBuf>,
    /// Environment of the session for programs started by the call.
    pub environment: Vec<(String, String)>,
}

/// Result of one gateway call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GatewayResult {
    /// Records of the last stage, as the JSON objects of the effect report
    /// (`records` of `nurt-response/1`).
    pub records: Vec<serde_json::Value>,
    /// Number of targets the program changed or would change.
    pub changed: u64,
    /// Identifier of the log entry of the change, for `nurt undo id:`.
    pub log_id: Option<String>,
    /// Exit code of a program started with `run`.
    pub exit_code: Option<i32>,
    /// Standard output of a program started with `run`.
    pub stdout: Option<String>,
    /// Standard error of a program started with `run`.
    pub stderr: Option<String>,
    /// Notes of the report (`notable`), such as skipped targets.
    pub notes: Vec<String>,
}

/// Executor of Nurt programs for the PowerShell interpreter.
pub trait SystemGateway: Send + Sync {
    /// Runs `program`, a program of the Nurt command language with at most
    /// one change, and returns its records.
    ///
    /// # Errors
    ///
    /// A [`RuntimeError`] built from the Nurt error of the report: the
    /// exception type follows the PowerShell exception of the same
    /// situation (`System.Management.Automation.ItemNotFoundException` for
    /// `E_NOT_FOUND`, `System.UnauthorizedAccessException` for
    /// `E_PERMISSION`, `System.IO.IOException` otherwise) and
    /// [`RuntimeError::nurt_code`] keeps nothing, because the Nurt code is in
    /// the message.
    fn run_program(
        &self,
        program: &str,
        options: &GatewayOptions,
    ) -> Result<GatewayResult, RuntimeError>;
}

/// Writes `text` as a string literal of the Nurt command language:
/// in double quotes, with `\` and `"` escaped and control characters
/// written as `\n`, `\r`, `\t` or `\u{…}`.
#[must_use]
pub fn nurt_string(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for character in text.chars() {
        match character {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            control if control.is_control() => {
                literal.push_str(&format!("\\u{{{:x}}}", u32::from(control)));
            }
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

#[cfg(test)]
mod tests {
    use super::nurt_string;

    /// Covers the case: quotes and escapes.
    #[test]
    fn quotes_and_escapes() {
        assert_eq!(nurt_string("C:\\a \"b\""), "\"C:\\\\a \\\"b\\\"\"");
        assert_eq!(nurt_string("a\nb\u{1}"), "\"a\\nb\\u{1}\"");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
