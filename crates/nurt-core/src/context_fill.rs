// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::context_fill
// Responsibility:   A parameter `path` that a call omits is the file that the session changed last, and the program that ran says so in `ran`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Omitted parameters filled from the facts of the session.
//!
//! A program of one stage that fails with `E_MISSING_PARAM` for the parameter
//! `path` runs with `path` set to the file that the session changed last
//! (the last record of `@changed`), when the session has one. The report names
//! the program that ran in `ran`, so the filled value is always visible. The
//! base directory of the session is filled by the call itself (`base` of the
//! state of the session).

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;

use crate::context;
use crate::engine::{Engine, Prepared, request_config};
use crate::frontend::Compiled;

/// The only parameter that the facts of the session fill.
const FILLED_PARAMETER: &str = "path";

/// The name of the only parameter that an error of a missing parameter lists
/// as expected; `None` for any other error.
fn missing_parameter(error: &Error) -> Option<&str> {
    if error.code() != ErrorCode::MissingParam {
        return None;
    }
    match error.expected.as_ref()?.as_array()?.as_slice() {
        [name] => name.as_str(),
        _ => None,
    }
}

/// A text as a literal of a program, in quotes.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Whether `text` is one stage: one line without a pipe.
fn is_one_stage(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && !text.contains("|>") && !text.contains('\n')
}

impl Engine {
    /// Compiles `text` again with `path` set to the file that the session
    /// changed last, when `error` says that only `path` is missing. Returns
    /// `None` when the error is another, the program has several stages, the
    /// session has no changed file or the program does not compile.
    pub(crate) fn fill_from_context(
        &self,
        error: &Error,
        text: &str,
        variant: Option<SyntaxVariant>,
        prepared: &Prepared,
    ) -> Option<Compiled> {
        if missing_parameter(error) != Some(FILLED_PARAMETER) || !is_one_stage(text) {
            return None;
        }
        let state = self.inner.state.as_ref()?;
        let session = prepared.session.as_ref()?;
        let facts = context::load(state, session.as_str());
        let file = facts.changed.last()?;
        let program = format!(
            "{} {FILLED_PARAMETER}: {}",
            text.trim_end(),
            quote(&file.path)
        );
        let mut compiled = self
            .inner
            .frontend
            .compile(&program, variant, &request_config(prepared))
            .ok()?;
        compiled.ran = Some(program);
        Some(compiled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An error that lists `names` as expected.
    fn missing(names: &[&str]) -> Error {
        Error::new(ErrorCode::MissingParam, "missing").with_expected(serde_json::json!(names))
    }

    /// Only an error that lists `path` alone is the one that is filled.
    #[test]
    fn only_a_missing_path_is_filled() {
        assert_eq!(missing_parameter(&missing(&["path"])), Some("path"));
        assert_eq!(missing_parameter(&missing(&["path", "to"])), None);
        let other = Error::new(ErrorCode::Arg, "other").with_expected(serde_json::json!(["path"]));
        assert_eq!(missing_parameter(&other), None);
    }

    /// A program with a pipe or several lines is not one stage.
    #[test]
    fn one_stage_is_one_line_without_a_pipe() {
        assert!(is_one_stage("read lines: 1..5"));
        assert!(!is_one_stage("find \"/x\" |> count"));
        assert!(!is_one_stage("read\nread"));
        assert!(!is_one_stage("  "));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
