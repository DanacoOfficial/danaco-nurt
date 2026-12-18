// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::remove
// Responsibility:   `remove`: removes files, links and directory trees, and lines and matches from files.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `remove`: removes files, links and directory trees, and lines and
//! matches from files.
//!
//! Every removed entry is one target of the transaction: a directory is
//! removed with its content as one target, a link is removed as a link and
//! its target stays. A path inside another removed path is removed once,
//! with the enclosing directory. `line` and `match` records remove their
//! text from the file they come from; the file is written once, in its
//! original encoding and line endings.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Etag, FileKind, FileMeta, Fs};
use nurt_contracts::log::{Expect, FileOp, Mutation, MutationTx};
use nurt_contracts::report::{Notable, NotableEntry, tree_flags};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, StageDescriptor,
    StageImpl, StageInput,
};
use nurt_contracts::value::{Record, RecordKind, Size, Value};
use serde_json::Value as Json;

use super::conflict::{
    CHECK_REFERENCES, CHECKPOINT_INTERVAL, Source, Step, count, effect_output, flag,
    input_kind_error, missing_state, references_left, run_steps, walk_tree,
};
use crate::common::access::ensure_parents_writable;
use crate::common::etag::{Observed, check_if_match, parse_etag, stale_error};
use crate::common::params::{EncodingParam, OnMissing, on_missing_param};
use crate::common::path::{PATH_FIELD, path_list_arg_for_change, record_path};
use crate::common::protect;
use crate::common::text::{TextFile, encode_preserving, read_text, text_change};
use crate::common::text_diff::TextDiff;
use crate::registry;

const COMMAND: &str = "remove";
const PATH: &str = "path";
const LINE_FIELD: &str = "no";
const COLUMN_FIELD: &str = "column";
const TEXT_FIELD: &str = "text";
const ETAG_FIELD: &str = "etag";

/// Flag of the change of a directory removed with its content.
const TREE_FLAG: &str = "recursive";

/// Stage of `remove` for entries, lines and matches.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Remove;

/// Stages of this module.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Remove)]
}

impl StageImpl for Remove {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![
                RecordKind::Entry,
                RecordKind::RegistryValue,
                RecordKind::Line,
                RecordKind::Match,
            ]),
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// Counters of the `effect` record.
#[derive(Debug, Clone, Copy, Default)]
struct Summary {
    removed: u64,
    files: u64,
    directories: u64,
    links: u64,
    bytes: u64,
    missing: u64,
    lines: u64,
    matches: u64,
}

impl Summary {
    fn pairs(self) -> [(&'static str, u64); 8] {
        [
            ("removed", self.removed),
            ("files", self.files),
            ("directories", self.directories),
            ("links", self.links),
            ("bytes", self.bytes),
            ("missing", self.missing),
            ("lines", self.lines),
            ("matches", self.matches),
        ]
    }
}

/// Private state of the plan: the removals, and the text edits computed
/// again from the files in the apply step.
#[derive(Debug)]
struct RemoveState {
    steps: Vec<Step>,
    tree_bytes: Vec<(usize, u64)>,
    edits: Vec<TextEdit>,
    summary: Summary,
}

impl EffectStage for Remove {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let fs = ctx.require_fs()?;
        let on_missing = on_missing_param(args)?;
        let check_references = flag(args, CHECK_REFERENCES, false)?;
        let (entries, edits, registered) = read_input(args, input, ctx)?;
        let mut planner = Planner {
            fs,
            ctx,
            on_missing,
            steps: Vec::new(),
            tree_bytes: Vec::new(),
            removed: Vec::new(),
            edits: Vec::new(),
            edit_changes: Vec::new(),
            summary: Summary::default(),
        };
        planner.plan_entries(entries)?;
        planner.plan_registry(&registered)?;
        planner.plan_edits(edits)?;
        ensure_parents_writable(fs, planner.removed.iter())?;
        let mut notable = Vec::new();
        if check_references && let Some(entry) = references_left(ctx, &planner.removed)? {
            notable.push(entry);
        }
        Ok(planner.finish(notable))
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let fs = ctx.require_fs()?;
        let state = plan
            .take_state::<RemoveState>()
            .ok_or_else(|| missing_state(COMMAND))?;
        let mut steps = state.steps;
        for edit in &state.edits {
            let file = edit.read_current(ctx)?;
            let (step, _) = edit.step(&file, max_hunks(ctx))?;
            steps.push(step);
        }
        let mut changes = run_steps(tx, steps, fs)?;
        for (index, bytes) in &state.tree_bytes {
            if let Some(change) = changes.get_mut(*index) {
                change.size_before = Some(Size::from_bytes(*bytes));
            }
        }
        let output = effect_output(COMMAND, tx, &changes, &plan.notable, &state.summary.pairs());
        let mut outcome = EffectOutcome::new(output);
        outcome.changes = changes;
        Ok(outcome)
    }
}

/// Most hunks of a text difference that the report of the call carries.
fn max_hunks(ctx: &ExecCtx) -> usize {
    usize::try_from(ctx.config().report.diff_max_hunks).unwrap_or(usize::MAX)
}

/// Entries, text edits and registry paths of the input.
type Input = (Vec<Source>, BTreeMap<AbsPath, TextEdit>, Vec<String>);

/// Entries and text edits of the input, in input order for entries and by
/// path for edits, and the registry paths to remove.
fn read_input(args: &BoundArgs, input: StageInput<'_>, ctx: &ExecCtx) -> Result<Input> {
    let mut entries = Vec::new();
    let mut edits = BTreeMap::new();
    let mut registered = Vec::new();
    if input.is_none() {
        args.require(PATH)?;
        if let Some(texts) = registry::path_texts(args, PATH)? {
            return Ok((entries, edits, texts));
        }
        entries = path_list_arg_for_change(args, PATH, ctx)?
            .into_iter()
            .map(Source::from_path)
            .collect();
        return Ok((entries, edits, registered));
    }
    for (index, item) in input.into_records()?.enumerate() {
        if index % CHECKPOINT_INTERVAL == 0 {
            ctx.checkpoint()?;
        }
        let record = item?;
        match record.kind {
            RecordKind::Entry | RecordKind::RegistryValue => match registry::record_text(&record) {
                Some(text) => registered.push(text),
                None if record.kind == RecordKind::Entry => {
                    entries.push(Source::from_record(record, ctx)?);
                }
                None => return Err(input_kind_error(COMMAND, &record)),
            },
            RecordKind::Line | RecordKind::Match => {
                let path = record_path(&record, ctx)?;
                edits
                    .entry(path.clone())
                    .or_insert_with(|| TextEdit::new(path))
                    .add(&record)?;
            }
            _ => return Err(input_kind_error(COMMAND, &record)),
        }
    }
    Ok((entries, edits, registered))
}

struct Planner<'a> {
    fs: &'a dyn Fs,
    ctx: &'a ExecCtx,
    on_missing: OnMissing,
    steps: Vec<Step>,
    tree_bytes: Vec<(usize, u64)>,
    removed: Vec<AbsPath>,
    edits: Vec<TextEdit>,
    edit_changes: Vec<Step>,
    summary: Summary,
}

impl Planner<'_> {
    /// Plans the removal of the entries.
    fn plan_entries(&mut self, entries: Vec<Source>) -> Result<()> {
        let mut present: Vec<(AbsPath, FileMeta)> = Vec::new();
        for (index, source) in entries.into_iter().enumerate() {
            if index % CHECKPOINT_INTERVAL == 0 {
                self.ctx.checkpoint()?;
            }
            protect::check(self.ctx, &source.path)?;
            match source.observe(self.fs)? {
                Observed::Present(meta, _) => present.push((source.path, meta)),
                Observed::Absent if self.on_missing == OnMissing::Skip => self.summary.missing += 1,
                Observed::Absent => return Err(missing_error(&source.path)),
            }
        }
        present.sort_by(|left, right| left.0.cmp(&right.0));
        let mut kept: Option<AbsPath> = None;
        for (path, meta) in present {
            if kept.as_ref().is_some_and(|outer| path.starts_with(outer)) {
                continue;
            }
            self.remove_entry(&path, &meta)?;
            kept = Some(path);
        }
        Ok(())
    }

    /// Plans the removal of a single entry.
    fn remove_entry(&mut self, path: &AbsPath, meta: &FileMeta) -> Result<()> {
        let mut bytes = meta.size;
        let mut recursive = false;
        let mut inside_files = 0_u64;
        let mut inside_directories = 0_u64;
        match meta.kind {
            FileKind::Directory => {
                bytes = 0;
                self.summary.directories += 1;
                for entry in walk_tree(self.fs, self.ctx, path)? {
                    recursive = true;
                    match entry.kind {
                        FileKind::Directory => {
                            self.summary.directories += 1;
                            inside_directories += 1;
                        }
                        FileKind::Symlink | FileKind::Junction => {
                            self.summary.links += 1;
                            inside_files += 1;
                        }
                        _ => {
                            self.summary.files += 1;
                            inside_files += 1;
                            bytes = bytes.saturating_add(entry.meta.map_or(0, |meta| meta.size));
                        }
                    }
                }
            }
            FileKind::Symlink | FileKind::Junction => self.summary.links += 1,
            _ => self.summary.files += 1,
        }
        self.summary.bytes = self.summary.bytes.saturating_add(bytes);
        self.summary.removed += 1;
        let op = FileOp::remove(path.clone())
            .expecting(Expect::Etag(meta.etag()))
            .size_hint(bytes);
        let mut step = Step::op(op);
        if meta.kind == FileKind::Directory {
            let mut change = step.change();
            let mut flags = Vec::new();
            if recursive {
                flags.push(TREE_FLAG.to_owned());
            }
            flags.extend(tree_flags(inside_files, inside_directories));
            change.flags = Some(flags);
            step = step.with_detail(change);
        }
        if meta.kind == FileKind::Directory {
            self.tree_bytes.push((self.steps.len(), bytes));
        }
        self.steps.push(step);
        self.removed.push(path.clone());
        Ok(())
    }

    /// Plans the removal of the registry entries.
    fn plan_registry(&mut self, texts: &[String]) -> Result<()> {
        let removals =
            registry::plan_removals(self.ctx, texts, self.on_missing == OnMissing::Skip)?;
        self.summary.removed += removals.keys + removals.values;
        self.summary.directories += removals.keys;
        self.summary.files += removals.values;
        self.summary.missing += removals.missing;
        self.steps.extend(removals.steps);
        Ok(())
    }

    /// Plans the removal of the matched text in the files.
    fn plan_edits(&mut self, edits: BTreeMap<AbsPath, TextEdit>) -> Result<()> {
        for (_, mut edit) in edits {
            self.ctx.checkpoint()?;
            if let Some(removed) = self
                .removed
                .iter()
                .find(|removed| edit.path.starts_with(removed))
            {
                return Err(Error::new(
                    ErrorCode::InvalidValue,
                    format!(
                        "`{}` is removed with `{removed}` and edited in the same call: remove the file or its lines, not both",
                        edit.path
                    ),
                )
                .with_detail(PATH_FIELD, Json::from(edit.path.to_language_string())));
            }
            let file = read_text(self.ctx, &edit.path, EncodingParam::Auto)?;
            check_if_match(
                &edit.path,
                &Observed::Present(file.entry.clone(), Some(file.hash)),
                edit.etag.as_ref(),
            )?;
            edit.etag = Some(file.etag());
            let (step, counts) = edit.step(&file, max_hunks(self.ctx))?;
            self.summary.lines += counts.lines;
            self.summary.matches += counts.matches;
            self.edit_changes.push(step);
            self.edits.push(edit);
        }
        Ok(())
    }

    /// Finishes the planning and returns the effect plan.
    fn finish(self, mut notable: Vec<NotableEntry>) -> EffectPlan {
        let targets = self.steps.len() + self.edit_changes.len();
        if targets == 0 {
            notable.push(NotableEntry::new(Notable::NothingMatched));
        }
        let changes = self
            .steps
            .iter()
            .chain(&self.edit_changes)
            .map(Step::change)
            .collect();
        let mut plan = EffectPlan::new().with_state(RemoveState {
            steps: self.steps,
            tree_bytes: self.tree_bytes,
            edits: self.edits,
            summary: self.summary,
        });
        plan.changes = changes;
        plan.notable = notable;
        plan.bulk = targets > 1;
        plan
    }
}

/// Builds the error of a path that does not exist.
fn missing_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::NotFound,
        format!("`{path}` does not exist: pass `on_missing: skip` to ignore missing paths"),
    )
    .with_detail(PATH_FIELD, Json::from(path.to_language_string()))
}

/// Match to remove: its line and column, from 1, and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MatchSpan {
    line: u64,
    column: u64,
    text: String,
}

/// Lines and matches removed from one file.
#[derive(Debug, Clone)]
struct TextEdit {
    path: AbsPath,
    etag: Option<Etag>,
    lines: BTreeSet<u64>,
    matches: Vec<MatchSpan>,
}

/// Numbers of removed lines and matches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Counts {
    lines: u64,
    matches: u64,
}

impl TextEdit {
    /// Creates the edit of the file.
    fn new(path: AbsPath) -> Self {
        Self {
            path,
            etag: None,
            lines: BTreeSet::new(),
            matches: Vec::new(),
        }
    }

    /// Adds the record of a match to the edit.
    fn add(&mut self, record: &Record) -> Result<()> {
        if let Some(Value::Text(text)) = record.get(ETAG_FIELD) {
            let tag = parse_etag(text)?;
            match &self.etag {
                Some(known) if !known.matches(&tag) => {
                    return Err(stale_error(&self.path, known, Some(&tag)));
                }
                Some(_) => {}
                None => self.etag = Some(tag),
            }
        }
        let line = number(record, LINE_FIELD)?;
        if record.kind == RecordKind::Line {
            self.lines.insert(line);
            return Ok(());
        }
        let text = match record.get(TEXT_FIELD) {
            Some(Value::Text(text)) => text.clone(),
            _ => return Err(field_error(record, TEXT_FIELD, "a text")),
        };
        let span = MatchSpan {
            line,
            column: number(record, COLUMN_FIELD)?,
            text,
        };
        if !self.matches.contains(&span) {
            self.matches.push(span);
        }
        Ok(())
    }

    /// Reads the file again for the apply step and checks that it is the
    /// version the plan read.
    fn read_current(&self, ctx: &ExecCtx) -> Result<TextFile> {
        let file = read_text(ctx, &self.path, EncodingParam::Auto)?;
        check_if_match(
            &self.path,
            &Observed::Present(file.meta.clone(), Some(file.hash)),
            self.etag.as_ref(),
        )?;
        Ok(file)
    }

    /// Step that writes the file without the removed text.
    fn step(&self, file: &TextFile, max_hunks: usize) -> Result<(Step, Counts)> {
        let (text, counts) = self.apply(&file.text)?;
        let bytes = encode_preserving(&text, file)?;
        let mut change = text_change(file, &bytes);
        change.diff = Some(TextDiff::between(&file.path, &file.text, &text, max_hunks).hunks);
        change.removed = (counts.lines > 0).then_some(counts.lines);
        change.replacements = (counts.matches > 0).then_some(counts.matches);
        let step = Step::new(file.target(), vec![Mutation::WriteBytes(bytes)]).with_detail(change);
        Ok((step, counts))
    }

    /// Text without the removed lines and matches. A removed line takes its
    /// line ending with it; when the last line of a text without a final
    /// line ending is removed, the line ending before it goes as well.
    fn apply(&self, text: &str) -> Result<(String, Counts)> {
        let starts = line_starts(text);
        let line_range = |line: u64| -> Result<Range<usize>> {
            let index = usize::try_from(line - 1).unwrap_or(usize::MAX);
            let start = *starts
                .get(index)
                .ok_or_else(|| self.line_error(line, starts.len()))?;
            let end = starts.get(index + 1).copied().unwrap_or(text.len());
            Ok(start..end)
        };
        let mut ranges = Vec::new();
        for line in &self.lines {
            ranges.push(line_range(*line)?);
        }
        for span in &self.matches {
            let line = line_range(span.line)?;
            // The column counts within the line, up to its line ending; the
            // text of a match may run on into the following lines.
            let within = text[line.clone()].trim_end_matches(['\n', '\r']);
            let offset = within
                .char_indices()
                .map(|(offset, _)| offset)
                .chain(std::iter::once(within.len()))
                .nth(usize::try_from(span.column - 1).unwrap_or(usize::MAX))
                .filter(|offset| text[line.start + offset..].starts_with(&span.text))
                .ok_or_else(|| self.moved_match_error(span))?;
            let start = line.start + offset;
            ranges.push(start..start + span.text.len());
        }
        ranges.sort_by_key(|range| (range.start, range.end));
        let mut result = String::with_capacity(text.len());
        let mut position = 0;
        for range in ranges {
            if range.start > position {
                result.push_str(&text[position..range.start]);
            }
            position = position.max(range.end);
        }
        result.push_str(&text[position..]);
        let open_end = !text.ends_with(['\n', '\r']);
        let last_removed = self
            .lines
            .last()
            .is_some_and(|line| usize::try_from(*line).is_ok_and(|line| line == starts.len()));
        if open_end && last_removed {
            let ending = if result.ends_with("\r\n") {
                2
            } else {
                usize::from(result.ends_with(['\n', '\r']))
            };
            result.truncate(result.len() - ending);
        }
        let counts = Counts {
            lines: count(self.lines.len()),
            matches: count(self.matches.len()),
        };
        Ok((result, counts))
    }

    /// Builds the error of a line that does not exist.
    fn line_error(&self, line: u64, lines: usize) -> Error {
        Error::new(
            ErrorCode::Stale,
            format!(
                "line {line} is outside `{}`, which has {lines} lines: read the file again",
                self.path
            ),
        )
        .with_detail(PATH_FIELD, Json::from(self.path.to_language_string()))
    }

    /// Builds the error of a match that moved.
    fn moved_match_error(&self, span: &MatchSpan) -> Error {
        Error::new(
            ErrorCode::Stale,
            format!(
                "`{}` no longer has `{}` at line {}, column {}: search the file again",
                self.path, span.text, span.line, span.column
            ),
        )
        .with_detail(PATH_FIELD, Json::from(self.path.to_language_string()))
    }
}

/// Byte offsets where the lines of `text` start; `\n`, `\r\n` and `\r` end
/// a line, and a final line ending starts no further line.
fn line_starts(text: &str) -> Vec<usize> {
    if text.is_empty() {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        match byte {
            b'\n' => starts.push(index + 1),
            b'\r' => {
                if bytes.get(index + 1) == Some(&b'\n') {
                    index += 1;
                }
                starts.push(index + 1);
            }
            _ => {}
        }
        index += 1;
    }
    if starts.last() == Some(&text.len()) {
        starts.pop();
    }
    starts
}

/// Positive number in a field of a `line` or `match` record.
fn number(record: &Record, field: &str) -> Result<u64> {
    match record.get(field) {
        Some(Value::Int(value)) if *value >= 1 => {
            u64::try_from(*value).map_err(|_| field_error(record, field, "a number from 1"))
        }
        _ => Err(field_error(record, field, "a number from 1")),
    }
}

/// Builds the error of a field of a wrong type.
fn field_error(record: &Record, field: &str, expected: &str) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "the `{field}` field of a `{}` record must be {expected}: pass records of `read`, `lines` or `search`",
            record.kind.as_str()
        ),
    )
}

#[cfg(test)]
mod tests {
    use nurt_contracts::fs::{Follow, Holder};
    use nurt_contracts::record::ChangeAction;
    use nurt_contracts::stage::{ArgValue, StageImpl};
    use nurt_testkit::ctx::TestContext;
    use nurt_testkit::vfs::Fault;

    use super::super::conflict::testing::{
        abs, assert_logged, assert_untouched, choice_arg, dir, entry, file, paths_arg, run,
        text_arg,
    };
    use super::*;
    use crate::common::etag::etag_text;
    use crate::common::params::ON_MISSING;

    /// Builds the arguments of the remove command for the tests.
    fn args(paths: &[&AbsPath]) -> BoundArgs {
        BoundArgs::new(COMMAND).with(PATH, paths_arg(paths), false)
    }

    /// Returns the entity tag of the file for the tests.
    fn etag_of(test: &TestContext, path: &AbsPath) -> Value {
        Value::Text(etag_text(
            &test.fs().metadata(path, Follow::NoFollow).unwrap().etag(),
        ))
    }

    /// Creates the record of a line for the tests.
    fn line(test: &TestContext, path: &AbsPath, no: i64) -> Record {
        Record::new(RecordKind::Line)
            .with("path", Value::Path(path.to_language_string()))
            .with("no", Value::Int(no))
            .with("etag", etag_of(test, path))
    }

    /// Creates the record of a match for the tests.
    fn found(test: &TestContext, path: &AbsPath, no: i64, column: i64, text: &str) -> Record {
        Record::new(RecordKind::Match)
            .with("path", Value::Path(path.to_language_string()))
            .with("no", Value::Int(no))
            .with("column", Value::Int(column))
            .with("text", Value::Text(text.to_owned()))
            .with("etag", etag_of(test, path))
    }

    /// Covers the case: a plan for a directory that cannot be written fails with permission.
    #[test]
    fn a_plan_for_a_directory_that_cannot_be_written_fails_with_permission() {
        let test = TestContext::new();
        let locked = file(&test, "/locked/a.txt", b"abc");
        let open = file(&test, "/open/b.txt", b"abc");
        test.fs().set_mode(&abs("/locked"), 0o555).unwrap();
        let ctx = test.ctx();
        let error = Remove
            .plan(&args(&[&locked]), StageInput::none(), &ctx)
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::Permission);
        assert_eq!(error.problem.as_deref(), Some("parent_not_writable"));
        assert!(test.fs().exists(&locked));
        Remove
            .plan(&args(&[&open]), StageInput::none(), &ctx)
            .unwrap();
    }

    /// Covers the case: descriptor accepts entries lines and matches.
    #[test]
    fn descriptor_accepts_entries_lines_and_matches() {
        let descriptor = Remove.descriptor();
        assert_eq!(descriptor.command, "remove");
        for kind in [RecordKind::Entry, RecordKind::Line, RecordKind::Match] {
            assert!(descriptor.input.accepts(kind));
        }
        assert!(!descriptor.input.accepts(RecordKind::Item));
    }

    /// The home directory of the host of the tests without the root of the
    /// virtual file system, which differs per system.
    #[cfg(unix)]
    fn host_home(test: &TestContext) -> String {
        let home = test
            .ctx()
            .host()
            .info()
            .home
            .to_string_lossy()
            .replace('\\', "/");
        home.strip_prefix(nurt_testkit::paths::ROOT)
            .unwrap_or(&home)
            .to_owned()
    }

    /// A system directory of the host of the tests.
    const SYSTEM_DIR: &str = if cfg!(windows) { "/Windows" } else { "/etc" };

    // The protected directories of the test are those of Unix; the Windows
    // ones are checked by the tests of `nurt_contracts::protect`.
    #[cfg(unix)]
    #[test]
    fn protected_paths_are_refused_and_nothing_changes() {
        let test = TestContext::new();
        let home = host_home(&test);
        let home_parent = home
            .rsplit_once('/')
            .map_or("/", |(parent, _)| parent)
            .to_owned();
        // `/home` is a home only as a parent of the home directory of the host,
        // as on Linux; on macOS the homes lie in `/Users`.
        let home_root = if home.starts_with("/home/") {
            "home"
        } else {
            "system_path"
        };
        file(&test, "/etc/hosts", b"h");
        file(&test, "/usr/lib/x/y.so", b"s");
        file(&test, &format!("{home}/notes.txt"), b"n");
        for (path, problem) in [
            ("/", "root"),
            ("/etc", "system_path"),
            ("/usr", "system_path"),
            ("/usr/lib", "system_path"),
            ("/var", "system_path"),
            ("/home", home_root),
            ("/root", "home"),
            (home.as_str(), "home"),
            (home_parent.as_str(), "home"),
        ] {
            let target = abs(path);
            let error = run(&Remove, &test, &args(&[&target]), None).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{path}");
            assert_eq!(error.problem.as_deref(), Some(problem), "{path}");
            assert_eq!(error.found.as_deref(), Some(path), "{path}");
            assert!(error.fix.is_empty(), "{path}: no fix");
            assert!(error.next_steps.is_empty(), "{path}: no next step");
        }
        assert!(test.fs().exists(&abs("/etc/hosts")));
        assert!(test.fs().exists(&abs("/usr/lib/x/y.so")));
        assert!(test.fs().exists(&abs(&format!("{home}/notes.txt"))));
        assert_untouched(&test);
    }

    /// Covers the case: a link to a protected path is refused like the path itself.
    #[test]
    fn a_link_to_a_protected_path_is_refused_like_the_path_itself() {
        let test = TestContext::new();
        // A file one level down: on Windows the direct children of
        // `C:/Windows` are protected themselves.
        let hosts = format!("{SYSTEM_DIR}/sub/hosts");
        file(&test, &hosts, b"h");
        file(&test, "/data/a.txt", b"a");
        for (link, to, problem) in [
            ("/data/to-etc", SYSTEM_DIR, "system_path"),
            ("/data/to-root", "/", "root"),
        ] {
            test.fs().symlink(abs(to).as_path(), &abs(link)).unwrap();
            let error = run(&Remove, &test, &args(&[&abs(link)]), None).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{link}");
            assert_eq!(error.problem.as_deref(), Some(problem), "{link}");
        }
        assert!(test.fs().exists(&abs(&hosts)));
        let through = abs("/data/to-etc/sub/hosts");
        run(&Remove, &test, &args(&[&through]), None).unwrap();
        assert!(!test.fs().exists(&abs(&hosts)));
    }

    /// Covers the case: one protected path stops the whole call.
    #[test]
    fn one_protected_path_stops_the_whole_call() {
        let test = TestContext::new();
        let single = file(&test, "/data/a.txt", b"abc");
        let error = run(&Remove, &test, &args(&[&single, &abs(SYSTEM_DIR)]), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert!(test.fs().exists(&single));
        assert_untouched(&test);
    }

    /// Checks that a file inside a system directory follows the ordinary rules.
    #[test]
    fn a_file_inside_a_system_directory_follows_the_ordinary_rules() {
        let test = TestContext::new();
        let hosts = file(&test, "/etc/hosts", b"h");
        run(&Remove, &test, &args(&[&hosts]), None).unwrap();
        assert!(!test.fs().exists(&hosts));
        assert_logged(&test);
    }

    /// Checks that the tested code removes files and directories each as one target.
    #[test]
    fn removes_files_and_directories_each_as_one_target() {
        let test = TestContext::new();
        let single = file(&test, "/data/a.txt", b"abc");
        file(&test, "/data/tree/x.txt", b"12345");
        file(&test, "/data/tree/sub/y.txt", b"1");
        let tree = abs("/data/tree");
        let run = run(&Remove, &test, &args(&[&single, &tree]), None).unwrap();
        assert!(!test.fs().exists(&single));
        assert!(!test.fs().exists(&tree));
        assert_eq!(run.changes.len(), 2);
        assert!(
            run.changes
                .iter()
                .all(|change| change.action == ChangeAction::Delete)
        );
        let tree_change = run
            .planned
            .iter()
            .find(|change| change.path.as_str() == tree.to_language_string())
            .unwrap();
        assert_eq!(
            tree_change.flags,
            Some(vec![
                TREE_FLAG.to_owned(),
                "directory".to_owned(),
                "files_inside=2".to_owned(),
                "directories_inside=1".to_owned(),
            ])
        );
        assert_eq!(run.summary("files"), Some(3));
        assert_eq!(run.summary("directories"), Some(2));
        assert_eq!(run.summary("bytes"), Some(9));
        assert_logged(&test);
    }

    /// Covers the case: dl 15 a path inside another is removed once.
    #[test]
    fn dl_15_a_path_inside_another_is_removed_once() {
        let test = TestContext::new();
        let inner = file(&test, "/data/tree/x.txt", b"x");
        let tree = abs("/data/tree");
        let run = run(&Remove, &test, &args(&[&inner, &tree, &tree]), None).unwrap();
        assert_eq!(run.changes.len(), 1);
        assert_eq!(run.changes[0].path.as_str(), tree.to_language_string());
    }

    /// Covers the case: dl 16 a link is removed and its target stays.
    #[test]
    fn dl_16_a_link_is_removed_and_its_target_stays() {
        let test = TestContext::new();
        let target = file(&test, "/data/target.txt", b"t");
        test.fs().symlink("target.txt", &abs("/data/link")).unwrap();
        let run = run(&Remove, &test, &args(&[&abs("/data/link")]), None).unwrap();
        assert!(!test.fs().exists(&abs("/data/link")));
        assert!(test.fs().exists(&target));
        assert_eq!(run.summary("links"), Some(1));
    }

    /// Covers the case: dl 03 and dl 23 missing paths follow on missing.
    #[test]
    fn dl_03_and_dl_23_missing_paths_follow_on_missing() {
        let test = TestContext::new();
        let present = file(&test, "/data/a.txt", b"a");
        let missing = abs("/data/none");
        let mixed = run(&Remove, &test, &args(&[&missing, &present]), None).unwrap();
        assert_eq!(mixed.summary("missing"), Some(1));
        assert!(!test.fs().exists(&present));

        let test = TestContext::new();
        let call = args(&[&missing]).with(ON_MISSING, choice_arg("error"), false);
        let error = run(&Remove, &test, &call, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
        assert!(error.message.contains("on_missing: skip"));

        let skipped = run(&Remove, &test, &args(&[&missing]), None).unwrap();
        assert_eq!(skipped.codes(), [Notable::NothingMatched]);
        let info = entry(&missing).with("exists", Value::Bool(false));
        let from_info = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(vec![info])).unwrap();
        assert_eq!(from_info.summary("missing"), Some(1));
    }

    /// Covers the case: d 4 relative or missing paths fail before any change.
    #[test]
    fn d_4_relative_or_missing_paths_fail_before_any_change() {
        let test = TestContext::new();
        file(&test, "/data/a.txt", b"a");
        let relative = BoundArgs::new(COMMAND).with(PATH, text_arg("data/a.txt"), false);
        let error = run(&Remove, &test, &relative, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::PathRelative);
        let absent = BoundArgs::new(COMMAND).with(PATH, ArgValue::Absent, false);
        let error = run(&Remove, &test, &absent, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::MissingParam);
        assert_untouched(&test);
    }

    /// Checks that the tested code removes lines and keeps line endings.
    #[test]
    fn removes_lines_and_keeps_line_endings() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"one\r\ntwo\r\nthree\r\n");
        let records = vec![line(&test, &path, 1), line(&test, &path, 3)];
        let run = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap();
        assert_eq!(test.fs().read_file(&path).unwrap(), b"two\r\n");
        assert_eq!(run.changes[0].removed, Some(2));
        assert_eq!(run.changes[0].action, ChangeAction::Modify);
        assert_eq!(run.summary("lines"), Some(2));
        assert_logged(&test);
    }

    /// Covers the case: removing the last open line drops the line ending before it.
    #[test]
    fn removing_the_last_open_line_drops_the_line_ending_before_it() {
        let edit = TextEdit {
            path: abs("/a"),
            etag: None,
            lines: BTreeSet::from([3]),
            matches: Vec::new(),
        };
        assert_eq!(edit.apply("a\nb\nc").unwrap().0, "a\nb");
        assert_eq!(edit.apply("a\nb\nc\n").unwrap().0, "a\nb\n");
        assert_eq!(edit.apply("a\n").unwrap_err().code(), ErrorCode::Stale);
        assert_eq!(line_starts("a\r\nb\rc\n"), [0, 3, 5]);
        assert!(line_starts("").is_empty());
    }

    /// Covers the case: removing the last open line keeps the blank lines before it.
    #[test]
    fn removing_the_last_open_line_keeps_the_blank_lines_before_it() {
        let edit = TextEdit {
            path: abs("/a"),
            etag: None,
            lines: BTreeSet::from([3]),
            matches: Vec::new(),
        };
        assert_eq!(edit.apply("a\n\nc").unwrap().0, "a\n");
        assert_eq!(edit.apply("a\r\n\r\nc").unwrap().0, "a\r\n");
    }

    /// Covers the case: line numbers below one are rejected.
    #[test]
    fn line_numbers_below_one_are_rejected() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"one\n");
        for no in [0, -1] {
            let records = vec![line(&test, &path, no)];
            let error = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap_err();
            assert_eq!(error.code(), ErrorCode::Type);
        }
        assert_untouched(&test);
    }

    /// Covers the case: a removed directory reports the bytes of its content as planned.
    #[test]
    fn a_removed_directory_reports_the_bytes_of_its_content_as_planned() {
        let test = TestContext::new();
        file(&test, "/data/tree/x.txt", b"1");
        let tree = abs("/data/tree");
        let run = run(&Remove, &test, &args(&[&tree]), None).unwrap();
        assert_eq!(run.planned[0].size_before, Some(Size::from_bytes(1)));
        assert_eq!(run.changes[0].size_before, run.planned[0].size_before);
    }

    /// Covers the case: an empty directory is removed with zero bytes.
    #[test]
    fn an_empty_directory_is_removed_with_zero_bytes() {
        let test = TestContext::new();
        let empty = dir(&test, "/data/empty");
        let run = run(&Remove, &test, &args(&[&empty]), None).unwrap();
        assert!(!test.fs().exists(&empty));
        assert_eq!(run.summary("directories"), Some(1));
        assert_eq!(run.summary("bytes"), Some(0));
        assert_eq!(
            run.planned[0].flags,
            Some(vec![
                "directory".to_owned(),
                "files_inside=0".to_owned(),
                "directories_inside=0".to_owned(),
            ])
        );
        assert_eq!(run.changes[0].size_before, Some(Size::from_bytes(0)));
    }

    /// Covers the case: match records need a text.
    #[test]
    fn match_records_need_a_text() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"foo\n");
        let record = Record::new(RecordKind::Match)
            .with("path", Value::Path(path.to_language_string()))
            .with("no", Value::Int(1))
            .with("column", Value::Int(1))
            .with("etag", etag_of(&test, &path));
        let error = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(vec![record])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Type);
        assert_untouched(&test);
    }

    /// Covers the case: a match that is no longer at its column is stale.
    #[test]
    fn a_match_that_is_no_longer_at_its_column_is_stale() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"foo bar\n");
        let records = vec![found(&test, &path, 1, 2, "foo")];
        let error = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Stale);
        assert_eq!(test.fs().read_file(&path).unwrap(), b"foo bar\n");
        assert_untouched(&test);
    }

    /// Covers the case: a column past the end of its line does not reach the next line.
    #[test]
    fn a_column_past_the_end_of_its_line_does_not_reach_the_next_line() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"ab\nfoo\n");
        let records = vec![found(&test, &path, 1, 4, "foo")];
        let error = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Stale);
        assert_eq!(test.fs().read_file(&path).unwrap(), b"ab\nfoo\n");
        assert_untouched(&test);
    }

    /// Covers the case: a match that starts at a line ending is removed.
    #[test]
    fn a_match_that_starts_at_a_line_ending_is_removed() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"ab\nfoo\n");
        let records = vec![found(&test, &path, 1, 3, "\nfoo")];
        run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap();
        assert_eq!(test.fs().read_file(&path).unwrap(), b"ab\n");
    }

    /// Covers the case: removes matches by line and column.
    #[test]
    fn removes_matches_by_line_and_column() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", "caf\u{e9} foo bar foo\n".as_bytes());
        let records = vec![
            found(&test, &path, 1, 6, "foo"),
            found(&test, &path, 1, 14, "foo"),
        ];
        let run = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap();
        assert_eq!(
            test.fs().read_file(&path).unwrap(),
            "caf\u{e9}  bar \n".as_bytes()
        );
        assert_eq!(run.changes[0].replacements, Some(2));
        assert_eq!(run.summary("matches"), Some(2));
    }

    /// The change of removed matched text carries the difference of the file.
    #[test]
    fn removed_matches_carry_the_difference_of_the_file() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"ok\nERROR x slow\nnext\n");
        let records = vec![found(&test, &path, 2, 1, "ERROR x")];
        let run = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap();
        let hunks = run.changes[0].diff.as_ref().expect("the change has a diff");
        assert_eq!(hunks.len(), 1);
        assert!(hunks[0].lines.contains(&"-ERROR x slow".to_owned()));
        assert!(hunks[0].lines.contains(&"+ slow".to_owned()));
    }

    /// The change of removed lines carries the difference of the file.
    #[test]
    fn removed_lines_carry_the_difference_of_the_file() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"one\ntwo\nthree\n");
        let records = vec![line(&test, &path, 2)];
        let run = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap();
        let hunks = run.changes[0].diff.as_ref().expect("the change has a diff");
        assert_eq!(hunks.len(), 1);
        assert!(hunks[0].lines.contains(&"-two".to_owned()));
        assert_eq!(run.changes[0].removed, Some(1));
    }

    /// Covers the case: line records of a changed file are stale.
    #[test]
    fn line_records_of_a_changed_file_are_stale() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"one\ntwo\n");
        let record = line(&test, &path, 1);
        test.fs().write_file(&path, b"zero\none\ntwo\n").unwrap();
        let error = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(vec![record])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Stale);
        assert_eq!(test.fs().read_file(&path).unwrap(), b"zero\none\ntwo\n");
        assert_untouched(&test);
    }

    /// Covers the case: a file cannot be removed and edited at once.
    #[test]
    fn a_file_cannot_be_removed_and_edited_at_once() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"one\n");
        let records = vec![entry(&path), line(&test, &path, 1)];
        let error = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }

    /// Checks that a record of a path that is not valid unicode removes that entry.
    #[cfg(unix)]
    #[test]
    fn a_record_of_a_path_that_is_not_valid_unicode_removes_that_entry() {
        let test = TestContext::new();
        let path = AbsPath::from_raw_bytes(b"/data/bad\xffname.txt").unwrap();
        dir(&test, "/data");
        test.fs().write_file(&path, b"abc").unwrap();
        let record = entry(&path).with(
            "raw_path",
            Value::Bytes(path.raw_bytes().expect("the name is not valid Unicode")),
        );
        let run = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(vec![record])).unwrap();
        assert!(!test.fs().exists(&path));
        assert_eq!(run.changes.len(), 1);
        assert_eq!(run.changes[0].path.as_str(), "/data/bad\u{fffd}name.txt");
        assert_eq!(run.changes[0].raw_path, path.raw_bytes());
        assert_logged(&test);
    }

    /// Covers the case: the display form of a path that is not valid unicode names no entry.
    #[cfg(unix)]
    #[test]
    fn the_display_form_of_a_path_that_is_not_valid_unicode_names_no_entry() {
        let test = TestContext::new();
        let path = AbsPath::from_raw_bytes(b"/data/bad\xffname.txt").unwrap();
        dir(&test, "/data");
        test.fs().write_file(&path, b"abc").unwrap();
        let record = entry(&path);
        let run = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(vec![record])).unwrap();
        assert!(run.changes.is_empty());
        assert_eq!(run.codes(), [Notable::NothingMatched]);
        assert!(test.fs().exists(&path));
    }

    /// Covers the case: a path written by a stage wins over the raw path of the record.
    #[cfg(unix)]
    #[test]
    fn a_path_written_by_a_stage_wins_over_the_raw_path_of_the_record() {
        let test = TestContext::new();
        let bad = AbsPath::from_raw_bytes(b"/data/bad\xffname.txt").unwrap();
        dir(&test, "/data");
        test.fs().write_file(&bad, b"abc").unwrap();
        let other = file(&test, "/data/other.txt", b"o");
        let record = entry(&other).with(
            "raw_path",
            Value::Bytes(bad.raw_bytes().expect("the name is not valid Unicode")),
        );
        run(&Remove, &test, &BoundArgs::new(COMMAND), Some(vec![record])).unwrap();
        assert!(!test.fs().exists(&other));
        assert!(test.fs().exists(&bad));
    }

    /// Covers the case: check references reports names left in other files.
    #[test]
    fn check_references_reports_names_left_in_other_files() {
        let test = TestContext::new();
        let target = file(&test, "/p/helpers.rs", b"pub fn help() {}\n");
        file(&test, "/p/main.rs", b"mod helpers;\n");
        let call =
            args(&[&target]).with(CHECK_REFERENCES, ArgValue::Value(Value::Bool(true)), false);
        let run = run(&Remove, &test, &call, None).unwrap();
        assert_eq!(run.codes(), [Notable::ReferencesLeft]);
        assert_eq!(run.notable[0].count, Some(1));
    }

    /// Covers the case: check references finds the importers above the directory of a module.
    #[test]
    fn check_references_finds_the_importers_above_the_directory_of_a_module() {
        let test = TestContext::new();
        file(&test, "/p/pyproject.toml", b"[project]\n");
        let target = file(&test, "/p/pkg/mathx.py", b"def mul(a, b): return a * b\n");
        file(
            &test,
            "/p/app.py",
            b"from pkg.mathx import mul\nfrom pkg import mathx\n",
        );
        let call =
            args(&[&target]).with(CHECK_REFERENCES, ArgValue::Value(Value::Bool(true)), false);
        let run = run(&Remove, &test, &call, None).unwrap();
        assert_eq!(run.codes(), [Notable::ReferencesLeft]);
        assert_eq!(run.notable[0].count, Some(2));
    }

    /// Covers the case: a file held open fails with the holders.
    #[test]
    fn a_file_held_open_fails_with_the_holders() {
        let test = TestContext::new();
        let path = file(&test, "/data/a.txt", b"a");
        let holders = vec![Holder {
            pid: 9,
            name: "office".to_owned(),
        }];
        test.fs().set_holders(&path, holders.clone());
        test.fs()
            .inject(Fault::in_use(&path, "remove_file", holders));
        let error = run(&Remove, &test, &args(&[&path]), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InUse);
        assert!(error.details.contains_key("holders"));
        assert!(test.fs().exists(&path));
    }

    /// Checks that the tested code removes ten thousand entries with one target each.
    #[test]
    fn removes_ten_thousand_entries_with_one_target_each() {
        let test = TestContext::new();
        let total = 10_000;
        dir(&test, "/many");
        let mut records = Vec::with_capacity(total);
        for index in 0..total {
            let path = abs(&format!("/many/f{index}"));
            test.fs().write_file(&path, b"x").unwrap();
            records.push(entry(&path));
        }
        let run = run(&Remove, &test, &BoundArgs::new(COMMAND), Some(records)).unwrap();
        assert_eq!(run.changes.len(), total);
        assert_eq!(run.summary("removed"), Some(i64::try_from(total).unwrap()));
        assert!(!test.fs().exists(&abs("/many/f9999")));
        assert_logged(&test);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
