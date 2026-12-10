// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-text::template::display
// Responsibility:   Message and error trait of the errors of replacement templates.
// Dependencies:     nurt_text::template
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Message of the errors of replacement templates.

use std::error::Error;
use std::fmt;

use super::{TemplateError, TemplateErrorKind};

impl fmt::Display for TemplateError {
    /// Writes the message of the error with the column in the template.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let column = self.column;
        match &self.kind {
            TemplateErrorKind::LoneDollar => write!(
                f,
                "`$` at column {column} starts no group reference; write `$$` for a literal dollar sign"
            ),
            TemplateErrorKind::Unclosed => {
                write!(f, "`${{` at column {column} is not closed; add `}}`")
            }
            TemplateErrorKind::EmptyReference => write!(
                f,
                "`${{}}` at column {column} names no group; give a group number or name"
            ),
            TemplateErrorKind::MissingGroup { reference, count } => {
                write!(f, "group {reference} at column {column} does not exist; ")?;
                match count {
                    0 => f.write_str("the pattern has no groups"),
                    1 => f.write_str("the pattern has 1 group"),
                    _ => write!(f, "the pattern has groups 1 to {count}"),
                }
            }
            TemplateErrorKind::UnknownName { name, names } => {
                write!(f, "group `{name}` at column {column} does not exist; ")?;
                if names.is_empty() {
                    f.write_str("the pattern has no named groups")
                } else {
                    write!(f, "known names: {}", names.join(", "))
                }
            }
        }
    }
}

impl Error for TemplateError {}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
