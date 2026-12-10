// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::parse
// Responsibility:   The single entry of the runtime into the parser.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The runtime parses text only through this module, so that the parser
//! entry point is named in one place.

use std::path::Path;

use nurt_ps_syntax::ParsedScript;

use crate::error::{ErrorCategory, RuntimeError};

/// Returns the exception of the first parse error.
fn parse_exception(parsed: &ParsedScript) -> Option<RuntimeError> {
    let first = parsed.errors.first()?;
    let mut message = first.message.to_string();
    for extra in parsed.errors.iter().skip(1) {
        message.push('\n');
        message.push_str(&extra.message);
    }
    let mut error = RuntimeError::new("System.Management.Automation.ParseException", message)
        .with_id(first.id.clone())
        .with_category(ErrorCategory::ParserError);
    error.position = Some(crate::error::ScriptPosition {
        file: parsed.file.clone(),
        span: first.span,
        line_text: {
            let source: &str = &parsed.source;
            let offset = (first.span.start.offset as usize).min(source.len());
            let start = source[..offset].rfind('\n').map_or(0, |i| i + 1);
            let end = source[start..]
                .find('\n')
                .map_or(source.len(), |i| start + i);
            source[start..end].trim_end_matches('\r').to_owned()
        },
    });
    Some(error)
}

/// Parses `text`; a syntax error is returned as a `ParseException`.
pub(crate) fn parse_text(text: &str) -> Result<ParsedScript, RuntimeError> {
    let parsed = nurt_ps_syntax::parse_input(text);
    match parse_exception(&parsed) {
        Some(error) => Err(error),
        None => Ok(parsed),
    }
}

/// Reads and parses the script file `path`.
pub(crate) fn parse_file(path: &Path) -> Result<ParsedScript, RuntimeError> {
    let bytes = std::fs::read(path).map_err(|error| {
        RuntimeError::new(
            "System.Management.Automation.ItemNotFoundException",
            format!(
                "Cannot find path '{}' because it does not exist: {error}",
                path.display()
            ),
        )
        .with_id("PathNotFound")
        .with_category(ErrorCategory::ObjectNotFound)
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut parsed = nurt_ps_syntax::parse_input(text);
    parsed.file = Some(path.to_path_buf());
    match parse_exception(&parsed) {
        Some(error) => Err(error),
        None => Ok(parsed),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
