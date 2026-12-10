// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::context_stage
// Responsibility:   The command `context`: the facts of the session of the call in one record.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `context`: the facts of the session of the call in one record.
//!
//! The record is the short summary a caller reads before it decides the next
//! call: the session and its base directory, the number of calls, the last
//! result, the number of files the session changed, the number of calls that
//! failed with the latest failure, and the number of background jobs that run.
//! The lists themselves are the references `@last`, `@changed` and `@failed`.

use nurt_contracts::continuation::EvalRunner;
use nurt_contracts::error::Result;
use nurt_contracts::stage::{
    BoundArgs, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::context::{CONTEXT_COMMAND, SessionFacts, load_at};

/// Program that lists the background jobs that run.
const RUNNING_JOBS: &str = "jobs state: running";

/// `context`: the summary of the facts of the session.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Context;

impl StageImpl for Context {
    /// Describes the command as a source of records that takes no input.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: CONTEXT_COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the command as a stage that only reads.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Context {
    /// Reads the facts kept for the session of the call and returns the
    /// summary record; a call without a session or without a state directory
    /// gets the summary of no facts, and the command never fails.
    fn execute<'a>(
        &'a self,
        _args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let session = ctx.options().session.as_deref();
        let facts = match (ctx.state_dir(), session) {
            (Some(root), Some(id)) => load_at(root, id),
            _ => SessionFacts::default(),
        };
        let base = ctx
            .options()
            .base
            .clone()
            .or_else(|| ctx.config().scope.base.clone());
        let mut record = summary(session, base.as_deref(), &facts, running_jobs(ctx));
        if let Some(kind) = base.as_deref().and_then(project_kind) {
            record.set("project", Value::Text(kind.to_owned()));
        }
        Ok(StageOutput::records(RecordStream::once(record)))
    }
}

/// Manifests that name the kind of a project, in the order they are looked for.
const MANIFESTS: [(&str, &str); 5] = [
    ("Cargo.toml", "rust"),
    ("package.json", "node"),
    ("go.mod", "go"),
    ("pyproject.toml", "python"),
    ("pom.xml", "java"),
];

/// The kind of the project in `base`, named by the first manifest it holds;
/// `code.profile` gives the full profile of the repository.
fn project_kind(base: &str) -> Option<&'static str> {
    MANIFESTS
        .iter()
        .find(|(manifest, _)| std::path::Path::new(base).join(manifest).is_file())
        .map(|(_, kind)| *kind)
}

/// Number of background jobs that run; zero when the engine cannot list them,
/// because the summary of the session does not fail for a fact it lacks.
fn running_jobs(ctx: &ExecCtx) -> usize {
    ctx.extensions()
        .get::<dyn EvalRunner>()
        .and_then(|runner| {
            runner
                .eval(RUNNING_JOBS, ctx.options().base.as_deref())
                .ok()
        })
        .map_or(0, |records| records.len())
}

/// The record of the summary: only the facts the session has are fields.
fn summary(session: Option<&str>, base: Option<&str>, facts: &SessionFacts, jobs: usize) -> Record {
    let mut record = Record::new(RecordKind::Map);
    let mut text = |name: &str, value: Option<&str>| {
        if let Some(value) = value {
            record.set(name, Value::Text(value.to_owned()));
        }
    };
    text("session", session);
    text("base", base);
    text(
        "last",
        facts.last.as_ref().map(|last| last.program.as_str()),
    );
    let failure = facts
        .failed
        .last()
        .map(|failed| format!("{}: {}", failed.code, failed.message));
    text("last_failure", failure.as_deref());
    let count = |number: usize| Value::Int(i64::try_from(number).unwrap_or(i64::MAX));
    record.set(
        "calls",
        Value::Int(i64::try_from(facts.calls).unwrap_or(i64::MAX)),
    );
    record.set(
        "last_records",
        facts.last.as_ref().map_or(Value::Int(0), |last| {
            Value::Int(i64::try_from(last.matched).unwrap_or(i64::MAX))
        }),
    );
    record.set("changed", count(facts.changed.len()));
    record.set("failed", count(facts.failed.len()));
    record.set("jobs", count(jobs));
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{ChangedFile, FailedCall};

    /// The summary of a session without facts has the counts and no text fields.
    #[test]
    fn a_session_without_facts_has_only_counts() {
        let record = summary(None, None, &SessionFacts::default(), 0);
        let names: Vec<&str> = record.field_names().collect();
        assert_eq!(
            names,
            ["calls", "last_records", "changed", "failed", "jobs"]
        );
        assert_eq!(record.get("calls"), Some(&Value::Int(0)));
    }

    /// A directory with a manifest is a project of that kind.
    #[test]
    fn a_manifest_names_the_kind_of_the_project() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().to_string_lossy().into_owned();
        assert_eq!(project_kind(&base), None);
        std::fs::write(temp.path().join("go.mod"), "module x\n").unwrap();
        assert_eq!(project_kind(&base), Some("go"));
    }

    /// The summary names the latest failure and counts the files and the jobs.
    #[test]
    fn the_summary_names_the_latest_failure() {
        let facts = SessionFacts {
            calls: 3,
            changed: vec![ChangedFile {
                path: "/a".to_owned(),
                action: "modify".to_owned(),
                call: 2,
            }],
            failed: vec![FailedCall {
                call: 3,
                program: "read \"/x\"".to_owned(),
                code: "E_NOT_FOUND".to_owned(),
                message: "no such file".to_owned(),
            }],
            ..SessionFacts::default()
        };
        let record = summary(Some("s-1"), Some("/work"), &facts, 2);
        assert_eq!(record.get("session"), Some(&Value::Text("s-1".to_owned())));
        assert_eq!(
            record.get("last_failure"),
            Some(&Value::Text("E_NOT_FOUND: no such file".to_owned()))
        );
        assert_eq!(record.get("changed"), Some(&Value::Int(1)));
        assert_eq!(record.get("jobs"), Some(&Value::Int(2)));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
