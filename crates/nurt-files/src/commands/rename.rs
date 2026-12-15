// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::rename
// Responsibility:   `rename`: renames entries within their directory.
// Dependencies:     nurt_contracts, nurt_testkit, nurt_text, serde_json
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `rename`: renames entries within their directory.
//!
//! The new name is given by `to`, or derived from the old name by replacing
//! the matches of `pattern` with `with`; a regular expression pattern takes
//! a replacement template with `$1`, `${name}` and `$$`. Only the last
//! component changes; `move` changes the directory. Renames whose new name
//! is the old name of another renamed entry run after that entry is renamed;
//! renames that form a cycle are rejected.
//!
//! In the source form a derived name (`pattern` and `with`) applied to a
//! directory `path` renames the files the directory holds, found as `replace`
//! finds them: `glob`, `file_type`, `hidden` and `gitignore` select them;
//! without `hidden` the walk skips hidden entries and the directories of
//! version control, such as `.git`. A
//! directory named with `to` is renamed itself. A call that renames no entry
//! because there is no target, or no name holds the pattern, fails with
//! `E_NO_MATCH` unless `on_missing` is `skip`.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::ops::ControlFlow;
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FileKind, FileMeta, Follow};
use nurt_contracts::log::{Expect, FileOp, MutationTx};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::services::ExcludePreset;
use nurt_contracts::stage::{
    ArgValue, BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds,
    StageDescriptor, StageImpl, StageInput,
};
use nurt_contracts::value::{Record, RecordKind, Regex, Value};
use nurt_text::search::{Pattern, SearchOptions, Searcher};
use nurt_text::template::{CaptureSource, Groups, Template};
use serde_json::Value as Json;

use super::replace::has_file_type;

use super::conflict::{
    CHECK_REFERENCES, CHECKPOINT_INTERVAL, Occupant, OnConflict, Placer, Source, Step, TO, child,
    directory_exists_error, effect_output, exists_error, flag, fold, is_case_variant,
    kind_mismatch_error, missing_state, on_conflict_param, references_left_after_rename, run_steps,
    same_entry_error, sources, type_error,
};
use crate::common::params::{self, OnMissing};
use crate::common::path::PATH_FIELD;
use crate::common::protect;
use crate::walk::{KindFilter, WalkItem, WalkOptions, Walker};

const COMMAND: &str = "rename";
const PATH: &str = "path";
const PATTERN: &str = "pattern";
const WITH: &str = "with";
const GLOB: &str = "glob";
const FILE_TYPE: &str = "file_type";
const HIDDEN: &str = "hidden";
const ON_MISSING: &str = "on_missing";

/// Default of `glob`: every file.
const DEFAULT_GLOB: &str = "**";

/// Stage of `rename`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Rename;

/// Stages of this module.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Rename)]
}

impl StageImpl for Rename {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![RecordKind::Entry]),
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// How the new name is computed.
enum Rule {
    /// `to`, evaluated per input record.
    To,
    /// Every occurrence of a text replaced by a text.
    Literal { pattern: String, with: String },
    /// Every match of a regular expression replaced by a template.
    Regex {
        searcher: Box<Searcher>,
        template: Template,
    },
}

impl Rule {
    /// Reads the new name from the arguments.
    fn read(args: &BoundArgs) -> Result<Self> {
        let to = matches!(
            args.get(TO),
            Some(ArgValue::Expr(_)) | Some(ArgValue::Value(Value::Text(_) | Value::Path(_)))
        );
        let with = args.text(WITH)?;
        let pattern = args
            .value(PATTERN)
            .filter(|value| !matches!(value, Value::Null));
        match (to, with, pattern) {
            (true, Some(_), _) => Err(Error::new(
                ErrorCode::ParamConflict,
                "`rename` takes either `to` or `with`, not both",
            )),
            (true, None, Some(_)) => Err(Error::new(
                ErrorCode::ParamConflict,
                "`pattern` goes with `with`: give `pattern` and `with`, or only `to`",
            )),
            (true, None, None) => Ok(Self::To),
            (false, Some(_), Some(Value::Text(pattern))) if pattern.is_empty() => Err(Error::new(
                ErrorCode::InvalidValue,
                "`pattern` cannot be empty: give the part of the name to replace",
            )),
            (false, Some(with), Some(Value::Text(pattern))) => Ok(Self::Literal {
                pattern: pattern.clone(),
                with: with.to_owned(),
            }),
            (false, Some(with), Some(Value::Regex(regex))) => Self::regex(regex, with),
            (false, Some(_), Some(_)) => Err(type_error(COMMAND, PATTERN, "a text or a regex")),
            (false, Some(_), None) => Err(Error::new(
                ErrorCode::MissingParam,
                "`with` needs `pattern`: give the part of the name to replace",
            )),
            (false, None, _) => Err(Error::new(
                ErrorCode::MissingParam,
                "`rename` needs the new name: give `to`, or `pattern` and `with`",
            )),
        }
    }

    /// Creates the renaming by the regular expression and the replacement.
    fn regex(regex: &Regex, with: &str) -> Result<Self> {
        let pattern = Pattern::regex_with_flags(regex.pattern.clone(), regex.flags);
        let searcher = Searcher::new(&[pattern], SearchOptions::new())
            .map_err(|error| Error::new(error.code(), format!("`pattern`: {error}")))?;
        let names = capture_names(&regex.pattern, regex.flags.extended);
        let groups =
            Groups::from_names(std::iter::once(None).chain(names.iter().map(Option::as_deref)));
        let template = Template::parse(with, &groups)
            .map_err(|error| Error::new(error.code(), format!("`with`: {error}")))?;
        Ok(Self::Regex {
            searcher: Box::new(searcher),
            template,
        })
    }

    /// Returns the new name of the entry.
    fn new_name(
        &self,
        name: &str,
        args: &BoundArgs,
        record: Option<&Record>,
        ctx: &ExecCtx,
    ) -> Result<String> {
        match self {
            Self::To => match args.eval(TO, record, ctx)? {
                Some(Value::Text(text) | Value::Path(text)) => Ok(text),
                _ => Err(type_error(COMMAND, TO, "a name")),
            },
            Self::Literal { pattern, with } => Ok(name.replace(pattern.as_str(), with)),
            Self::Regex { searcher, template } => Ok(replace_matches(searcher, template, name)),
        }
    }
}

/// `name` with every match of the searcher replaced by the expansion of the
/// template.
fn replace_matches(searcher: &Searcher, template: &Template, name: &str) -> String {
    let mut pieces: Vec<(usize, usize, String)> = Vec::new();
    searcher.search_slice(name.as_bytes(), |hit| {
        for found in hit.matches() {
            let start = usize::try_from(found.start).unwrap_or(usize::MAX);
            let end = usize::try_from(found.end).unwrap_or(usize::MAX);
            let mut expansion = String::new();
            if let Some(captures) = searcher.captures(hit, found) {
                template.expand_into(&GroupText(&captures), &mut expansion);
            }
            pieces.push((start, end, expansion));
        }
        ControlFlow::Continue(())
    });
    let mut result = String::with_capacity(name.len());
    let mut position = 0;
    for (start, end, expansion) in pieces {
        let (Some(before), true) = (name.get(position..start), end <= name.len()) else {
            continue;
        };
        result.push_str(before);
        result.push_str(&expansion);
        position = end;
    }
    result.push_str(name.get(position..).unwrap_or_default());
    result
}

/// Capture groups of the search engine as a template source.
struct GroupText<'a, 'b>(&'b nurt_text::search::Captures<'a>);

impl CaptureSource for GroupText<'_, '_> {
    /// Returns the text of the capture group at the index.
    fn group(&self, index: usize) -> Option<&str> {
        self.0
            .get(index)
            .and_then(|group| std::str::from_utf8(group.bytes).ok())
    }
}

/// Names of the capture groups of a regular expression, in group order;
/// `None` for an unnamed group. Escapes, character classes, non-capturing
/// groups and, in extended mode, comments are skipped.
fn capture_names(source: &str, extended: bool) -> Vec<Option<String>> {
    let mut names = Vec::new();
    let mut characters = source.char_indices().peekable();
    let mut class_depth = 0_usize;
    while let Some((index, character)) = characters.next() {
        match character {
            '\\' => {
                characters.next();
            }
            '[' => {
                class_depth += 1;
                // A `]` right after `[` or `[^` is a member of the class, not
                // its end.
                let _negation = characters.next_if(|(_, next)| *next == '^');
                let _member = characters.next_if(|(_, next)| *next == ']');
            }
            ']' if class_depth > 0 => class_depth -= 1,
            '#' if extended && class_depth == 0 => {
                for (_, skipped) in characters.by_ref() {
                    if skipped == '\n' {
                        break;
                    }
                }
            }
            '(' if class_depth == 0 => {
                let rest = &source[index + 1..];
                if !rest.starts_with('?') {
                    names.push(None);
                } else if let Some(name) = group_name(rest) {
                    names.push(Some(name));
                }
            }
            _ => {}
        }
    }
    names
}

/// Name of a named group that starts with `rest`, the text after `(`.
fn group_name(rest: &str) -> Option<String> {
    let (body, close) = if let Some(body) = rest.strip_prefix("?P<") {
        (body, '>')
    } else if let Some(body) = rest.strip_prefix("?<") {
        if body.starts_with(['=', '!']) {
            return None;
        }
        (body, '>')
    } else {
        (rest.strip_prefix("?'")?, '\'')
    };
    body.split_once(close).map(|(name, _)| name.to_owned())
}

/// Checks that a new name names an entry of the same directory.
fn check_name(name: &str) -> Result<()> {
    let separator = name.contains(['/', '\\', '\0']);
    if name.is_empty() || name == "." || name == ".." || separator {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`{name}` is not a name: `rename` changes only the last component; use `move` to change the directory"),
        )
        .with_found(name));
    }
    Ok(())
}

/// Counters of the `effect` record.
#[derive(Debug, Clone, Copy, Default)]
struct Summary {
    renamed: u64,
    overwritten: u64,
    skipped: u64,
    unchanged: u64,
}

impl Summary {
    fn pairs(self) -> [(&'static str, u64); 4] {
        [
            ("renamed", self.renamed),
            ("overwritten", self.overwritten),
            ("skipped", self.skipped),
            ("unchanged", self.unchanged),
        ]
    }
}

/// Private state of the plan.
#[derive(Debug)]
struct RenameState {
    steps: Vec<Step>,
    summary: Summary,
}

/// One planned rename.
struct Item {
    source: AbsPath,
    meta: FileMeta,
    target: AbsPath,
    decision: Decision,
}

/// What happens to the destination of one rename.
#[derive(Debug, Clone)]
enum Decision {
    /// Rename; `true` replaces an existing entry.
    Ready(bool),
    /// The destination is the old name of another renamed entry, which is
    /// renamed first; when that entry stays, the occupant decides.
    After(usize, FileMeta),
    /// The destination is occupied; `on_conflict` decides.
    Occupied(FileMeta),
    /// Kept by `on_conflict: skip`.
    Skipped,
}

impl EffectStage for Rename {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let fs = ctx.require_fs()?;
        let rule = Rule::read(args)?;
        let on_conflict = on_conflict_param(args, OnConflict::Error)?;
        let check_references = flag(args, CHECK_REFERENCES, false)?;
        let on_missing = on_missing(args)?;
        let source_form = input.is_none();
        let mut sources = sources(args, input, ctx, PATH)?;
        if source_form && !matches!(rule, Rule::To) {
            sources = walk_directories(sources, args, ctx)?;
        }
        if sources.is_empty() && on_missing == OnMissing::Error {
            return Err(no_targets_error(0));
        }
        let targets = sources.len();
        let whole = whole_name(&rule, &sources);
        let mut kept = Vec::new();
        let mut matched = 0_usize;
        let mut planner = Planner {
            on_conflict,
            placer: Placer::new(fs),
            items: Vec::new(),
            summary: Summary::default(),
        };
        for (index, source) in sources.iter().enumerate() {
            if index % CHECKPOINT_INTERVAL == 0 {
                ctx.checkpoint()?;
            }
            protect::check(ctx, &source.path)?;
            let meta = source.require(fs)?;
            let name = source
                .path
                .file_name()
                .and_then(OsStr::to_str)
                .ok_or_else(|| unnamed_error(&source.path))?;
            if let Some(pattern) = whole
                && name != pattern
            {
                planner.summary.unchanged += 1;
                if name.contains(pattern) {
                    kept.push(name.to_owned());
                }
                continue;
            }
            let new = rule.new_name(name, args, source.record.as_ref(), ctx)?;
            if new == name {
                planner.summary.unchanged += 1;
                continue;
            }
            matched += 1;
            check_name(&new)?;
            planner.add(source, meta, &new)?;
        }
        if matched == 0 && !matches!(rule, Rule::To) && on_missing == OnMissing::Error {
            return Err(no_targets_error(targets));
        }
        planner.decide()?;
        let order = planner.order()?;
        let mut notable = Vec::new();
        if let Some(pattern) = whole
            && !kept.is_empty()
        {
            notable.push(kept_names(pattern, &kept));
        }
        if check_references {
            let old: Vec<AbsPath> = order
                .iter()
                .filter_map(|index| planner.items.get(*index).map(|item| item.source.clone()))
                .collect();
            notable.extend(references_left_after_rename(ctx, &old)?);
        }
        Ok(planner.finish(&order, notable))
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
            .take_state::<RenameState>()
            .ok_or_else(|| missing_state(COMMAND))?;
        let changes = run_steps(tx, state.steps, fs)?;
        let output = effect_output(COMMAND, tx, &changes, &plan.notable, &state.summary.pairs());
        let mut outcome = EffectOutcome::new(output);
        outcome.changes = changes;
        Ok(outcome)
    }
}

/// `on_missing`; `error` without a value, so that a call that renames
/// nothing is not a silent success.
fn on_missing(args: &BoundArgs) -> Result<OnMissing> {
    match args.value(ON_MISSING) {
        None | Some(Value::Null) => Ok(OnMissing::Error),
        Some(_) => params::on_missing_param(args),
    }
}

/// Error of a call that matched no target: `targets` entries were considered,
/// none of them has a name the pattern changes.
fn no_targets_error(targets: usize) -> Error {
    let message = if targets == 0 {
        format!(
            "`{COMMAND}` matched 0 targets: the input is empty or `{PATH}` holds no file that matches `{GLOB}` and `{FILE_TYPE}`"
        )
    } else {
        format!(
            "`{COMMAND}` matched 0 targets: the pattern does not occur in the name of any of the {targets} entries; give a part of an existing name, or `{ON_MISSING}: skip`"
        )
    };
    Error::new(ErrorCode::NoMatch, message).with_actual(Json::from(0))
}

/// The sources of the source form with every directory replaced by the files
/// it holds that match `glob`, `file_type` and the walk filters, each file
/// once.
fn walk_directories(sources: Vec<Source>, args: &BoundArgs, ctx: &ExecCtx) -> Result<Vec<Source>> {
    let fs = ctx.require_fs()?;
    let mut globs = text_list(args, GLOB)?;
    if globs.is_empty() {
        globs.push(DEFAULT_GLOB.to_owned());
    }
    let file_types = text_list(args, FILE_TYPE)?;
    let filters = directory_filters(args)?;
    let mut seen = HashSet::new();
    let mut expanded = Vec::with_capacity(sources.len());
    for source in sources {
        ctx.checkpoint()?;
        let is_directory = fs
            .metadata(&source.path, Follow::NoFollow)
            .is_ok_and(|meta| meta.kind == FileKind::Directory);
        if !is_directory {
            if seen.insert(source.path.clone()) {
                expanded.push(source);
            }
            continue;
        }
        let mut options = WalkOptions {
            globs: globs.clone(),
            kind: KindFilter::File,
            ..WalkOptions::default()
        };
        filters.apply(&mut options);
        let mut found = Vec::new();
        Walker::new(options)?.run(
            fs,
            std::slice::from_ref(&source.path),
            &|| ctx.checkpoint(),
            |item| {
                if let WalkItem::Entry(entry) = item {
                    found.push(entry.path);
                }
                ControlFlow::Continue(())
            },
        )?;
        for path in found {
            if has_file_type(&path, &file_types) && seen.insert(path.clone()) {
                expanded.push(Source::from_path(path));
            }
        }
    }
    Ok(expanded)
}

/// The walk filters of the source form. Without a `hidden` given by the
/// program the walk skips hidden entries and the directories of version
/// control, so that a pattern never renames the objects of a repository;
/// `hidden: true` walks everything.
fn directory_filters(args: &BoundArgs) -> Result<params::WalkFilters> {
    let mut filters = params::walk_filters(args)?;
    if !args.is_given(HIDDEN) {
        filters.hidden = false;
        filters.exclude_presets.push(ExcludePreset::Vcs);
    }
    Ok(filters)
}

/// Returns the list of texts given in the argument.
fn text_list(args: &BoundArgs, name: &str) -> Result<Vec<String>> {
    let item = |value: &Value| match value {
        Value::Glob(text) | Value::Text(text) | Value::Enum(text) => Ok(text.clone()),
        _ => Err(type_error(COMMAND, name, "a text or a list of texts")),
    };
    match args.value(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::List(items)) => items.iter().map(item).collect(),
        Some(value) => item(value).map(|text| vec![text]),
    }
}

/// The text pattern when it is the whole name of one of the sources: then only
/// the entries of that name are renamed, so that `rename "calc.py" "kalk.py"`
/// leaves `test_calc.py` as it is. A pattern that is no whole name replaces
/// every occurrence in every name.
fn whole_name<'r>(rule: &'r Rule, sources: &[Source]) -> Option<&'r str> {
    let Rule::Literal { pattern, .. } = rule else {
        return None;
    };
    sources
        .iter()
        .any(|source| source.path.file_name().and_then(OsStr::to_str) == Some(pattern.as_str()))
        .then_some(pattern.as_str())
}

/// The note on the names that hold the whole-name pattern and were kept.
fn kept_names(pattern: &str, kept: &[String]) -> NotableEntry {
    let shown: Vec<&str> = kept.iter().take(KEPT_SAMPLE).map(String::as_str).collect();
    NotableEntry {
        count: Some(u64::try_from(kept.len()).unwrap_or(u64::MAX)),
        detail: Some(format!(
            "`{pattern}` is a whole name, so only entries of that name were renamed; names that only hold it were kept: {}; rename them with a regex pattern",
            shown.join(", ")
        )),
        ..NotableEntry::new(Notable::Unchanged)
    }
}

/// Most kept names that the note lists.
const KEPT_SAMPLE: usize = 10;

/// Builds the error of a path that has no name.
fn unnamed_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{path}` has no name that is valid Unicode: rename it with `move` and an explicit destination"),
    )
    .with_detail(PATH_FIELD, Json::from(path.to_language_string()))
}

struct Planner<'a> {
    on_conflict: OnConflict,
    placer: Placer<'a>,
    items: Vec<Item>,
    summary: Summary,
}

impl Planner<'_> {
    /// Adds the entry that is renamed to the plan.
    fn add(&mut self, source: &Source, meta: FileMeta, new: &str) -> Result<()> {
        let parent = source
            .path
            .parent()
            .ok_or_else(|| unnamed_error(&source.path))?;
        let target = child(&parent, OsStr::new(new))?;
        self.placer.claim(&target, &source.path)?;
        let occupant = self.placer.occupant(&meta, &target)?;
        let decision = match occupant {
            Occupant::Free => Decision::Ready(false),
            Occupant::Same(_) if is_case_variant(&source.path, &target) => Decision::Ready(false),
            Occupant::Same(existing)
            | Occupant::Directory(existing)
            | Occupant::Other(existing) => Decision::Occupied(existing),
        };
        self.items.push(Item {
            source: source.path.clone(),
            meta,
            target,
            decision,
        });
        Ok(())
    }

    /// Links renames whose destination is the old name of another renamed
    /// entry, and decides the remaining occupied destinations.
    fn decide(&mut self) -> Result<()> {
        let mut sources: HashMap<String, usize> = HashMap::new();
        for (index, item) in self.items.iter().enumerate() {
            let sensitive = self.placer.case_sensitive(&item.source)?;
            sources.insert(fold(&item.source, sensitive), index);
        }
        for index in 0..self.items.len() {
            let Some(Decision::Occupied(existing)) =
                self.items.get(index).map(|item| item.decision.clone())
            else {
                continue;
            };
            let target = self.item(index)?.target.clone();
            let sensitive = self.placer.case_sensitive(&target)?;
            let key = fold(&target, sensitive);
            let decision = match sources.get(&key) {
                Some(&other) if other != index => Decision::After(other, existing),
                _ => self.resolve(index, &existing)?,
            };
            self.item_mut(index)?.decision = decision;
        }
        Ok(())
    }

    /// Returns the item at the index.
    fn item(&self, index: usize) -> Result<&Item> {
        self.items.get(index).ok_or_else(item_error)
    }

    /// Returns the item at the index for modification.
    fn item_mut(&mut self, index: usize) -> Result<&mut Item> {
        self.items.get_mut(index).ok_or_else(item_error)
    }

    /// Decides what happens to the item when its target exists.
    fn resolve(&mut self, index: usize, existing: &FileMeta) -> Result<Decision> {
        let item = self.items.get(index).ok_or_else(item_error)?;
        if existing.kind == FileKind::Directory {
            return Err(directory_exists_error(&item.target));
        }
        if item.meta.kind == FileKind::Directory {
            return Err(kind_mismatch_error(&item.target));
        }
        // Renaming onto another hard link of the same file removes nothing.
        if existing.file_id == item.meta.file_id {
            return match self.on_conflict {
                OnConflict::Skip => {
                    self.summary.skipped += 1;
                    Ok(Decision::Skipped)
                }
                OnConflict::Overwrite | OnConflict::Error => Err(same_entry_error(&item.source)),
            };
        }
        match self.on_conflict {
            OnConflict::Overwrite => {
                self.summary.overwritten += 1;
                Ok(Decision::Ready(true))
            }
            OnConflict::Skip => {
                self.summary.skipped += 1;
                Ok(Decision::Skipped)
            }
            OnConflict::Error => Err(exists_error(&item.target)),
        }
    }

    /// Order of the renames: every rename after the rename that frees its
    /// destination. Skipped renames are left out.
    fn order(&mut self) -> Result<Vec<usize>> {
        let mut state = vec![Visit::New; self.items.len()];
        let mut order = Vec::with_capacity(self.items.len());
        for index in 0..self.items.len() {
            self.visit(index, &mut state, &mut order)?;
        }
        Ok(order)
    }

    /// Visits the item and orders the renames so that no name is overwritten.
    fn visit(&mut self, index: usize, state: &mut [Visit], order: &mut Vec<usize>) -> Result<()> {
        match state.get(index).copied() {
            Some(Visit::Done) => return Ok(()),
            Some(Visit::Active) => return Err(cycle_error(&self.item(index)?.source)),
            Some(Visit::New) => mark(state, index, Visit::Active),
            None => return Err(item_error()),
        }
        if let Decision::After(other, existing) = self.item(index)?.decision.clone() {
            self.visit(other, state, order)?;
            let decision = if matches!(self.item(other)?.decision, Decision::Skipped) {
                self.resolve(index, &existing)?
            } else {
                Decision::Ready(false)
            };
            self.item_mut(index)?.decision = decision;
        }
        mark(state, index, Visit::Done);
        if matches!(self.item(index)?.decision, Decision::Ready(_)) {
            order.push(index);
        }
        Ok(())
    }

    /// Finishes the planning and returns the effect plan.
    fn finish(self, order: &[usize], mut notable: Vec<NotableEntry>) -> EffectPlan {
        let (_, placed) = self.placer.finish();
        notable.splice(0..0, placed);
        let mut steps = Vec::with_capacity(order.len());
        let mut summary = self.summary;
        for index in order {
            let Some(item) = self.items.get(*index) else {
                continue;
            };
            let Decision::Ready(replace) = item.decision else {
                continue;
            };
            let op = FileOp::rename(item.source.clone(), item.target.clone(), replace)
                .expecting(Expect::Etag(item.meta.etag()))
                .size_hint(item.meta.size);
            steps.push(Step::op(op));
            summary.renamed += 1;
        }
        if steps.is_empty() {
            notable.push(if summary.skipped == 0 {
                NotableEntry::new(Notable::NothingMatched)
            } else {
                super::conflict::all_skipped(summary.skipped)
            });
        }
        let changes = steps.iter().map(Step::change).collect();
        let bulk = steps.len() > 1;
        let mut plan = EffectPlan::new().with_state(RenameState { steps, summary });
        plan.changes = changes;
        plan.notable = notable;
        plan.bulk = bulk;
        plan
    }
}

/// Error of a plan that names an item the planner does not hold.
fn item_error() -> Error {
    Error::new(
        ErrorCode::Internal,
        "a rename names an item that is not planned: run the command again",
    )
}

/// Sets the visit state of the item `index`.
fn mark(state: &mut [Visit], index: usize, visit: Visit) {
    if let Some(slot) = state.get_mut(index) {
        *slot = visit;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    Active,
    Done,
}

/// Builds the error of a rename cycle.
fn cycle_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::Exists,
        format!("the renames of `{path}` and other entries form a cycle: rename one of them to a free name first"),
    )
    .with_problem("rename_cycle")
    .with_detail(PATH_FIELD, Json::from(path.to_language_string()))
}

#[cfg(test)]
mod tests {
    use nurt_contracts::fs::Fs;
    use nurt_contracts::record::ChangeAction;
    use nurt_contracts::stage::StageImpl;
    use nurt_testkit::ctx::TestContext;
    use nurt_testkit::vfs::VolumeConfig;

    use super::super::conflict::ON_CONFLICT;
    use super::super::conflict::testing::{
        abs, assert_logged, assert_untouched, choice_arg, dir, entry, file, path_arg, run, text_arg,
    };
    use super::*;

    /// Builds the arguments that rename the path for the tests.
    fn named(path: &AbsPath, to: &str) -> BoundArgs {
        BoundArgs::new(COMMAND)
            .with(PATH, path_arg(path), false)
            .with(TO, text_arg(to), false)
    }

    /// Builds the arguments that rename by a pattern for the tests.
    fn by_pattern(pattern: Value, with: &str) -> BoundArgs {
        BoundArgs::new(COMMAND)
            .with(PATTERN, ArgValue::Value(pattern), false)
            .with(WITH, text_arg(with), false)
    }

    /// Creates a regular expression value for the tests.
    fn regex(source: &str) -> Value {
        Value::Regex(Regex::new(source, "").unwrap())
    }

    /// Checks that renames an entry to a new name.
    #[test]
    fn renames_an_entry_to_a_new_name() {
        let test = TestContext::new();
        let source = file(&test, "/data/draft.txt", b"d");
        let run = run(&Rename, &test, &named(&source, "final.txt"), None).unwrap();
        assert!(test.fs().exists(&abs("/data/final.txt")));
        assert!(!test.fs().exists(&source));
        assert_eq!(run.changes[0].action, ChangeAction::Rename);
        assert_eq!(run.summary("renamed"), Some(1));
        assert_logged(&test);
        assert!(Rename.descriptor().input.accepts(RecordKind::Entry));
    }

    /// Covers the case: a protected directory is not renamed.
    #[test]
    fn a_protected_directory_is_not_renamed() {
        // A system directory of the host of the tests.
        let system = if cfg!(windows) { "/Windows" } else { "/etc" };
        let test = TestContext::new();
        dir(&test, system);
        let error = run(&Rename, &test, &named(&abs(system), "etc2"), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert_eq!(error.problem.as_deref(), Some("system_path"));
        assert!(test.fs().exists(&abs(system)));
        assert_untouched(&test);
    }

    /// Covers the case: a new name with a directory is rejected.
    #[test]
    fn a_new_name_with_a_directory_is_rejected() {
        let test = TestContext::new();
        let source = file(&test, "/data/a.txt", b"a");
        for name in ["sub/a.txt", "..", "", "a\\b"] {
            let error = run(&Rename, &test, &named(&source, name), None).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{name}");
        }
        assert_untouched(&test);
    }

    /// Covers the case: a path with dot dot after a link is refused.
    #[test]
    fn a_path_with_dot_dot_after_a_link_is_refused() {
        let test = TestContext::new();
        file(&test, "/data/a.txt", b"a");
        let target = dir(&test, "/elsewhere/deep");
        test.fs()
            .symlink(target.as_path(), &abs("/data/link"))
            .unwrap();
        let written = format!("{}/link/../a.txt", abs("/data").to_language_string());
        let call = BoundArgs::new(COMMAND)
            .with(PATH, ArgValue::Value(Value::Path(written)), false)
            .with(TO, text_arg("b.txt"), false);
        let error = run(&Rename, &test, &call, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert_untouched(&test);
    }

    /// Covers the case: literal patterns replace every occurrence.
    #[test]
    fn literal_patterns_replace_every_occurrence() {
        let test = TestContext::new();
        let records = vec![
            entry(&file(&test, "/img/IMG_001.jpeg", b"1")),
            entry(&file(&test, "/img/IMG_002.jpeg", b"2")),
            entry(&file(&test, "/img/notes.txt", b"n")),
        ];
        let call = by_pattern(Value::Text(".jpeg".to_owned()), ".jpg");
        let run = run(&Rename, &test, &call, Some(records)).unwrap();
        assert!(test.fs().exists(&abs("/img/IMG_001.jpg")));
        assert!(test.fs().exists(&abs("/img/IMG_002.jpg")));
        assert_eq!(run.summary("renamed"), Some(2));
        assert_eq!(run.summary("unchanged"), Some(1));
    }

    /// Covers the case: regex patterns expand templates.
    #[test]
    fn regex_patterns_expand_templates() {
        let test = TestContext::new();
        let records = vec![entry(&file(&test, "/log/app-2026-11-22.log", b"l"))];
        let call = by_pattern(regex(r"(?<y>\d{4})-(\d{2})-(\d{2})"), "$3.$2.${y}");
        run(&Rename, &test, &call, Some(records)).unwrap();
        assert!(test.fs().exists(&abs("/log/app-22.11.2026.log")));
        let invalid = by_pattern(regex(r"(\d+)"), "$2");
        let records = vec![entry(&abs("/log/app-22.11.2026.log"))];
        assert_eq!(
            run(&Rename, &test, &invalid, Some(records))
                .unwrap_err()
                .code(),
            ErrorCode::Regex
        );
    }

    /// Covers the case: conflicts fail by default and follow on conflict.
    #[test]
    fn conflicts_fail_by_default_and_follow_on_conflict() {
        let cases = [
            ("error", Err(ErrorCode::Exists)),
            ("skip", Ok(b"old".as_slice())),
            ("overwrite", Ok(b"new".as_slice())),
        ];
        for (value, expected) in cases {
            let test = TestContext::new();
            let source = file(&test, "/data/a.txt", b"new");
            let target = file(&test, "/data/b.txt", b"old");
            let call = named(&source, "b.txt").with(ON_CONFLICT, choice_arg(value), false);
            match (run(&Rename, &test, &call, None), expected) {
                (Ok(_), Ok(content)) => assert_eq!(test.fs().read_file(&target).unwrap(), content),
                (Err(error), Err(code)) => {
                    assert_eq!(error.code(), code);
                    assert_untouched(&test);
                }
                (result, expected) => panic!("{value}: {result:?} {expected:?}"),
            }
        }
        let test = TestContext::new();
        let source = file(&test, "/data/a.txt", b"a");
        file(&test, "/data/b.txt", b"b");
        let error = run(&Rename, &test, &named(&source, "b.txt"), None).unwrap_err();
        assert!(error.message.contains("on_conflict: overwrite"));
        dir(&test, "/data/d");
        let call = named(&source, "d").with(ON_CONFLICT, choice_arg("overwrite"), false);
        assert_eq!(
            run(&Rename, &test, &call, None).unwrap_err().code(),
            ErrorCode::Exists
        );
    }

    /// Checks that a rename onto the old name of another rename waits for it.
    #[test]
    fn a_rename_onto_the_old_name_of_another_rename_waits_for_it() {
        let test = TestContext::new();
        let short = file(&test, "/c/a", b"short");
        let long = file(&test, "/c/aa", b"long");
        // A text names a whole name; a regular expression replaces every `a`.
        let call = by_pattern(regex("a"), "aa");
        let renamed = run(
            &Rename,
            &test,
            &call,
            Some(vec![entry(&short), entry(&long)]),
        )
        .unwrap();
        assert_eq!(test.fs().read_file(&abs("/c/aa")).unwrap(), b"short");
        assert_eq!(test.fs().read_file(&abs("/c/aaaa")).unwrap(), b"long");
        assert_eq!(
            renamed.changes[0].path.as_str(),
            abs("/c/aaaa").to_language_string()
        );
        assert_eq!(
            renamed.changes[0]
                .from
                .as_ref()
                .map(|from| from.as_str().to_owned()),
            Some(long.to_language_string())
        );
        assert_logged(&test);
    }

    /// Covers the case: renames that form a cycle are rejected.
    #[test]
    fn renames_that_form_a_cycle_are_rejected() {
        let test = TestContext::new();
        let first = file(&test, "/s/ab", b"1");
        let second = file(&test, "/s/ba", b"2");
        let swap = by_pattern(regex(r"^(.)(.)$"), "$2$1");
        let error = run(
            &Rename,
            &test,
            &swap,
            Some(vec![entry(&first), entry(&second)]),
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::Exists);
        assert_eq!(error.problem.as_deref(), Some("rename_cycle"));
        assert_eq!(test.fs().read_file(&first).unwrap(), b"1");
        assert_untouched(&test);
    }

    /// Checks that letter case changes and collisions on insensitive volumes.
    #[test]
    fn letter_case_changes_and_collisions_on_insensitive_volumes() {
        let test = TestContext::new();
        let mut config = VolumeConfig::default();
        config.features.case_sensitive = false;
        test.fs().add_volume(&abs("/ci"), config).unwrap();
        let source = file(&test, "/ci/readme.md", b"r");
        run(&Rename, &test, &named(&source, "README.md"), None).unwrap();
        let names: Vec<String> = test
            .fs()
            .read_dir(&abs("/ci"))
            .unwrap()
            .map(|item| item.unwrap().name.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["README.md"]);
        assert_logged(&test);

        let other = file(&test, "/ci/notes.md", b"n");
        let error = run(&Rename, &test, &named(&other, "readme.MD"), None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Exists);
    }

    /// Covers the case: a text pattern that is a whole name renames only the
    /// entries of that name and notes the names that only hold it.
    #[test]
    fn a_pattern_that_is_a_whole_name_renames_only_that_name() {
        let test = TestContext::new();
        let root = dir(&test, "/p");
        file(&test, "/p/calc.py", b"x = 1\n");
        file(&test, "/p/test_calc.py", b"y = 2\n");
        let call = by_pattern(Value::Text("calc.py".to_owned()), "kalk.py").with(
            PATH,
            path_arg(&root),
            false,
        );
        let run = run(&Rename, &test, &call, None).unwrap();
        assert!(test.fs().exists(&abs("/p/kalk.py")));
        assert!(test.fs().exists(&abs("/p/test_calc.py")));
        assert_eq!(run.codes(), [Notable::Unchanged]);
    }

    /// Covers the case: a rename change gives the previous path and the new one.
    #[test]
    fn a_rename_change_gives_the_previous_path_and_the_new_one() {
        let test = TestContext::new();
        let source = file(&test, "/data/draft.txt", b"d");
        let run = run(&Rename, &test, &named(&source, "final.txt"), None).unwrap();
        let change = &run.changes[0];
        assert_eq!(
            change.from.as_ref().map(|path| path.as_str().to_owned()),
            Some(source.to_language_string())
        );
        assert_eq!(
            change.to.as_ref().map(|path| path.as_str().to_owned()),
            Some(abs("/data/final.txt").to_language_string())
        );
    }

    /// Covers the case: names that do not change are counted and nothing matches.
    #[test]
    fn names_that_do_not_change_are_counted_and_nothing_matches() {
        let test = TestContext::new();
        let source = file(&test, "/data/a.txt", b"a");
        let run = run(&Rename, &test, &named(&source, "a.txt"), None).unwrap();
        assert_eq!(run.summary("unchanged"), Some(1));
        assert_eq!(run.summary("renamed"), Some(0));
        assert_eq!(run.codes(), [Notable::NothingMatched]);
        assert!(test.fs().exists(&source));
    }

    /// Covers the case: a pattern on a directory renames the files it holds.
    #[test]
    fn a_pattern_on_a_directory_renames_the_files_it_holds() {
        let test = TestContext::new();
        let root = dir(&test, "/img");
        file(&test, "/img/a.jpeg", b"a");
        file(&test, "/img/deep/b.jpeg", b"b");
        file(&test, "/img/notes.txt", b"n");
        let call =
            by_pattern(Value::Text(".jpeg".to_owned()), ".jpg").with(PATH, path_arg(&root), false);
        let outcome = run(&Rename, &test, &call, None).unwrap();
        assert!(test.fs().exists(&abs("/img/a.jpg")));
        assert!(test.fs().exists(&abs("/img/deep/b.jpg")));
        assert!(test.fs().exists(&abs("/img/notes.txt")));
        assert!(test.fs().exists(&root));
        assert_eq!(outcome.summary("renamed"), Some(2));
        assert_eq!(outcome.summary("unchanged"), Some(1));
    }

    /// Covers the case: glob and file type select the files of a directory.
    #[test]
    fn glob_and_file_type_select_the_files_of_a_directory() {
        let test = TestContext::new();
        let root = dir(&test, "/img");
        file(&test, "/img/a_old.png", b"a");
        file(&test, "/img/a_old.txt", b"b");
        file(&test, "/img/deep/c_old.png", b"c");
        let call = by_pattern(Value::Text("_old".to_owned()), "")
            .with(PATH, path_arg(&root), false)
            .with(
                GLOB,
                ArgValue::Value(Value::Text("*.png".to_owned())),
                false,
            );
        run(&Rename, &test, &call, None).unwrap();
        assert!(test.fs().exists(&abs("/img/a.png")));
        assert!(test.fs().exists(&abs("/img/a_old.txt")));

        let test = TestContext::new();
        let root = dir(&test, "/img");
        file(&test, "/img/a_old.png", b"a");
        file(&test, "/img/a_old.txt", b"b");
        file(&test, "/img/deep/c_old.png", b"c");
        let call = by_pattern(Value::Text("_old".to_owned()), "")
            .with(PATH, path_arg(&root), false)
            .with(
                FILE_TYPE,
                ArgValue::Value(Value::List(vec![Value::Text("png".to_owned())])),
                false,
            );
        run(&Rename, &test, &call, None).unwrap();
        assert!(test.fs().exists(&abs("/img/a.png")));
        assert!(test.fs().exists(&abs("/img/deep/c.png")));
        assert!(test.fs().exists(&abs("/img/a_old.txt")));
    }

    /// Checks that the directory form skips `.git` and other hidden entries
    /// unless `hidden: true` is given.
    #[test]
    fn a_directory_walk_skips_hidden_entries_unless_hidden_is_given() {
        let build = || {
            let test = TestContext::new();
            let root = dir(&test, "/repo");
            file(&test, "/repo/a_old.txt", b"a");
            file(&test, "/repo/.git/objects/b_old", b"b");
            file(&test, "/repo/.cache/c_old", b"c");
            let call =
                by_pattern(Value::Text("_old".to_owned()), "").with(PATH, path_arg(&root), false);
            (test, call)
        };
        let (test, call) = build();
        run(&Rename, &test, &call, None).unwrap();
        assert!(test.fs().exists(&abs("/repo/a.txt")));
        assert!(test.fs().exists(&abs("/repo/.git/objects/b_old")));
        assert!(test.fs().exists(&abs("/repo/.cache/c_old")));

        let (test, call) = build();
        let call = call.with(HIDDEN, ArgValue::Value(Value::Bool(true)), false);
        run(&Rename, &test, &call, None).unwrap();
        assert!(test.fs().exists(&abs("/repo/.git/objects/b")));
        assert!(test.fs().exists(&abs("/repo/.cache/c")));
    }

    /// Covers the case: a directory named with to is renamed itself.
    #[test]
    fn a_directory_named_with_to_is_renamed_itself() {
        let test = TestContext::new();
        let root = dir(&test, "/data/old");
        file(&test, "/data/old/a.txt", b"a");
        run(&Rename, &test, &named(&root, "new"), None).unwrap();
        assert!(test.fs().exists(&abs("/data/new/a.txt")));
        assert!(!test.fs().exists(&root));
    }

    /// Covers the case: no matching name or target is an error by default.
    #[test]
    fn no_matching_name_or_target_is_an_error_by_default() {
        let test = TestContext::new();
        let root = dir(&test, "/img");
        file(&test, "/img/notes.txt", b"n");
        let call =
            by_pattern(Value::Text(".jpeg".to_owned()), ".jpg").with(PATH, path_arg(&root), false);
        let error = run(&Rename, &test, &call, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NoMatch);
        assert!(error.message.contains("matched 0 targets"));
        assert_untouched(&test);

        let empty = dir(&test, "/empty");
        let call =
            by_pattern(Value::Text(".jpeg".to_owned()), ".jpg").with(PATH, path_arg(&empty), false);
        let error = run(&Rename, &test, &call, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NoMatch);

        let single = file(&test, "/img/readme.md", b"r");
        let call = by_pattern(Value::Text("draft".to_owned()), "final").with(
            PATH,
            path_arg(&single),
            false,
        );
        let error = run(&Rename, &test, &call, None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NoMatch);

        let call = by_pattern(Value::Text("draft".to_owned()), "final");
        let error = run(&Rename, &test, &call, Some(vec![entry(&single)])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NoMatch);
        let error = run(&Rename, &test, &call, Some(Vec::new())).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NoMatch);
        assert_untouched(&test);
    }

    /// Covers the case: on missing skip reports nothing matched.
    #[test]
    fn on_missing_skip_reports_nothing_matched() {
        let test = TestContext::new();
        let root = dir(&test, "/img");
        file(&test, "/img/notes.txt", b"n");
        let call = by_pattern(Value::Text(".jpeg".to_owned()), ".jpg")
            .with(PATH, path_arg(&root), false)
            .with(ON_MISSING, choice_arg("skip"), false);
        let outcome = run(&Rename, &test, &call, None).unwrap();
        assert_eq!(outcome.codes(), [Notable::NothingMatched]);
        assert_eq!(outcome.summary("renamed"), Some(0));
        let empty = dir(&test, "/empty");
        let call = by_pattern(Value::Text(".jpeg".to_owned()), ".jpg")
            .with(PATH, path_arg(&empty), false)
            .with(ON_MISSING, choice_arg("skip"), false);
        let outcome = run(&Rename, &test, &call, None).unwrap();
        assert_eq!(outcome.codes(), [Notable::NothingMatched]);
    }

    /// Covers the case: dot and zero byte are not names.
    #[test]
    fn dot_and_zero_byte_are_not_names() {
        let test = TestContext::new();
        let source = file(&test, "/data/a.txt", b"a");
        for name in [".", "a\0b"] {
            let error = run(&Rename, &test, &named(&source, name), None).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{name:?}");
        }
        assert_untouched(&test);
    }

    /// Covers the case: multibyte characters are replaced literally.
    #[test]
    fn multibyte_characters_are_replaced_literally() {
        let test = TestContext::new();
        let source = file(&test, "/data/caf\u{e9}.txt", b"c");
        let call =
            by_pattern(Value::Text("\u{e9}".to_owned()), "e").with(PATH, path_arg(&source), false);
        run(&Rename, &test, &call, None).unwrap();
        assert!(test.fs().exists(&abs("/data/cafe.txt")));
        assert!(!test.fs().exists(&source));
    }

    /// Covers the case: a name that is not unicode is rejected with a hint.
    #[cfg(unix)]
    #[test]
    fn a_name_that_is_not_unicode_is_rejected_with_a_hint() {
        use std::os::unix::ffi::OsStrExt;

        let test = TestContext::new();
        let name = OsStr::from_bytes(b"data\xff.bin");
        let path = AbsPath::new(abs("/raw").as_path().join(name)).unwrap();
        test.fs().write_file(&path, b"x").unwrap();
        assert!(run(&Rename, &test, &named(&path, "plain.bin"), None).is_err());
        let hint = unnamed_error(&path);
        assert_eq!(hint.code(), ErrorCode::InvalidValue);
        assert!(hint.message.contains("`move`"));
        assert!(test.fs().exists(&path));
    }

    /// Covers the case: capture names follow the group order.
    #[test]
    fn capture_names_follow_the_group_order() {
        assert_eq!(
            capture_names(r"(a)(?:b)(?<c>c)(?P<d>d)[(](?=e)\((f)", false),
            [None, Some("c".to_owned()), Some("d".to_owned()), None]
        );
        assert_eq!(capture_names("(a) # (b)\n(c)", true), [None, None]);
        assert_eq!(capture_names("[]](a)[^]](b)", false), [None, None]);
        assert_eq!(group_name("?<!x)"), None);
        assert_eq!(group_name("?'n'x)"), Some("n".to_owned()));
    }

    /// Covers the case: rule needs a new name and rejects conflicting forms.
    #[test]
    fn rule_needs_a_new_name_and_rejects_conflicting_forms() {
        let missing = BoundArgs::new(COMMAND);
        assert_eq!(
            Rule::read(&missing).err().map(|error| error.code()),
            Some(ErrorCode::MissingParam)
        );
        let with_only = BoundArgs::new(COMMAND).with(WITH, text_arg("x"), false);
        assert_eq!(
            Rule::read(&with_only).err().map(|error| error.code()),
            Some(ErrorCode::MissingParam)
        );
        let both = by_pattern(Value::Text("a".to_owned()), "b").with(TO, text_arg("c"), false);
        assert_eq!(
            Rule::read(&both).err().map(|error| error.code()),
            Some(ErrorCode::ParamConflict)
        );
        let empty = by_pattern(Value::Text(String::new()), "b");
        assert_eq!(
            Rule::read(&empty).err().map(|error| error.code()),
            Some(ErrorCode::InvalidValue)
        );
        let wrong = by_pattern(Value::Int(1), "b");
        assert_eq!(
            Rule::read(&wrong).err().map(|error| error.code()),
            Some(ErrorCode::Type)
        );
    }

    /// Covers the case: check references reports the old names.
    #[test]
    fn check_references_reports_the_old_names() {
        let test = TestContext::new();
        let source = file(&test, "/p/old_name.py", b"x = 1\n");
        file(&test, "/p/main.py", b"import old_name\n");
        let call = named(&source, "new_name.py").with(
            CHECK_REFERENCES,
            ArgValue::Value(Value::Bool(true)),
            false,
        );
        let run = run(&Rename, &test, &call, None).unwrap();
        assert_eq!(run.codes(), [Notable::ReferencesLeft]);
    }

    /// Covers the case: a renamed file that imports another renamed file is
    /// read for its references, and a file does not refer to itself.
    #[test]
    fn check_references_reads_the_other_renamed_files() {
        let test = TestContext::new();
        let root = dir(&test, "/p");
        file(&test, "/p/calc.py", b"def add(a, b):\n    return a + b\n");
        file(&test, "/p/test_calc.py", b"import calc\n");
        let call = by_pattern(Value::Text("calc".to_owned()), "kalk")
            .with(PATH, path_arg(&root), false)
            .with(CHECK_REFERENCES, ArgValue::Value(Value::Bool(true)), false);
        let run = run(&Rename, &test, &call, None).unwrap();
        assert_eq!(run.codes(), [Notable::ReferencesLeft]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
