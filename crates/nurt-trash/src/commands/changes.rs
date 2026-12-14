// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::changes
// Responsibility:   Stage of the `session.changes` command: the files changed in a session as `change` records, with operations, line counts and one difference per file.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `session.changes` command: the files changed in a session as
//! `change` records, with operations, line counts and one difference per
//! file.
//!
//! The records are ordered by path. A file the session changed is listed once
//! with the net change from its first state in the range to its current
//! state; with `diff: true` the record carries one difference between those
//! two states. The first record of the stream describes the whole result: the
//! counters of the changes and the operations that expired and are missing
//! from it.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::{SessionChangeKind, SessionId};
use nurt_contracts::record::{Change, ChangeAction, Effect, EffectStatus};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, OrderKey, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo, StreamOrder,
};
use nurt_contracts::value::{Fields, Path, Record, Size, Value};

use super::view::{self, FileView, SessionView};
use super::{Params, Point, records};

const NAME: &str = "session.changes";

/// Flag of a file changed by a program or a person outside the log after
/// the last operation of the session.
pub(super) const FLAG_EXTERNAL: &str = "changed_outside_nurt";

/// Flag of a file whose content is not text.
pub(super) const FLAG_BINARY: &str = "binary";

/// Flag of a file too large to be read for the comparison.
pub(super) const FLAG_TOO_LARGE: &str = "too_large_to_compare";

/// Flag of a file whose previous content the log did not keep.
pub(super) const FLAG_NOT_KEPT: &str = "previous_content_not_kept";

/// Flag of a directory.
pub(super) const FLAG_DIRECTORY: &str = "directory";

/// Arguments of `session.changes`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ChangesArgs {
    since: Option<Point>,
    path: Option<String>,
    glob: Option<String>,
    diff: bool,
    agent: Option<String>,
}

/// Reads the arguments of `session.changes`.
pub(super) fn parse(args: &BoundArgs) -> Result<ChangesArgs> {
    let params = Params::new(args);
    Ok(ChangesArgs {
        since: params.point("since")?,
        path: params.path("path")?,
        glob: params.pattern("glob")?,
        diff: params.flag("diff")?,
        agent: params.text("agent")?,
    })
}

/// Session whose changes a call reports: the one named by `agent`, otherwise
/// the session of the request.
pub(super) fn target_session(ctx: &ExecCtx, agent: Option<&str>) -> Result<SessionId> {
    match agent {
        Some(agent) => Ok(SessionId(agent.to_owned())),
        None => super::session(ctx).ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                "the changes of a session need a session; set the request option `session` or give `agent`",
            )
        }),
    }
}

/// Converts the kind of the session change into the change action.
fn action(kind: SessionChangeKind) -> ChangeAction {
    match kind {
        SessionChangeKind::Create => ChangeAction::Create,
        SessionChangeKind::Modify => ChangeAction::Modify,
        SessionChangeKind::Delete => ChangeAction::Delete,
        SessionChangeKind::Rename => ChangeAction::Rename,
    }
}

/// Flags that qualify a change.
pub(super) fn flags(view: &FileView) -> Vec<String> {
    let change = &view.change;
    let mut flags = Vec::new();
    if change.directory {
        flags.push(FLAG_DIRECTORY);
    }
    if change.external {
        flags.push(FLAG_EXTERNAL);
    }
    if view.binary {
        flags.push(FLAG_BINARY);
    }
    if view.too_large {
        flags.push(FLAG_TOO_LARGE);
    }
    if !change.kept && change.kind != SessionChangeKind::Create && !change.directory {
        flags.push(FLAG_NOT_KEPT);
    }
    flags.into_iter().map(str::to_owned).collect()
}

/// `change` record of one file.
pub(super) fn change_record(view: &FileView, with_diff: bool) -> Change {
    let session_change = &view.change;
    let mut change = Change::new(
        Path::from(session_change.path.to_language_string()),
        action(session_change.kind),
    );
    change.raw_path = session_change.path.raw_bytes();
    if let Some(from) = &session_change.from {
        change.from = Some(Path::from(from.to_language_string()));
        change.raw_from = from.raw_bytes();
        change.to = Some(change.path.clone());
        change.raw_to = change.raw_path.clone();
    }
    change.size_before = session_change.size_before.map(Size::from_bytes);
    change.size_after = session_change.size_after.map(Size::from_bytes);
    change.hash_before = session_change.hash_before.map(|hash| hash.to_string());
    change.hash_after = session_change.hash_after.map(|hash| hash.to_string());
    change.operations = Some(records::count(session_change.ops.len()));
    if let Some((added, removed)) = view.counts {
        change.added = Some(added);
        change.removed = Some(removed);
    }
    let flags = flags(view);
    if !flags.is_empty() {
        change.flags = Some(flags);
    }
    if with_diff && !view.hunks.is_empty() {
        change.diff = Some(view.hunks.clone());
    }
    change
}

/// Record that describes the whole result.
fn header(view: &SessionView) -> Record {
    let count = |kind: SessionChangeKind| {
        view.files
            .iter()
            .filter(|file| file.change.kind == kind)
            .count()
    };
    let external = view
        .files
        .iter()
        .filter(|file| file.change.external)
        .count();
    let summary = [
        ("operations", view.operations.len()),
        ("files", view.files.len()),
        ("created", count(SessionChangeKind::Create)),
        ("modified", count(SessionChangeKind::Modify)),
        ("deleted", count(SessionChangeKind::Delete)),
        ("renamed", count(SessionChangeKind::Rename)),
        ("changed_outside_nurt", external),
        ("expired_operations", view.expired.len()),
    ]
    .into_iter()
    .map(|(name, len)| (name.to_owned(), records::count(len)))
    .collect();
    let mut after = Fields::new();
    after.insert("session".to_owned(), Value::Text(view.session.0.clone()));
    if let Some(op) = view.after {
        after.insert("since".to_owned(), records::number(op.0));
    }
    if let Some(first) = view.operations.first() {
        after.insert("first_op".to_owned(), records::number(first.0));
    }
    if let Some(last) = view.operations.last() {
        after.insert("last_op".to_owned(), records::number(last.0));
    }
    after.insert("expired".to_owned(), records::op_list(&view.expired));
    Record::from(Effect {
        targets: Some(records::count(view.files.len())),
        summary: Some(summary),
        after: Some(Value::Map(after)),
        ..records::effect(NAME, EffectStatus::Ok)
    })
}

/// The `session.changes` command.
pub(super) struct Changes;

impl StageImpl for Changes {
    /// Returns the descriptor of the changes stage.
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    /// Checks the arguments statically and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let parsed = parse(args)?;
        Ok(super::static_info(parsed.path.into_iter().collect()))
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Changes {
    /// Executes the read operation of the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let parsed = parse(args)?;
        let session = target_session(ctx, parsed.agent.as_deref())?;
        let store = super::store(ctx)?;
        ctx.checkpoint()?;
        let selection = view::Selection {
            since: parsed.since,
            path: super::resolve_opt(ctx, parsed.path.as_deref())?,
            glob: parsed.glob,
            hunks: parsed.diff,
        };
        let loaded = view::load(store, &session, &selection)?;
        let listed: Vec<Record> = loaded
            .files
            .iter()
            .map(|file| Record::from(change_record(file, parsed.diff)))
            .collect();
        let order = StreamOrder {
            keys: vec![OrderKey {
                field: "path".to_owned(),
                descending: false,
            }],
        };
        Ok(StageOutput::records(RecordStream::from_records(listed))
            .with_header(header(&loaded))
            .with_order(order))
    }
}

#[cfg(test)]
#[path = "tests/changes.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
