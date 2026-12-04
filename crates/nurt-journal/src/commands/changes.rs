// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-journal::commands::changes
// Responsibility:   Stage of the `session.changes` command: the files changed in a session as `change` records, with operations, line counts and one difference per file.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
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
use nurt_contracts::journal::{SessionChangeKind, SessionId};
use nurt_contracts::record::{Change, ChangeAction, Effect, EffectStatus};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, OrderKey, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo, StreamOrder,
};
use nurt_contracts::value::{Fields, Path, Record, Size, Value};

use super::view::{self, FileView, SessionView};
use super::{Params, Point, records};

const NAME: &str = "session.changes";

/// Flag of a file changed by a program or a person outside the journal after
/// the last operation of the session.
pub(super) const FLAG_EXTERNAL: &str = "changed_outside_nurt";

/// Flag of a file whose content is not text.
pub(super) const FLAG_BINARY: &str = "binary";

/// Flag of a file too large to be read for the comparison.
pub(super) const FLAG_TOO_LARGE: &str = "too_large_to_compare";

/// Flag of a file whose previous content the journal did not keep.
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
                ErrorCode::InvalidValue,
                "the changes of a session need a session; set the request option `session` or give `agent`",
            )
        }),
    }
}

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
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let parsed = parse(args)?;
        Ok(super::static_info(parsed.path.into_iter().collect()))
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Changes {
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
mod tests {
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::record::Change;
    use nurt_contracts::value::Value;

    use super::super::testing::{Env, call, read};
    use super::*;

    fn changes_of(records: &[Record]) -> Vec<Change> {
        records
            .iter()
            .map(|record| Change::try_from(record.clone()).unwrap())
            .collect()
    }

    fn by_path<'a>(changes: &'a [Change], env_path: &str) -> &'a Change {
        changes
            .iter()
            .find(|change| change.path.as_str().ends_with(env_path))
            .unwrap_or_else(|| panic!("no change of {env_path}: {changes:?}"))
    }

    #[test]
    fn lists_the_net_change_of_every_file_once_ordered_by_path() {
        let env = Env::new();
        let b = env.seed("b.txt", b"one\ntwo\n");
        let a = env.seed("a.txt", b"x\n");
        env.write(&b, b"one\nTWO\nthree\n");
        env.write(&b, b"one\n2\nthree\n");
        env.write(&a, b"y\n");
        let ctx = env.ctx(NAME);
        let listed = read(&Changes, &call(NAME, &[]), &ctx).unwrap();
        let changes = changes_of(&listed);
        let paths: Vec<&str> = changes.iter().map(|change| change.path.as_str()).collect();
        let expected =
            ["/home/user/docs/a.txt", "/home/user/docs/b.txt"].map(nurt_testkit::paths::abs);
        assert_eq!(paths, expected, "{changes:?}");
        let b_change = by_path(&changes, "b.txt");
        assert_eq!(b_change.action, ChangeAction::Modify);
        assert_eq!(b_change.operations, Some(2));
        assert_eq!((b_change.added, b_change.removed), (Some(2), Some(1)));
        assert_eq!(b_change.size_before, Some(Size::from_bytes(8)));
        assert!(b_change.diff.is_none());
        assert!(b_change.flags.is_none());
    }

    #[test]
    fn the_stream_starts_with_the_counters_of_the_result() {
        let env = Env::new();
        let a = env.seed("a.txt", b"x\n");
        env.write(&a, b"y\n");
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[]);
        let output = ReadStage::execute(
            &Changes,
            &args,
            nurt_contracts::stage::StageInput::none(),
            &ctx,
        )
        .unwrap();
        let header = Effect::try_from(output.header.unwrap()).unwrap();
        let summary = header.summary.unwrap();
        assert_eq!(summary.get("operations"), Some(&1));
        assert_eq!(summary.get("files"), Some(&1));
        assert_eq!(summary.get("modified"), Some(&1));
        assert_eq!(summary.get("expired_operations"), Some(&0));
    }

    #[test]
    fn diff_gives_one_difference_per_file_from_the_first_content() {
        let env = Env::new();
        let a = env.seed("a.txt", b"one\ntwo\nthree\n");
        env.write(&a, b"one\nTWO\nthree\n");
        env.write(&a, b"one\n2\nthree\n");
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("diff", Value::Bool(true))]);
        let changes = changes_of(&read(&Changes, &args, &ctx).unwrap());
        let hunks = changes[0].diff.as_ref().unwrap();
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines, [" one", "-two", "+2", " three"]);
    }

    #[test]
    fn a_file_changed_and_changed_back_is_not_listed() {
        let env = Env::new();
        let a = env.seed("a.txt", b"x\n");
        env.write(&a, b"y\n");
        env.write(&a, b"x\n");
        let ctx = env.ctx(NAME);
        let listed = read(&Changes, &call(NAME, &[]), &ctx).unwrap();
        assert!(listed.is_empty(), "{listed:?}");
    }

    #[test]
    fn a_change_after_the_last_operation_is_marked_as_outside() {
        let env = Env::new();
        let a = env.seed("a.txt", b"x\n");
        env.write(&a, b"y\n");
        env.change_outside(&a, b"z\n");
        let ctx = env.ctx(NAME);
        let changes = changes_of(&read(&Changes, &call(NAME, &[]), &ctx).unwrap());
        assert_eq!(
            changes[0].flags.as_deref(),
            Some([FLAG_EXTERNAL.to_owned()].as_slice())
        );
        assert_eq!(changes[0].added, Some(1));
    }

    #[test]
    fn other_sessions_and_earlier_operations_are_left_out() {
        let env = Env::new();
        let a = env.seed("a.txt", b"x\n");
        let b = env.seed("b.txt", b"x\n");
        env.write(&a, b"y\n");
        env.write_in(Some("s2"), &b, b"y\n");
        let c = env.seed("c.txt", b"x\n");
        env.write(&c, b"y\n");
        let ctx = env.ctx(NAME);
        let all = changes_of(&read(&Changes, &call(NAME, &[]), &ctx).unwrap());
        assert_eq!(all.len(), 2);
        let since = call(NAME, &[("since", Value::Int(2))]);
        let later = changes_of(&read(&Changes, &since, &ctx).unwrap());
        assert_eq!(later.len(), 1);
        assert!(later[0].path.as_str().ends_with("c.txt"));
        let other = call(NAME, &[("agent", Value::Text("s2".to_owned()))]);
        let theirs = changes_of(&read(&Changes, &other, &ctx).unwrap());
        assert_eq!(theirs.len(), 1);
        assert!(theirs[0].path.as_str().ends_with("b.txt"));
    }

    #[test]
    fn path_and_glob_narrow_the_files_and_a_mark_names_the_start() {
        let env = Env::new();
        let a = env.seed("a.txt", b"x\n");
        let b = env.seed("b.md", b"x\n");
        env.write(&a, b"y\n");
        let ctx = env.ctx(NAME);
        env.mark("s1", "task");
        env.write(&b, b"y\n");
        let glob = call(NAME, &[("glob", Value::Text("*.md".to_owned()))]);
        let found = changes_of(&read(&Changes, &glob, &ctx).unwrap());
        assert_eq!(found.len(), 1);
        let since = call(NAME, &[("since", Value::Text("task".to_owned()))]);
        let found = changes_of(&read(&Changes, &since, &ctx).unwrap());
        assert_eq!(found.len(), 1);
        assert!(found[0].path.as_str().ends_with("b.md"));
        let path = call(NAME, &[("path", Value::Path(a.to_language_string()))]);
        let found = changes_of(&read(&Changes, &path, &ctx).unwrap());
        assert_eq!(found.len(), 1);
        let unknown = call(NAME, &[("since", Value::Text("missing".to_owned()))]);
        assert_eq!(
            read(&Changes, &unknown, &ctx).unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn created_deleted_and_moved_files_are_listed_with_their_counts() {
        let env = Env::new();
        let gone = env.seed("gone.txt", b"1\n2\n");
        let moved = env.seed("moved.txt", b"m\n");
        let created = env.path_of("new.txt");
        env.create(&created, b"a\nb\nc\n");
        env.remove(&gone);
        let target = env.path_of("renamed.txt");
        env.rename(&moved, &target);
        let ctx = env.ctx(NAME);
        let changes = changes_of(&read(&Changes, &call(NAME, &[]), &ctx).unwrap());
        let new = by_path(&changes, "new.txt");
        assert_eq!(new.action, ChangeAction::Create);
        assert_eq!((new.added, new.removed), (Some(3), Some(0)));
        let old = by_path(&changes, "gone.txt");
        assert_eq!(old.action, ChangeAction::Delete);
        assert_eq!((old.added, old.removed), (Some(0), Some(2)));
        let renamed = by_path(&changes, "renamed.txt");
        assert_eq!(renamed.action, ChangeAction::Rename);
        assert!(
            renamed
                .from
                .as_ref()
                .unwrap()
                .as_str()
                .ends_with("moved.txt")
        );
        assert_eq!((renamed.added, renamed.removed), (Some(0), Some(0)));
        assert_eq!(changes.len(), 3, "{changes:?}");
    }

    #[test]
    fn binary_content_has_no_line_counts() {
        let env = Env::new();
        let a = env.seed("a.bin", &[0, 1, 2]);
        env.write(&a, &[0, 1, 3]);
        let ctx = env.ctx(NAME);
        let changes = changes_of(&read(&Changes, &call(NAME, &[]), &ctx).unwrap());
        assert_eq!(changes[0].added, None);
        assert_eq!(
            changes[0].flags.as_deref(),
            Some([FLAG_BINARY.to_owned()].as_slice())
        );
    }

    #[test]
    fn a_call_without_a_session_needs_agent() {
        let env = Env::new();
        let ctx = env.ctx_with(NAME, |options| options.session = None);
        let error = read(&Changes, &call(NAME, &[]), &ctx).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
