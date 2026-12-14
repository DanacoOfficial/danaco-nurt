// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt::response
// Responsibility:   Response `nurt-response/1`, language errors and events.
// Dependencies:     serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Response `nurt-response/1`, language errors and events.

use std::fmt;

use serde_json::Value;

use crate::error::{Error, ErrorKind};

/// Response to a request (`nurt-response/1`): the effect report
/// `nurt-report/1` and, for text formats, the rendered text.
///
/// A language error is part of a response, not a call error:
/// [`Response::is_ok`] is `false` and [`Response::error`] returns the error
/// with its stable `E_*` code, position and fix.
///
/// # Examples
///
/// ```
/// use nurt::Response;
///
/// let response = Response::from_json(
///     r#"{"nurt": "1.0", "report": {"nurt": "1.0", "status": "failed", "kind": "find",
///        "error": {"code": "E_SYNTAX", "message": "unclosed list",
///                  "fix": ["find \"/srv/app\" glob: [\"*.go\"]"]}}}"#,
/// )?;
/// assert!(!response.is_ok());
/// let error = response.error().expect("language error");
/// assert_eq!(error.code(), "E_SYNTAX");
/// assert_eq!(error.fix(), ["find \"/srv/app\" glob: [\"*.go\"]"]);
/// # Ok::<(), nurt::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    raw: Value,
}

impl Response {
    /// Response from a JSON value.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorKind::Protocol`] when the value is not an object with
    /// an object `report`.
    pub fn from_value(raw: Value) -> Result<Self, Error> {
        if raw.get("report").is_some_and(Value::is_object) {
            Ok(Self { raw })
        } else {
            Err(Error::new(
                ErrorKind::Protocol,
                "response has no `report` object",
            ))
        }
    }

    /// Response from JSON text.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorKind::Protocol`] when the text is not JSON or not a
    /// response.
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let raw = serde_json::from_str(text).map_err(|error| {
            Error::new(
                ErrorKind::Protocol,
                format!("response is not valid JSON: {error}"),
            )
        })?;
        Self::from_value(raw)
    }

    /// The effect report `nurt-report/1`.
    #[must_use]
    pub fn report(&self) -> &Value {
        static MISSING: Value = Value::Null;
        self.raw.get("report").unwrap_or(&MISSING)
    }

    /// Status of the report: `ok`, `planned`, `running`, `partial`,
    /// `rolled_back` or `failed`.
    #[must_use]
    pub fn status(&self) -> Option<&str> {
        self.report().get("status").and_then(Value::as_str)
    }

    /// Text rendered from the report, when the requested format is a text
    /// format.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.raw
            .get("rendered")
            .and_then(|rendered| rendered.get("text"))
            .and_then(Value::as_str)
    }

    /// Whether the report carries no language error.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        !self.report().get("error").is_some_and(Value::is_object)
    }

    /// Language error of the report.
    #[must_use]
    pub fn error(&self) -> Option<LanguageError> {
        self.report()
            .get("error")
            .filter(|error| error.is_object())
            .map(|error| LanguageError::from_value(error.clone()))
    }

    /// Cursor of the next page, when the result has more pages.
    #[must_use]
    pub fn next_cursor(&self) -> Option<&str> {
        self.report().get("next_cursor").and_then(Value::as_str)
    }

    /// Whether the result has a further page.
    #[must_use]
    pub fn has_more(&self) -> bool {
        self.next_cursor().is_some()
    }

    /// The whole response as JSON.
    #[must_use]
    pub fn raw(&self) -> &Value {
        &self.raw
    }

    /// The whole response as JSON, by value.
    #[must_use]
    pub fn into_raw(self) -> Value {
        self.raw
    }

    /// The response, or its language error.
    ///
    /// # Errors
    ///
    /// Returns the language error of the report, when there is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt::Response;
    ///
    /// let response = Response::from_json(
    ///     r#"{"nurt": "1.0", "report": {"nurt": "1.0", "status": "ok", "kind": "find"}}"#,
    /// )?;
    /// assert!(response.into_result().is_ok());
    /// # Ok::<(), nurt::Error>(())
    /// ```
    ///
    /// A response that carries an error gives the error instead.
    pub fn into_result(self) -> Result<Self, LanguageError> {
        match self.error() {
            Some(error) => Err(error),
            None => Ok(self),
        }
    }
}

/// Error of the language reported in a response: a stable `E_*` code, the
/// stage, the position in the program and ready fixes.
#[derive(Debug, Clone, PartialEq)]
pub struct LanguageError {
    raw: Value,
}

impl LanguageError {
    /// Wraps the raw value.
    fn from_value(raw: Value) -> Self {
        Self { raw }
    }

    /// Returns the text field of the raw value.
    fn text_field(&self, name: &str) -> Option<&str> {
        self.raw.get(name).and_then(Value::as_str)
    }

    /// Stable code, for example `E_SYNTAX`.
    #[must_use]
    pub fn code(&self) -> &str {
        self.text_field("code").unwrap_or_default()
    }

    /// Message in the language of the request.
    #[must_use]
    pub fn message(&self) -> &str {
        self.text_field("message").unwrap_or_default()
    }

    /// Stage in which the error occurred, for example `0` for parsing. The
    /// server writes it as `at.stage`; a `stage` member of the error itself
    /// is read as well.
    #[must_use]
    pub fn stage(&self) -> Option<&str> {
        self.raw
            .get("at")
            .and_then(|at| at.get("stage"))
            .and_then(Value::as_str)
            .or_else(|| self.text_field("stage"))
    }

    /// Position in the program: `line`, `column` and `length`.
    #[must_use]
    pub fn at(&self) -> Option<&Value> {
        self.raw.get("at")
    }

    /// Ready replacements of the program text, best first.
    #[must_use]
    pub fn fix(&self) -> Vec<&str> {
        self.raw
            .get("fix")
            .and_then(Value::as_array)
            .map(|fixes| fixes.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    }

    /// Help topic with the rules that apply.
    #[must_use]
    pub fn help(&self) -> Option<&str> {
        self.text_field("help")
    }

    /// The whole error object as JSON.
    #[must_use]
    pub fn raw(&self) -> &Value {
        &self.raw
    }
}

impl fmt::Display for LanguageError {
    /// Writes the code and the message.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.message())
    }
}

impl std::error::Error for LanguageError {}

/// Event of the server (`nurt/event`): progress and output of an execution,
/// background jobs, log changes, free space, schedules and log messages.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    raw: Value,
}

impl Event {
    /// Event from a JSON value.
    #[must_use]
    pub fn from_value(raw: Value) -> Self {
        Self { raw }
    }

    /// Type of the event, for example `exec.finished` or `job.progress`.
    #[must_use]
    pub fn kind(&self) -> &str {
        self.raw
            .get("t")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    /// Sequence number of the event within its execution.
    #[must_use]
    pub fn seq(&self) -> Option<u64> {
        self.raw.get("seq").and_then(Value::as_u64)
    }

    /// Identifier of the background job the event belongs to; `None` for
    /// events that are not job events.
    #[must_use]
    pub fn job_id(&self) -> Option<&str> {
        if self.kind().starts_with("job.") {
            self.raw.get("id").and_then(Value::as_str)
        } else {
            None
        }
    }

    /// The whole event as JSON.
    #[must_use]
    pub fn raw(&self) -> &Value {
        &self.raw
    }

    /// The whole event as JSON, by value.
    #[must_use]
    pub fn into_raw(self) -> Value {
        self.raw
    }
}

#[cfg(test)]
#[path = "tests/response.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
