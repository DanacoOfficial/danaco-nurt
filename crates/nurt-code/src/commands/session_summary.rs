// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::commands::session_summary
// Responsibility:   The `session.summary` stage: a markdown summary of the changes of a session, composed from data only, and its structured form.
// Dependencies:     nurt_contracts, globset
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `session.summary` stage: a markdown summary of the changes of a
//! session, composed from data only, and its structured form.
//!
//! The stage reads the net changes of the files of the session from the
//! journal ([`LogStore::session_changes`]), the marks of the session, and
//! the reasons that the recorded programs state; the symbols of the files are
//! compared with the built-in grammars of this crate. The command belongs to
//! the group `journal` of the catalog and lives here because the analysis of
//! source code is a service of this crate, which the journal does not use.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{LogStore, OpId, SessionChangesQuery, SessionId};
use nurt_contracts::record::Group;
use nurt_contracts::stage::{
    BoundArgs, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput,
};
use nurt_contracts::value::{Record, Value};

use crate::commands::definition::shared;
use crate::registry::Registry;
use crate::summary::{
    SessionFacts, commit_values, directory_values, render_markdown_in, summarize,
};

const COMMAND: &str = "session.summary";

/// Form of the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// One text in markdown.
    Markdown,
    /// One `group` record per directory.
    Json,
}

/// Arguments of `session.summary`.
#[derive(Debug, Clone, PartialEq)]
struct Arguments {
    /// Operation number or mark; operations after it are summarized.
    since: Option<Since>,
    /// Path of a file or directory, as written.
    path: Option<String>,
    /// Pattern of the paths of the files.
    glob: Option<String>,
    /// Session of another agent.
    agent: Option<String>,
    /// Form of the result.
    form: Form,
}

/// Lower bound of the range.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Since {
    /// Operation number.
    Op(OpId),
    /// Name of a mark of the session.
    Mark(String),
}

fn parse(args: &BoundArgs) -> Result<Arguments> {
    let since = match args.value("since") {
        None | Some(Value::Null) => None,
        Some(Value::Int(number)) => Some(Since::Op(OpId(u64::try_from(*number).map_err(
            |_| {
                Error::new(
                    ErrorCode::InvalidValue,
                    format!(
                        "`since` {number} is not an operation number; give a number from 0 or the name of a mark"
                    ),
                )
            },
        )?))),
        Some(Value::Text(name)) if !name.trim().is_empty() => Some(Since::Mark(name.clone())),
        Some(Value::Text(_)) => {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`since` is empty; give an operation number or the name of a mark",
            ));
        }
        Some(_) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!("`{COMMAND}` expects int or text for `since`"),
            ));
        }
    };
    let glob = match args.value("glob") {
        None | Some(Value::Null) => None,
        Some(Value::Glob(text) | Value::Text(text)) => Some(text.clone()),
        Some(_) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!("`{COMMAND}` expects a glob for `glob`"),
            ));
        }
    };
    let form = match shared::word_arg(args, "format")?.as_deref() {
        None | Some("markdown") => Form::Markdown,
        Some("json") => Form::Json,
        Some(other) => {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!("`{other}` is not a value of `format`; use markdown or json"),
            ));
        }
    };
    Ok(Arguments {
        since,
        path: shared::path_arg(args, "path")?,
        glob,
        agent: shared::word_arg(args, "agent")?,
        form,
    })
}

/// Matcher of the `glob` parameter. A pattern without a separator matches the
/// name of a file at any depth.
fn matcher(pattern: &str) -> Result<globset::GlobMatcher> {
    let full = if pattern.contains('/') || pattern.contains('\\') {
        pattern.to_owned()
    } else {
        format!("**/{pattern}")
    };
    globset::GlobBuilder::new(&full)
        .literal_separator(true)
        .build()
        .map(|glob| glob.compile_matcher())
        .map_err(|error| {
            Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`glob` `{pattern}` is not a valid pattern: {}",
                    error.kind()
                ),
            )
        })
}

/// Operation number that a mark of the session was set at.
fn mark_op(store: &dyn LogStore, session: &SessionId, name: &str) -> Result<OpId> {
    let marks = store.session_marks(session)?;
    match marks.iter().find(|mark| mark.name == name) {
        Some(mark) => Ok(mark.op),
        None => {
            let known: Vec<&str> = marks.iter().map(|mark| mark.name.as_str()).collect();
            let hint = if known.is_empty() {
                "the session has no marks; set one with session.mark".to_owned()
            } else {
                format!("known marks: {}", known.join(", "))
            };
            Err(Error::new(
                ErrorCode::NotFound,
                format!("this session has no mark named `{name}`; {hint}"),
            ))
        }
    }
}

/// Implementation of `session.summary`.
///
/// ```
/// use nurt_code::commands::session_summary::SessionSummary;
/// use nurt_contracts::stage::StageImpl;
///
/// let stage = SessionSummary::new();
/// assert_eq!(stage.descriptor().command, "session.summary");
/// ```
pub struct SessionSummary {
    registry: &'static Registry,
}

impl SessionSummary {
    /// Stage that compares symbols with the built-in grammars.
    #[must_use]
    pub fn new() -> Self {
        Self {
            registry: Registry::builtin(),
        }
    }
}

impl Default for SessionSummary {
    fn default() -> Self {
        Self::new()
    }
}

impl StageImpl for SessionSummary {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for SessionSummary {
    /// Summarises the file changes a session made, limited by the optional mark or operation, path and glob, and returns the summary as a stream of records.
    ///
    /// # Errors
    ///
    /// Returns an error when the context has no operation store, when no session is given, when the `since` mark is unknown, when `path` is not absolute, when the glob is invalid or when the store cannot be read.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let parsed = parse(args)?;
        let store = ctx.log().ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                format!("the execution context of `{COMMAND}` has no operation store"),
            )
        })?;
        let session = match parsed.agent.as_deref() {
            Some(agent) => SessionId(agent.to_owned()),
            None => ctx.options().session.clone().map(SessionId).ok_or_else(|| {
                Error::new(
                    ErrorCode::MissingParam,
                    "the summary of a session needs a session; set the request option `session` or give `agent`",
                )
            })?,
        };
        let after = match &parsed.since {
            None => None,
            Some(Since::Op(op)) => Some(*op),
            Some(Since::Mark(name)) => Some(mark_op(store, &session, name)?),
        };
        let path = match parsed.path.as_deref() {
            None => None,
            Some(text) => {
                let resolved = shared::resolve_path(ctx, text)?;
                Some(AbsPath::new(resolved).map_err(|_| {
                    Error::new(
                        ErrorCode::InvalidValue,
                        format!("`path` `{text}` is not an absolute path"),
                    )
                })?)
            }
        };
        let filter = parsed.glob.as_deref().map(matcher).transpose()?;
        ctx.checkpoint()?;
        let found = store.session_changes(&SessionChangesQuery {
            session: session.clone(),
            after,
            path,
            with_content: true,
        })?;
        let reasons = store.session_reasons(&session, after)?;
        let marks = store.session_marks(&session)?;
        let files: Vec<_> = found
            .files
            .iter()
            .filter(|change| {
                filter.as_ref().is_none_or(|filter| {
                    filter.is_match(change.path.to_language_string())
                        || change
                            .from
                            .as_ref()
                            .is_some_and(|from| filter.is_match(from.to_language_string()))
                })
            })
            .cloned()
            .collect();
        let summary = summarize(
            self.registry,
            &SessionFacts {
                session: &session.0,
                since: after,
                operations: &found.operations,
                expired: &found.expired,
                files: &files,
                reasons: &reasons,
                marks: &marks,
            },
        );
        match parsed.form {
            Form::Markdown => Ok(StageOutput::value(Value::Text(render_markdown_in(
                &summary,
                ctx.options().base.as_deref(),
            )))),
            Form::Json => {
                let groups: Vec<Record> = directory_values(&summary)
                    .into_iter()
                    .map(|(directory, items)| {
                        let count = u64::try_from(items.len()).unwrap_or(u64::MAX);
                        Record::from(Group {
                            key: Value::Path(directory),
                            count,
                            items: Some(items),
                        })
                    })
                    .collect();
                let mut output = StageOutput::records(RecordStream::from_records(groups));
                let commits = commit_values(&summary);
                if !commits.is_empty() {
                    output = output.with_header(Record::from(Group {
                        key: Value::Text("commits".to_owned()),
                        count: u64::try_from(commits.len()).unwrap_or(u64::MAX),
                        items: Some(commits),
                    }));
                }
                Ok(output)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::ArgValue;

    use super::*;

    fn args(given: &[(&str, Value)]) -> BoundArgs {
        let mut args = BoundArgs::new(COMMAND);
        for name in ["since", "path", "glob", "agent", "format"] {
            args.insert(name, ArgValue::Absent, true);
        }
        for (name, value) in given {
            args.insert(*name, ArgValue::Value(value.clone()), false);
        }
        args
    }

    #[test]
    fn reads_the_arguments_and_defaults_to_markdown() {
        let none = parse(&args(&[])).unwrap();
        assert_eq!(none.form, Form::Markdown);
        assert_eq!(
            (none.since, none.path, none.glob, none.agent),
            (None, None, None, None)
        );
        let given = parse(&args(&[
            ("since", Value::Text("task".to_owned())),
            ("glob", Value::Glob("*.rs".to_owned())),
            ("agent", Value::Text("agent-a".to_owned())),
            ("format", Value::Enum("json".to_owned())),
            ("path", Value::Path("/home/user/app".to_owned())),
        ]))
        .unwrap();
        assert_eq!(given.since, Some(Since::Mark("task".to_owned())));
        assert_eq!(given.glob.as_deref(), Some("*.rs"));
        assert_eq!(given.agent.as_deref(), Some("agent-a"));
        assert_eq!(given.form, Form::Json);
        assert_eq!(given.path.as_deref(), Some("/home/user/app"));
        let number = parse(&args(&[("since", Value::Int(4))])).unwrap();
        assert_eq!(number.since, Some(Since::Op(OpId(4))));
    }

    #[test]
    fn rejects_values_that_are_not_valid() {
        for (name, value) in [
            ("since", Value::Int(-1)),
            ("since", Value::Text(" ".to_owned())),
            ("format", Value::Enum("html".to_owned())),
        ] {
            let error = parse(&args(&[(name, value)])).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{name}");
        }
        let wrong = parse(&args(&[("since", Value::Bool(true))])).unwrap_err();
        assert_eq!(wrong.code(), ErrorCode::Type);
        assert_eq!(matcher("[").unwrap_err().code(), ErrorCode::InvalidValue);
    }

    #[test]
    fn describes_a_source_stage_without_input() {
        let descriptor = SessionSummary::new().descriptor();
        assert_eq!(descriptor.command, COMMAND);
        assert!(descriptor.source);
        assert!(SessionSummary::new().as_read().is_some());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
