// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::sql::error
// Responsibility:   Language errors of `sql`.
// Dependencies:     nurt_contracts, rusqlite, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Language errors of `sql`.

use std::io;

use nurt_contracts::error::{Error, ErrorCode, Location};
use nurt_contracts::value::Value;
use rusqlite::ErrorCode as SqliteCode;
use serde_json::json;

use super::guard::Denial;
use super::{SqlParams, SqlRequest};

/// Part of the call a failure belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Site {
    /// Opening and configuring the connection.
    Open,
    /// One statement, numbered from 1.
    Statement(usize),
    /// Opening, committing or checkpointing the transaction of a change.
    Transaction,
}

impl Site {
    /// Returns the description of the stage of the failure.
    fn describe(self) -> String {
        match self {
            Self::Open => "opening the database".to_owned(),
            Self::Statement(number) => format!("statement {number}"),
            Self::Transaction => "the transaction".to_owned(),
        }
    }
}

/// Converts a failure reported by SQLite.
pub(super) fn from_sqlite(error: &rusqlite::Error, request: &SqlRequest, site: Site) -> Error {
    match error {
        rusqlite::Error::SqliteFailure(failure, message) => {
            let text = message.clone().unwrap_or_else(|| failure.to_string());
            from_failure(failure, &text, request, site)
        }
        rusqlite::Error::SqlInputError {
            error: failure,
            msg,
            ..
        } => from_failure(failure, msg, request, site),
        other => Error::new(
            ErrorCode::Sql,
            format!(
                "{} failed: {}",
                site.describe(),
                lower_first(&other.to_string())
            ),
        ),
    }
}

/// Builds the error of a failure of the database.
fn from_failure(
    failure: &rusqlite::ffi::Error,
    text: &str,
    request: &SqlRequest,
    site: Site,
) -> Error {
    let display = &request.display;
    let error = match failure.code {
        SqliteCode::DatabaseBusy | SqliteCode::DatabaseLocked => Error::new(
            ErrorCode::InUse,
            format!(
                "{display} is locked by another connection; retry later or raise `sql.busy_timeout`"
            ),
        ),
        SqliteCode::NotADatabase | SqliteCode::DatabaseCorrupt => doc_parse(request, text),
        SqliteCode::ReadOnly if !request.write => read_only(request, site),
        SqliteCode::ReadOnly | SqliteCode::PermissionDenied => Error::new(
            ErrorCode::Permission,
            format!(
                "{display} cannot be written: {text}; check the permissions of the file and its directory"
            ),
        ),
        SqliteCode::CannotOpen => Error::new(
            ErrorCode::Io,
            format!("{display} cannot be opened: {text}; check the path and its permissions"),
        ),
        SqliteCode::DiskFull => Error::new(
            ErrorCode::NoSpace,
            format!("the volume of {display} is full; free space and run the statements again"),
        ),
        SqliteCode::SystemIoFailure => Error::new(
            ErrorCode::Io,
            format!("input or output error on {display}: {text}"),
        ),
        SqliteCode::OperationInterrupted => Error::new(
            ErrorCode::Cancelled,
            format!("{} was interrupted", site.describe()),
        ),
        _ => Error::new(
            ErrorCode::Sql,
            format!("{} failed: {text}", site.describe()),
        ),
    };
    let error = error
        .with_detail("path", json!(display))
        .with_detail("sqlite_code", json!(failure.extended_code));
    match site {
        Site::Statement(number) => error.with_detail("statement", json!(number)),
        Site::Open | Site::Transaction => error,
    }
}

/// The file is not an SQLite database, or its content is damaged.
pub(super) fn doc_parse(request: &SqlRequest, reason: &str) -> Error {
    Error::new(
        ErrorCode::DocParse,
        format!(
            "{} is not a valid SQLite database: {reason}; pass a database file that is not encrypted or damaged",
            request.display
        ),
    )
    .with_location(Location {
        path: request.display.clone(),
        line: None,
        column: None,
        end_line: None,
        end_column: None,
        byte: None,
    })
    .with_detail("format", json!("sqlite"))
}

/// Failure to access the database file before SQLite opens it.
pub(super) fn file_error(error: &io::Error, request: &SqlRequest) -> Error {
    let display = &request.display;
    let (code, message) = match error.kind() {
        io::ErrorKind::NotFound => (
            ErrorCode::NotFound,
            format!("database file {display} does not exist; check the path"),
        ),
        io::ErrorKind::PermissionDenied => (
            ErrorCode::Permission,
            format!("database file {display} cannot be read; check its permissions"),
        ),
        _ => (
            ErrorCode::Io,
            format!(
                "database file {display} cannot be read: {}",
                lower_first(&error.to_string())
            ),
        ),
    };
    Error::new(code, message).with_detail("path", json!(display))
}

/// The directory of a database file that a change would create does not
/// exist.
pub(super) fn parent_missing(request: &SqlRequest) -> Error {
    let display = &request.display;
    Error::new(
        ErrorCode::NotFound,
        format!(
            "the directory of database file {display} does not exist; create it first, the file itself is created by a change"
        ),
    )
    .with_problem("parent_missing")
    .with_detail("path", json!(display))
}

/// A statement changes the database while `write` is false.
pub(super) fn read_only(request: &SqlRequest, site: Site) -> Error {
    let error = Error::new(
        ErrorCode::Sql,
        format!(
            "{} changes the database; add `write: true` to allow changes",
            site.describe()
        ),
    )
    .with_problem("write_required");
    match write_fix(request) {
        Some(fix) => error.with_fix(fix),
        None => error,
    }
}

/// A statement refused by the authorizer.
pub(super) fn denied(denial: &Denial, number: usize) -> Error {
    let (problem, message) = match denial {
        Denial::Attach(keyword) => (
            "attach",
            format!(
                "statement {number} uses {keyword}, which attaches or detaches a database; `sql` works on one database file, so run the statements on each file separately"
            ),
        ),
        Denial::Pragma(name) => (
            "pragma",
            format!(
                "statement {number} sets `{name}`, which points SQLite to files outside the database; remove the pragma"
            ),
        ),
        Denial::Extension => (
            "extension",
            format!(
                "statement {number} calls load_extension, which loads code into the process; remove the call"
            ),
        ),
    };
    Error::new(ErrorCode::Sql, message)
        .with_problem(problem)
        .with_detail("statement", json!(number))
}

/// A positional placeholder meets a `params` map.
pub(super) fn positional_with_map(number: usize, placeholder: &str) -> Error {
    Error::new(
        ErrorCode::Sql,
        format!(
            "statement {number} has the positional parameter `{placeholder}` while `params` is a map; use named parameters such as `:name` or pass a list"
        ),
    )
    .with_problem("parameter_name")
    .with_detail("statement", json!(number))
}

/// A named placeholder has no entry in the `params` map.
pub(super) fn missing_name(number: usize, name: &str) -> Error {
    Error::new(
        ErrorCode::Sql,
        format!(
            "statement {number} uses the parameter `{name}`, which `params` does not hold; add the entry to the map"
        ),
    )
    .with_problem("parameter_name")
    .with_detail("statement", json!(number))
}

/// Entries of the `params` map that no placeholder uses.
pub(super) fn unused_names(names: &[&str]) -> Error {
    Error::new(
        ErrorCode::Sql,
        format!(
            "`params` holds entries that no statement uses: {}; remove them",
            names.join(", ")
        ),
    )
    .with_problem("parameter_name")
    .with_actual(json!(names))
}

/// `params` holds fewer values than the parameters of the statements.
pub(super) fn missing_params(number: usize, bound: usize) -> Error {
    Error::new(
        ErrorCode::Sql,
        format!(
            "statement {number} has more parameters than `params` provides after {bound} values; pass one value per parameter in statement order"
        ),
    )
    .with_problem("parameter_count")
    .with_detail("statement", json!(number))
}

/// `params` holds more values than the parameters of the statements.
pub(super) fn extra_params(used: usize, given: usize) -> Error {
    Error::new(
        ErrorCode::Sql,
        format!(
            "the statements have {used} parameters but `params` holds {given} values; remove the extra values"
        ),
    )
    .with_problem("parameter_count")
    .with_expected(json!(used))
    .with_actual(json!(given))
}

/// The program that repeats the call with `write: true`, when every
/// parameter value has a literal form.
fn write_fix(request: &SqlRequest) -> Option<String> {
    let mut program = format!("sql {} {}", quote(&request.display), quote(&request.query));
    match &request.params {
        SqlParams::List(values) if !values.is_empty() => {
            let literals = values.iter().map(literal).collect::<Option<Vec<_>>>()?;
            program.push_str(&format!(" params: [{}]", literals.join(", ")));
        }
        SqlParams::Map(fields) if !fields.is_empty() => {
            let entries = fields
                .iter()
                .map(|(name, value)| Some(format!("{}: {}", quote(name), literal(value)?)))
                .collect::<Option<Vec<_>>>()?;
            program.push_str(&format!(" params: {{{}}}", entries.join(", ")));
        }
        _ => {}
    }
    program.push_str(" write: true");
    Some(program)
}

/// Returns the SQL literal of the value, if it has one.
fn literal(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some("null".to_owned()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Int(integer) => Some(integer.to_string()),
        Value::BigInt(digits) | Value::Decimal(digits) => Some(digits.clone()),
        Value::Number(number) if number.is_finite() => Some(format!("{number:?}")),
        Value::Text(text) => Some(quote(text)),
        _ => None,
    }
}

/// Text literal of the language: `"…"` with the escapes `\\`, `\"`, `\n`,
/// `\r`, `\t`, `\0` and `\u{HEX}` for other control characters.
fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\0' => quoted.push_str("\\0"),
            control if control.is_control() => {
                quoted.push_str(&format!("\\u{{{:X}}}", u32::from(control)));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// Returns the text with the first letter in lower case.
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

#[cfg(test)]
#[path = "tests/error.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
