// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::replace
// Responsibility:   The `replace` command: replacement of text in files, in input lines or content, and of input matches.
// Dependencies:     nurt_contracts, nurt_testkit, nurt_text, serde_json
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `replace` command: replacement of text in files, in input lines or
//! content, and of input matches.
//!
//! | Form | Input | Replaced |
//! |---|---|---|
//! | source | none | matches of `pattern` in the files of `in` |
//! | `lines` | `line`, `content` | matches of `pattern` inside the lines of the records |
//! | `matches` | `match` | the text of every input match |
//!
//! A literal pattern is matched with the tolerance of `whitespace`, and its
//! replacement takes the indentation and line endings of the place it
//! replaces. A regular expression is matched exactly, `^` and `$` match at
//! line boundaries, and without `multiline` a match does not span lines,
//! unless the expression names a line break (`\n` or `\r`).
//! `with` is a template for regular expressions and input matches: `$1`,
//! `${1}` and `${name}` insert groups, `$$` inserts `$`.
//!
//! `expect` counts the matches of all files before `occurrence` applies;
//! `occurrence` selects one match in every file. Nothing is planned when a
//! count is outside `expect`, or when nothing matches and `on_missing` is
//! `error`; an occurrence that no file has fails with `E_OUT_OF_RANGE` when
//! `on_missing` is `error`.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;
use std::ops::{ControlFlow, Range as Span};
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FileKind, Follow};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record;
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::services::{CodeService, LanguageId, SpanClass};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StaticInfo,
};
use nurt_contracts::value::{self, Range, RecordKind, RegexFlags, Value};
use nurt_text::codec::Codec;
use nurt_text::edit_plan::Pattern;
use nurt_text::fuzzy_match::{self, Adapter, MatchOptions, Whitespace};
use nurt_text::search::regex_crosses_lines;
use nurt_text::template::{CaptureSource, Groups, Template};
use serde_json::Value as Json;

use super::edit::{
    EXPECT, FileEdit, OCCURRENCE, WHOLE_WORD, WITH, apply_edits, check_record_etag, count_u64,
    effect_plan, invalid_value, match_error, missing_param, occurrence_param, range_param,
    regex_pattern, template_error, type_error, unknown_value, whitespace_param,
};
use super::validate::{self, Validate};
use crate::common::etag::{Observed, check_expectation};
use crate::common::notable::{at_path, counted, replaced_without_expect};
use crate::common::params::{self, EncodingParam, IfMatch, OnMissing};
use crate::common::path::{path_list_arg_for_change, record_path};
use crate::common::text::{TextFile, read_text};
use crate::walk::{KindFilter, WalkItem, WalkOptions, Walker};

const COMMAND: &str = "replace";
const PATTERN: &str = "pattern";
const IN: &str = "in";
const GLOB: &str = "glob";
const MODE: &str = "mode";
const CASE_SENSITIVE: &str = "case_sensitive";
const MULTILINE: &str = "multiline";
const SCOPE: &str = "scope";
const CHECK_REFERENCES: &str = "check_references";
const TEMPLATE: &str = "template";
const BINARY: &str = "binary";
const FILE_TYPE: &str = "file_type";

const DEFAULT_GLOB: &str = "**";
const MODE_VALUES: [&str; 4] = ["auto", "literal", "regex", "syntax"];
const SCOPE_VALUES: [&str; 4] = ["any", "code", "comments", "strings"];
const BINARY_VALUES: [&str; 2] = ["skip", "text"];

/// Matches listed in an `expect` error.
const CANDIDATES_SHOWN: usize = 8;
/// Places listed in the detail of `references_left`.
const REFERENCES_SHOWN: usize = 5;
/// Distinct replaced texts searched for by `check_references` in one file.
const NAMES_MAX: usize = 16;
/// Characters of a line kept in a sample.
const EXCERPT_CHARS: usize = 80;

/// The `replace` command.
pub(crate) struct Replace;

/// Stage implementations of this module.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Replace)]
}

impl StageImpl for Replace {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![
                RecordKind::Match,
                RecordKind::Line,
                RecordKind::Content,
            ]),
        }
    }

    /// Checks the arguments of the stage and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        static_info(args)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Replace {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let options = Options::from_args(args)?;
        let if_match = params::if_match_param(args, ctx)?;
        let targets = if input.is_none() {
            source_targets(args, ctx)?
        } else {
            record_targets(input.into_records()?, ctx)?
        };
        let mut run = Run::new(&options, targets.len());
        for target in &targets {
            ctx.checkpoint()?;
            run.file(ctx, target, if_match.as_ref())?;
        }
        run.finish(ctx)
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        apply_edits(plan, tx, ctx)
    }
}

/// Static facts of a call: the pattern and the template compile, and the
/// paths of `in` are listed.
fn static_info(args: &BoundArgs) -> Result<StaticInfo> {
    Options::from_args(args)?;
    let mut info = StaticInfo::default();
    match args.value(IN) {
        Some(Value::List(items)) => info
            .paths
            .extend(items.iter().filter_map(Value::as_str).map(str::to_owned)),
        Some(value) => info.paths.extend(value.as_str().map(str::to_owned)),
        None => {}
    }
    Ok(info)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Any,
    Code,
    Comments,
    Strings,
}

impl Scope {
    /// Returns the name of the mode.
    fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Code => "code",
            Self::Comments => "comments",
            Self::Strings => "strings",
        }
    }

    /// Whether a match starting in a region of `class` (`None` outside
    /// comments and strings) is in the scope.
    fn accepts(self, class: Option<SpanClass>) -> bool {
        match self {
            Self::Any => true,
            Self::Code => matches!(class, None | Some(SpanClass::Code)),
            Self::Comments => matches!(class, Some(SpanClass::Comment)),
            Self::Strings => matches!(class, Some(SpanClass::String)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Binary {
    Skip,
    Text,
}

/// Compiled `pattern`.
#[derive(Debug)]
enum Compiled {
    Literal(String),
    Regex(regex::Regex),
    Backtracking(fancy_regex::Regex),
    Syntax(String),
}

/// Parameters of one call.
#[derive(Debug)]
struct Options {
    pattern: Option<Compiled>,
    with: String,
    template: bool,
    occurrence: Option<NonZeroUsize>,
    expect: Option<Range>,
    on_missing: OnMissing,
    whitespace: Whitespace,
    case_sensitive: bool,
    whole_word: bool,
    multiline: bool,
    scope: Scope,
    check_references: bool,
    validate: Validate,
    binary: Binary,
}

impl Options {
    /// Reads the options of the command from the arguments.
    fn from_args(args: &BoundArgs) -> Result<Self> {
        let case_sensitive = args.bool(CASE_SENSITIVE)?.unwrap_or(true);
        let explicit_multiline = args.bool(MULTILINE)?.unwrap_or(false);
        let pattern = pattern_param(args, case_sensitive, explicit_multiline)?;
        let multiline = explicit_multiline || names_line_break(args)?;
        let with = match args.require(WITH)? {
            Value::Text(text) => text.clone(),
            _ => return Err(type_error(COMMAND, WITH, "a text")),
        };
        let template = args.bool(TEMPLATE)?.unwrap_or(true);
        let options = Self {
            pattern,
            with,
            template,
            occurrence: occurrence_param(args)?,
            expect: range_param(args, EXPECT)?,
            on_missing: params::on_missing_param(args)?,
            whitespace: whitespace_param(args)?,
            case_sensitive,
            whole_word: args.bool(WHOLE_WORD)?.unwrap_or(false),
            multiline,
            scope: match choice(args, SCOPE, &SCOPE_VALUES)? {
                Some("code") => Scope::Code,
                Some("comments") => Scope::Comments,
                Some("strings") => Scope::Strings,
                _ => Scope::Any,
            },
            check_references: args.bool(CHECK_REFERENCES)?.unwrap_or(false),
            validate: validate::validate_param(args)?,
            binary: match choice(args, BINARY, &BINARY_VALUES)? {
                Some("text") => Binary::Text,
                _ => Binary::Skip,
            },
        };
        match &options.pattern {
            Some(Compiled::Regex(regex)) => {
                options.regex_template(Groups::from_names(regex.capture_names()))?;
            }
            Some(Compiled::Backtracking(regex)) => {
                options.regex_template(Groups::from_names(regex.capture_names()))?;
            }
            _ => {}
        }
        Ok(options)
    }

    /// Builds the template of the replacement for the groups.
    fn regex_template(&self, groups: Groups) -> Result<Template> {
        if self.template {
            Template::parse(&self.with, &groups).map_err(|error| template_error(&error))
        } else {
            Ok(Template::literal(&self.with))
        }
    }

    /// Literal text of the pattern, for the nearest fragments of an error
    /// and for `check_references`.
    fn literal(&self) -> Option<&str> {
        match &self.pattern {
            Some(Compiled::Literal(text)) => Some(text),
            _ => None,
        }
    }
}

/// Whether the pattern is a regular expression that names a line break: it
/// can only match across lines, so `replace` treats it as `multiline`.
fn names_line_break(args: &BoundArgs) -> Result<bool> {
    let mode = choice(args, MODE, &MODE_VALUES)?;
    Ok(match (args.value(PATTERN), mode) {
        (Some(Value::Text(text)), Some("regex")) => regex_crosses_lines(text),
        (Some(Value::Regex(pattern)), None | Some("regex")) => {
            regex_crosses_lines(&pattern.pattern)
        }
        _ => false,
    })
}

/// Returns the pattern given in the arguments.
fn pattern_param(
    args: &BoundArgs,
    case_sensitive: bool,
    multiline: bool,
) -> Result<Option<Compiled>> {
    let mode = choice(args, MODE, &MODE_VALUES)?;
    let regex = |regex: &value::Regex| -> Result<Compiled> {
        Ok(match regex_pattern(regex, case_sensitive, multiline)? {
            Pattern::Regex(compiled) => Compiled::Regex(compiled),
            Pattern::Backtracking(compiled) => Compiled::Backtracking(compiled),
            Pattern::Literal(text) => Compiled::Literal(text),
        })
    };
    let compiled = match (args.value(PATTERN), mode) {
        (None | Some(Value::Null), _) => return Ok(None),
        (Some(Value::Text(text)), Some("regex")) => regex(&value::Regex {
            pattern: text.clone(),
            flags: RegexFlags::default(),
        })?,
        (Some(Value::Text(text)), Some("syntax")) => Compiled::Syntax(text.clone()),
        (Some(Value::Text(text)), _) => Compiled::Literal(text.clone()),
        (Some(Value::Regex(pattern)), Some("literal")) => {
            Compiled::Literal(pattern.pattern.clone())
        }
        (Some(Value::Regex(_)), Some("syntax")) => {
            return Err(invalid_value(
                PATTERN,
                "`mode: syntax` takes the pattern as text in the syntax of the language".to_owned(),
            ));
        }
        (Some(Value::Regex(pattern)), _) => regex(pattern)?,
        (Some(_), _) => {
            return Err(type_error(
                COMMAND,
                PATTERN,
                "a text or a regular expression",
            ));
        }
    };
    if let Compiled::Literal(text) | Compiled::Syntax(text) = &compiled
        && text.is_empty()
    {
        return Err(invalid_value(
            PATTERN,
            "`pattern` is empty: give the text to replace".to_owned(),
        ));
    }
    Ok(Some(compiled))
}

/// Returns the value of the argument when it is one of the values.
fn choice<'a>(args: &'a BoundArgs, name: &str, values: &[&str]) -> Result<Option<&'a str>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Enum(text) | Value::Text(text)) if values.contains(&text.as_str()) => {
            Ok(Some(text.as_str()))
        }
        Some(Value::Enum(text) | Value::Text(text)) => Err(unknown_value(name, text, values)),
        Some(_) => Err(type_error(COMMAND, name, "a value of the enumeration")),
    }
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

/// How a file was named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// Listed in `in`.
    Named,
    /// Found in a directory of `in`.
    Walked,
    /// Named by an input record.
    Record,
}

/// Lines of a file that a pattern may match, from 1, inclusive.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Region {
    Whole,
    Lines(Vec<(u64, u64)>),
}

impl Region {
    /// Adds the lines to the scope.
    fn add(&mut self, first: u64, last: u64) {
        if let Self::Lines(ranges) = self {
            ranges.push((first, last));
        }
    }

    /// Reports whether the scope covers the line.
    fn covers(&self, line: u64) -> bool {
        match self {
            Self::Whole => true,
            Self::Lines(ranges) => ranges
                .iter()
                .any(|(first, last)| (*first..=*last).contains(&line)),
        }
    }

    /// Hits whose every line lies in the region.
    fn keep(&self, hits: Vec<Hit>) -> Vec<Hit> {
        if *self == Self::Whole {
            return hits;
        }
        hits.into_iter()
            .filter(|hit| (hit.line..=hit.end_line).all(|line| self.covers(count_u64(line))))
            .collect()
    }
}

/// What is replaced in a file.
#[derive(Debug)]
enum Work {
    /// Matches of the pattern inside the region.
    Pattern(Region),
    /// The input matches.
    Matches(Vec<record::Match>),
}

#[derive(Debug)]
struct Target {
    path: AbsPath,
    origin: Origin,
    etag: Option<String>,
    work: Work,
}

/// Files of the source form: files listed in `in`, and the files in the
/// directories of `in` that match `glob` and `file_type`, each once.
fn source_targets(args: &BoundArgs, ctx: &ExecCtx) -> Result<Vec<Target>> {
    let roots = path_list_arg_for_change(args, IN, ctx)?;
    if roots.is_empty() {
        return Err(missing_param(COMMAND, IN));
    }
    let mut globs = text_list(args, GLOB)?;
    if globs.is_empty() {
        globs.push(DEFAULT_GLOB.to_owned());
    }
    let file_types = text_list(args, FILE_TYPE)?;
    let filters = params::walk_filters(args)?;
    let fs = ctx.require_fs()?;
    let mut seen = HashSet::new();
    let mut targets = Vec::new();
    let mut add = |path: AbsPath, origin: Origin| {
        if seen.insert(path.clone()) {
            targets.push(Target {
                path,
                origin,
                etag: None,
                work: Work::Pattern(Region::Whole),
            });
        }
    };
    for root in &roots {
        let meta = fs.metadata(root, Follow::Follow)?;
        if !matches!(meta.kind, FileKind::Directory) {
            add(root.clone(), Origin::Named);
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
            std::slice::from_ref(root),
            &|| ctx.checkpoint(),
            |item| {
                if let WalkItem::Entry(entry) = item {
                    found.push(entry.path);
                }
                ControlFlow::Continue(())
            },
        )?;
        for path in found {
            if has_file_type(&path, &file_types) {
                add(path, Origin::Walked);
            }
        }
    }
    Ok(targets)
}

/// Whether the extension of the file is one of `types`; every file matches
/// an empty list.
pub(super) fn has_file_type(path: &AbsPath, types: &[String]) -> bool {
    if types.is_empty() {
        return true;
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.rsplit_once('.'))
        .is_some_and(|(_, extension)| {
            types
                .iter()
                .any(|kind| kind.eq_ignore_ascii_case(extension))
        })
}

/// Files of the stage forms, in the order of their first record.
fn record_targets(stream: RecordStream<'_>, ctx: &ExecCtx) -> Result<Vec<Target>> {
    let mut targets: Vec<Target> = Vec::new();
    let mut index: HashMap<AbsPath, usize> = HashMap::new();
    for item in stream {
        let record = item?;
        ctx.checkpoint()?;
        let kind = record.kind;
        let path = record_path(&record, ctx)?;
        let slot = *index.entry(path.clone()).or_insert_with(|| {
            targets.push(record_target(path, kind));
            targets.len() - 1
        });
        let Some(target) = targets.get_mut(slot) else {
            continue;
        };
        absorb_record(target, kind, record)?;
    }
    Ok(targets)
}

/// The target of the first record of a file: it collects matches for a `match` record and a region of lines for the other kinds.
fn record_target(path: AbsPath, kind: RecordKind) -> Target {
    Target {
        path,
        origin: Origin::Record,
        etag: None,
        work: match kind {
            RecordKind::Match => Work::Matches(Vec::new()),
            _ => Work::Pattern(Region::Lines(Vec::new())),
        },
    }
}

/// Adds a `record` of the `kind` to the work of its `target`: a match to the matches, a line or the ranges of a content record to the region.
///
/// # Errors
///
/// Returns an error when the record cannot be read as its kind, when matches and lines are mixed for one file, or when the kind of the record is not accepted.
fn absorb_record(target: &mut Target, kind: RecordKind, record: value::Record) -> Result<()> {
    match (kind, &mut target.work) {
        (RecordKind::Match, Work::Matches(matches)) => {
            let mut found = record::Match::try_from(record)?;
            target.etag.get_or_insert_with(|| found.etag.clone());
            // A record of a line carries the further matches of the line;
            // each is replaced as a match of its own.
            let others = found.others.take().unwrap_or_default();
            let line = found.no;
            matches.push(found.clone());
            for other in others {
                matches.push(record::Match {
                    no: line,
                    column: other.column,
                    text: other.text,
                    groups: other.groups,
                    named: other.named,
                    ..found.clone()
                });
            }
        }
        (RecordKind::Line, Work::Pattern(region)) => {
            let line = record::Line::try_from(record)?;
            target.etag.get_or_insert_with(|| line.etag.clone());
            region.add(line.no, line.no);
        }
        (RecordKind::Content, Work::Pattern(region)) => {
            let content = record::Content::try_from(record)?;
            target.etag.get_or_insert_with(|| content.etag.clone());
            let ranges: Vec<Range> = content
                .ranges
                .clone()
                .or_else(|| content.range.map(|range| vec![range]))
                .unwrap_or_default();
            if ranges.is_empty() {
                *region = Region::Whole;
            }
            for range in ranges {
                let first = range.start().and_then(|line| u64::try_from(line).ok());
                let last = range.end().and_then(|line| u64::try_from(line).ok());
                region.add(first.unwrap_or(1), last.unwrap_or(u64::MAX));
            }
        }
        (RecordKind::Match | RecordKind::Line | RecordKind::Content, _) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`{COMMAND}` received `match` and `line` or `content` records for `{}`: replace matches and lines in separate calls",
                    target.path
                ),
            ));
        }
        (other, _) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`{COMMAND}` does not accept `{other}` records: pass `match`, `line` or `content` records"
                ),
            ));
        }
    }
    Ok(())
}

/// A located match and its replacement; offsets in the decoded text, lines
/// and columns from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hit {
    start: usize,
    end: usize,
    line: usize,
    end_line: usize,
    column: usize,
    replacement: String,
}

/// Start offsets of the lines of a text.
struct LineStarts {
    starts: Vec<usize>,
}

impl LineStarts {
    /// Creates the index of the line starts of the text.
    fn new(text: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
        Self { starts }
    }

    /// Returns the line of the offset.
    fn line_of(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset)
    }

    /// Returns the offset at which the line starts.
    fn start_of(&self, line: usize) -> Option<usize> {
        self.starts.get(line.checked_sub(1)?).copied()
    }

    /// Offset of the column, from 1 in Unicode scalar values, of the line;
    /// the column after the last character is the end of the line.
    fn offset(&self, text: &str, line: usize, column: usize) -> Option<usize> {
        let start = self.start_of(line)?;
        let end = text[start..].find('\n').map_or(text.len(), |at| start + at);
        let wanted = column.checked_sub(1)?;
        let row = &text[start..end];
        row.char_indices()
            .map(|(at, _)| start + at)
            .chain(std::iter::once(end))
            .nth(wanted)
    }

    /// Builds the hit of the span with the replacement.
    fn hit(&self, text: &str, span: Span<usize>, replacement: String) -> Hit {
        let line = self.line_of(span.start);
        let line_start = self.start_of(line).unwrap_or(0);
        let last = if span.end > span.start {
            span.end - 1
        } else {
            span.start
        };
        Hit {
            line,
            end_line: self.line_of(last),
            column: text[line_start..span.start].chars().count() + 1,
            start: span.start,
            end: span.end,
            replacement,
        }
    }

    /// Returns the excerpt of the line.
    fn excerpt(&self, text: &str, line: usize) -> String {
        let start = self.start_of(line).unwrap_or(0);
        let end = text[start..].find('\n').map_or(text.len(), |at| start + at);
        text[start..end]
            .trim()
            .chars()
            .take(EXCERPT_CHARS)
            .collect()
    }
}

/// Prevailing line ending of a text: `\r\n` when more than half of the line
/// breaks are `\r\n`, otherwise `\n`.
fn line_ending_of(text: &str) -> &'static str {
    let breaks = text.matches('\n').count();
    let crlf = text.matches("\r\n").count();
    if crlf * 2 > breaks { "\r\n" } else { "\n" }
}

/// Converts the line endings of the text to the ending.
fn to_line_ending(text: &str, ending: &str) -> String {
    let unified = text.replace("\r\n", "\n");
    if ending == "\n" {
        unified
    } else {
        unified.replace('\n', ending)
    }
}

/// Reports whether the character belongs to a word.
fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Reports whether the span lies on word boundaries.
fn at_word_boundaries(text: &str, span: &Span<usize>) -> bool {
    let before = text[..span.start].chars().next_back();
    let after = text[span.end..].chars().next();
    !before.is_some_and(is_word) && !after.is_some_and(is_word)
}

/// Expands the template with the captures.
fn expand<C: CaptureSource>(template: &Template, captures: &C, ending: &str) -> String {
    let mut out = String::new();
    template.expand_into(captures, &mut out);
    to_line_ending(&out, ending)
}

/// Matches of the pattern in a file with their replacements, in text order.
fn locate(
    ctx: &ExecCtx,
    file: &TextFile,
    pattern: &Compiled,
    options: &Options,
) -> Result<Vec<Hit>> {
    let text = file.text.as_str();
    let lines = LineStarts::new(text);
    let ending = line_ending_of(text);
    // An empty match inside a `\r\n` line ending would split the ending.
    let wanted = |span: &Span<usize>| {
        !(span.is_empty()
            && text[..span.start].ends_with('\r')
            && text[span.start..].starts_with('\n'))
            && (!options.whole_word || at_word_boundaries(text, span))
            && (options.multiline || !text[span.clone()].contains('\n'))
    };
    let mut hits = Vec::new();
    match pattern {
        Compiled::Literal(literal) => hits.extend(literal_hits(file, literal, options, &lines)?),
        Compiled::Regex(regex) => {
            let template = options.regex_template(Groups::from_names(regex.capture_names()))?;
            for captures in regex.captures_iter(text) {
                let Some(whole) = captures.get(0) else {
                    continue;
                };
                let span = whole.start()..whole.end();
                if wanted(&span) {
                    let replacement = expand(&template, &captures, ending);
                    hits.push(lines.hit(text, span, replacement));
                }
            }
        }
        Compiled::Backtracking(regex) => {
            let template = options.regex_template(Groups::from_names(regex.capture_names()))?;
            for captures in regex.captures_iter(text) {
                let captures = captures.map_err(|_| backtrack_error(&file.path))?;
                let Some(whole) = captures.get(0) else {
                    continue;
                };
                let span = whole.start()..whole.end();
                if wanted(&span) {
                    let replacement = expand(&template, &captures, ending);
                    hits.push(lines.hit(text, span, replacement));
                }
            }
        }
        Compiled::Syntax(source) => {
            hits.extend(syntax_hits(ctx, file, source, options, &lines, ending)?);
        }
    }
    Ok(hits)
}

/// Matches of a literal in a file with their replacements: the literal is found with the whitespace and case options and the replacement keeps the form of the matched text.
///
/// # Errors
///
/// Returns an error when the search of the literal fails.
fn literal_hits(
    file: &TextFile,
    literal: &str,
    options: &Options,
    lines: &LineStarts,
) -> Result<Vec<Hit>> {
    let text = file.text.as_str();
    let matching = MatchOptions {
        whitespace: options.whitespace,
        case_sensitive: options.case_sensitive,
        whole_word: options.whole_word,
    };
    let found = fuzzy_match::find(text, literal, &matching)
        .map_err(|error| match_error(&error, &file.path))?;
    let adapter = Adapter::new(text, literal, options.whitespace);
    Ok(found
        .iter()
        .map(|found| {
            let replacement = adapter.adapt(found, &options.with);
            lines.hit(text, found.start..found.end, replacement)
        })
        .collect())
}

/// Matches of a syntax pattern in a file with their replacements, rendered from the template of the replacement in the line ending of the file.
///
/// # Errors
///
/// Returns an error when the language of the file has no grammar, the pattern does not compile or a replacement cannot be rendered.
fn syntax_hits(
    ctx: &ExecCtx,
    file: &TextFile,
    source: &str,
    options: &Options,
    lines: &LineStarts,
    ending: &str,
) -> Result<Vec<Hit>> {
    let text = file.text.as_str();
    let (code, language) = grammar(
        ctx,
        &file.path,
        text.as_bytes(),
        "`mode: syntax`",
        "use `mode: literal` or `mode: regex`",
    )?;
    let compiled = code.compile_pattern(source, &language)?;
    let mut hits = Vec::new();
    for found in code.syntax_search(text.as_bytes(), compiled.as_ref())? {
        let (Ok(start), Ok(end)) = (
            usize::try_from(found.span.bytes.start),
            usize::try_from(found.span.bytes.end),
        ) else {
            continue;
        };
        if start > end || text.get(start..end).is_none() {
            continue;
        }
        let replacement = to_line_ending(&code.render_template(&found, &options.with)?, ending);
        hits.push(lines.hit(text, start..end, replacement));
    }
    Ok(hits)
}

/// Builds the error of a pattern that backtracks too much.
fn backtrack_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::Limit,
        format!(
            "the regular expression exceeded the backtracking limit in `{path}`: simplify the pattern"
        ),
    )
}

/// Code service and language of a file, for `what`, which needs the syntax
/// of the file.
fn grammar<'c>(
    ctx: &'c ExecCtx,
    path: &AbsPath,
    bytes: &[u8],
    what: &str,
    fix: &str,
) -> Result<(&'c dyn CodeService, LanguageId)> {
    let unsupported = || {
        Error::new(
            ErrorCode::UnsupportedLanguage,
            format!("{what} needs a grammar for `{path}` and none applies: {fix}"),
        )
        .with_detail("path", Json::from(path.to_language_string()))
    };
    let code = ctx.code().ok_or_else(unsupported)?;
    let language = code
        .language_of(Some(path.as_path()), bytes)
        .ok_or_else(unsupported)?;
    Ok((code, language))
}

/// Hits that start in the part of the source code that `scope` selects.
fn in_scope(ctx: &ExecCtx, file: &TextFile, hits: Vec<Hit>, scope: Scope) -> Result<Vec<Hit>> {
    if scope == Scope::Any || hits.is_empty() {
        return Ok(hits);
    }
    let bytes = file.text.as_bytes();
    let (code, language) = grammar(
        ctx,
        &file.path,
        bytes,
        &format!("`scope: {}`", scope.as_str()),
        "use `scope: any`",
    )?;
    let spans = code.classify_spans(bytes, &language)?;
    Ok(hits
        .into_iter()
        .filter(|hit| {
            let offset = count_u64(hit.start);
            let class = spans
                .iter()
                .find(|span| span.bytes.contains(offset))
                .map(|span| span.class);
            scope.accepts(class)
        })
        .collect())
}

/// Groups of an input match: group 0 is the matched text, the numbered
/// groups follow, then the named groups in their order.
///
/// The `groups` of a `match` record already start with the whole match, as
/// `search` writes them, so `$n` is `groups[n]` and the whole match is
/// taken from `text`.
struct RecordCaptures<'r> {
    whole: &'r str,
    numbered: Vec<Option<&'r str>>,
    named: Vec<(&'r str, Option<&'r str>)>,
}

impl<'r> RecordCaptures<'r> {
    /// Creates the capture source of the match.
    fn new(found: &'r record::Match) -> Self {
        Self {
            whole: &found.text,
            numbered: found
                .groups
                .iter()
                .flatten()
                .skip(1)
                .map(Option::as_deref)
                .collect(),
            named: found
                .named
                .iter()
                .flat_map(|named| named.iter())
                .map(|(name, text)| (name.as_str(), text.as_deref()))
                .collect(),
        }
    }

    /// Returns the groups of the captures.
    fn groups(&self) -> Groups {
        Groups::from_names(
            std::iter::once(None)
                .chain(self.numbered.iter().map(|_| None))
                .chain(self.named.iter().map(|(name, _)| Some(*name))),
        )
    }
}

impl CaptureSource for RecordCaptures<'_> {
    /// Returns the text of the group at the index.
    fn group(&self, index: usize) -> Option<&str> {
        let numbered = self.numbered.len();
        match index {
            0 => Some(self.whole),
            _ if index <= numbered => self.numbered.get(index - 1).copied().flatten(),
            _ => self
                .named
                .get(index - numbered - 1)
                .and_then(|(_, text)| *text),
        }
    }
}

/// Hits of the input matches of one file, in text order.
fn input_hits(file: &TextFile, records: &[record::Match], options: &Options) -> Result<Vec<Hit>> {
    let text = file.text.as_str();
    let lines = LineStarts::new(text);
    let ending = line_ending_of(text);
    let mut hits = Vec::with_capacity(records.len());
    for found in records {
        let start = usize::try_from(found.no)
            .ok()
            .zip(usize::try_from(found.column).ok())
            .and_then(|(line, column)| lines.offset(text, line, column))
            .filter(|start| text[*start..].starts_with(found.text.as_str()))
            .ok_or_else(|| moved_match(&file.path, found))?;
        let captures = RecordCaptures::new(found);
        let template = if options.template {
            Template::parse(&options.with, &captures.groups())
                .map_err(|error| template_error(&error))?
        } else {
            Template::literal(&options.with)
        };
        let replacement = expand(&template, &captures, ending);
        hits.push(lines.hit(text, start..start + found.text.len(), replacement));
    }
    hits.sort_by_key(|hit| hit.start);
    hits.dedup_by_key(|hit| hit.start);
    Ok(hits)
}

/// Builds the error of a match that moved.
fn moved_match(path: &AbsPath, found: &record::Match) -> Error {
    Error::new(
        ErrorCode::Stale,
        format!(
            "the match at line {} column {} is no longer in `{path}`: search the file again",
            found.no, found.column
        ),
    )
    .with_detail("path", Json::from(path.to_language_string()))
    .with_found(found.text.clone())
}

/// Replaces the hits in order and returns the new text, the spans of the
/// replacements in it and the number of replacements; a hit that overlaps
/// an earlier one is left out.
fn splice(text: &str, hits: &[Hit]) -> (String, Vec<Span<usize>>, usize) {
    let mut out = String::with_capacity(text.len());
    let mut spans = Vec::with_capacity(hits.len());
    let mut cursor = 0;
    for hit in hits {
        if hit.start < cursor {
            continue;
        }
        out.push_str(&text[cursor..hit.start]);
        let start = out.len();
        out.push_str(&hit.replacement);
        spans.push(start..out.len());
        cursor = hit.end;
    }
    out.push_str(&text[cursor..]);
    let count = spans.len();
    (out, spans, count)
}

/// Reports whether the name is an identifier.
fn is_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && characters.all(is_word)
}

/// Lines, from 1, of the occurrences of `names` in `text` outside the
/// replacements: symbolic references of the code service when it knows the
/// language and the name is an identifier, whole words otherwise.
fn left_references(
    ctx: &ExecCtx,
    path: &AbsPath,
    text: &str,
    replaced: &[Span<usize>],
    names: &[String],
) -> Vec<usize> {
    let lines = LineStarts::new(text);
    let syntax = ctx.code().and_then(|code| {
        code.language_of(Some(path.as_path()), text.as_bytes())
            .map(|language| (code, language))
    });
    let words = MatchOptions {
        whitespace: Whitespace::Exact,
        case_sensitive: true,
        whole_word: true,
    };
    let mut found = Vec::new();
    for name in names {
        let symbolic = syntax
            .as_ref()
            .filter(|_| is_identifier(name))
            .and_then(|(code, language)| code.references(text.as_bytes(), language, name).ok());
        let starts: Vec<usize> = match symbolic {
            Some(references) => references
                .iter()
                .filter_map(|reference| usize::try_from(reference.span.bytes.start).ok())
                .collect(),
            None => fuzzy_match::find(text, name, &words)
                .map(|matches| matches.iter().map(|found| found.start).collect())
                .unwrap_or_default(),
        };
        found.extend(
            starts
                .into_iter()
                .filter(|start| !replaced.iter().any(|span| span.contains(start)))
                .map(|start| lines.line_of(start)),
        );
    }
    found.sort_unstable();
    found
}

/// Replaced texts searched for by `check_references`: the literal pattern
/// and the distinct texts of the hits, single lines only.
fn reference_names(options: &Options, text: &str, hits: &[Hit]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let candidates = options
        .literal()
        .into_iter()
        .chain(hits.iter().map(|hit| &text[hit.start..hit.end]));
    for candidate in candidates {
        let name = candidate.trim();
        if names.len() < NAMES_MAX
            && !name.is_empty()
            && !name.contains('\n')
            && !names.iter().any(|known| known == name)
        {
            names.push(name.to_owned());
        }
    }
    names
}

/// State of one call while its files are planned.
struct Run<'o> {
    options: &'o Options,
    targets: usize,
    found: usize,
    replaced: usize,
    files: u64,
    /// Path of the file read last; the path a call with one target names
    /// when nothing matched.
    last_read: Option<AbsPath>,
    binary_skipped: u64,
    candidates: Vec<String>,
    references: Vec<String>,
    references_count: u64,
    nearest: Vec<String>,
    edits: Vec<FileEdit>,
    notable: Vec<NotableEntry>,
}

impl<'o> Run<'o> {
    /// Creates the planner of the options for the number of targets.
    fn new(options: &'o Options, targets: usize) -> Self {
        Self {
            options,
            targets,
            found: 0,
            replaced: 0,
            files: 0,
            last_read: None,
            binary_skipped: 0,
            candidates: Vec::new(),
            references: Vec::new(),
            references_count: 0,
            nearest: Vec::new(),
            edits: Vec::new(),
            notable: Vec::new(),
        }
    }

    /// Reads a target as text; `None` for a binary file that is skipped.
    fn read(&mut self, ctx: &ExecCtx, target: &Target) -> Result<Option<TextFile>> {
        match read_text(ctx, &target.path, EncodingParam::Auto) {
            Ok(file) => Ok(Some(file)),
            Err(error) if error.code() == ErrorCode::Binary => {
                match (self.options.binary, target.origin) {
                    (Binary::Text, _) => {
                        // A binary file changed as text is reported, since
                        // the change may break the format of the file.
                        self.notable
                            .push(at_path(Notable::BinaryTarget, &target.path));
                        read_text(ctx, &target.path, EncodingParam::Codec(Codec::Windows1252))
                            .map(Some)
                    }
                    (Binary::Skip, Origin::Named) => {
                        self.notable
                            .push(at_path(Notable::BinaryTarget, &target.path));
                        Ok(None)
                    }
                    (Binary::Skip, Origin::Walked) => {
                        self.binary_skipped += 1;
                        Ok(None)
                    }
                    (Binary::Skip, Origin::Record) => Err(error),
                }
            }
            Err(error) => Err(error),
        }
    }

    /// Reads the file of a target, checks the expectations of the call and of the record, finds the hits of the pattern, notes the nearest excerpts and the candidates and plans the replacement of the selected hits.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read, an expectation does not hold or the pattern cannot be applied.
    fn file(&mut self, ctx: &ExecCtx, target: &Target, if_match: Option<&IfMatch>) -> Result<()> {
        let Some(file) = self.read(ctx, target)? else {
            return Ok(());
        };
        self.files += 1;
        self.last_read = Some(file.path.clone());
        if let Some(if_match) = if_match {
            check_expectation(
                &target.path,
                &Observed::Present(file.entry.clone(), Some(file.hash)),
                if_match.expected(&target.path),
            )?;
        }
        if let Some(etag) = &target.etag {
            check_record_etag(&file, etag)?;
        }
        let hits = self.hits_of(ctx, &file, target)?;
        self.found += hits.len();
        self.note_nearest_and_candidates(&file, &hits);
        let selected: Vec<Hit> = match self.options.occurrence {
            None => hits,
            Some(occurrence) => hits
                .into_iter()
                .skip(occurrence.get() - 1)
                .take(1)
                .collect(),
        };
        let names = if self.options.check_references {
            reference_names(self.options, &file.text, &selected)
        } else {
            Vec::new()
        };
        if selected.is_empty() {
            self.count_references(ctx, &file.path, &file.text, &[], &names);
            return Ok(());
        }
        let (text, spans, count) = splice(&file.text, &selected);
        self.replaced += count;
        self.count_references(ctx, &file.path, &text, &spans, &names);
        self.edits.push(FileEdit {
            file,
            text,
            replacements: Some(count_u64(count)),
        });
        Ok(())
    }

    /// The hits of the work of a target in a file: the matches of the pattern inside the region, limited to the scope, or the matches that the input records carry.
    ///
    /// # Errors
    ///
    /// Returns an error when the pattern is missing, the search fails or the input matches do not fit the file.
    fn hits_of(&self, ctx: &ExecCtx, file: &TextFile, target: &Target) -> Result<Vec<Hit>> {
        match &target.work {
            Work::Pattern(region) => {
                let pattern = self
                    .options
                    .pattern
                    .as_ref()
                    .ok_or_else(|| missing_param(COMMAND, PATTERN))?;
                let hits = region.keep(locate(ctx, file, pattern, self.options)?);
                in_scope(ctx, file, hits, self.options.scope)
            }
            Work::Matches(records) => input_hits(file, records, self.options),
        }
    }

    /// Keeps the nearest excerpts of a literal that matched nothing, when a missing match is an error, and the first lines of the matches as candidates for the report.
    fn note_nearest_and_candidates(&mut self, file: &TextFile, hits: &[Hit]) {
        if self.options.on_missing == OnMissing::Error
            && self.nearest.is_empty()
            && hits.is_empty()
            && let Some(literal) = self.options.literal()
        {
            self.nearest = fuzzy_match::nearest(&file.text, literal)
                .iter()
                .map(|excerpt| format!("{}:{}: {}", file.path, excerpt.line, excerpt.text))
                .collect();
        }
        let lines = LineStarts::new(&file.text);
        for hit in hits
            .iter()
            .take(CANDIDATES_SHOWN.saturating_sub(self.candidates.len()))
        {
            self.candidates.push(format!(
                "{}:{}:{}: {}",
                file.path,
                hit.line,
                hit.column,
                lines.excerpt(&file.text, hit.line)
            ));
        }
    }

    /// Counts the references to the path.
    fn count_references(
        &mut self,
        ctx: &ExecCtx,
        path: &AbsPath,
        text: &str,
        replaced: &[Span<usize>],
        names: &[String],
    ) {
        if names.is_empty() {
            return;
        }
        let lines = left_references(ctx, path, text, replaced, names);
        self.references_count += count_u64(lines.len());
        for line in lines {
            if self.references.len() < REFERENCES_SHOWN {
                self.references.push(format!("{path}:{line}"));
            }
        }
    }

    /// Finishes the planning and returns the effect plan.
    fn finish(mut self, ctx: &ExecCtx) -> Result<EffectPlan> {
        let options = self.options;
        if self.found == 0 && options.on_missing == OnMissing::Error {
            return Err(self.no_match());
        }
        if let Some(expected) = options.expect
            && !expected.contains(i64::try_from(self.found).unwrap_or(i64::MAX))
        {
            let mut error = Error::new(
                ErrorCode::Assert,
                format!(
                    "the pattern occurs {} times, expected {expected}: extend the pattern, set `{OCCURRENCE}` or change `{EXPECT}`",
                    self.found
                ),
            )
            .with_expected(Json::from(expected.to_string()))
            .with_actual(Json::from(self.found));
            for candidate in &self.candidates {
                error = error.with_sample(candidate.clone());
            }
            return Err(error);
        }
        if self.replaced == 0 {
            if options.on_missing == OnMissing::Error {
                return Err(self.occurrence_missing());
            }
            self.notable.push(match &self.last_read {
                Some(path) if self.targets == 1 => at_path(Notable::NothingMatched, path),
                _ => counted(Notable::NothingMatched, self.files),
            });
        }
        if self.binary_skipped > 0 {
            self.notable
                .push(counted(Notable::BinarySkipped, self.binary_skipped));
        }
        if options.expect.is_none() {
            self.note_unchecked_count();
        }
        if self.references_count > 0 {
            self.notable.push(NotableEntry {
                count: Some(self.references_count),
                detail: Some(self.references.join(", ")),
                ..NotableEntry::new(Notable::ReferencesLeft)
            });
        }
        effect_plan(ctx, COMMAND, options.validate, self.edits, self.notable)
    }

    /// Notes that a file received several replacements although `expect` did
    /// not require their number: the call replaces every match by default. One
    /// replacement in each of several files is not noted, since no file holds
    /// more than the one match the call named.
    fn note_unchecked_count(&mut self) {
        let changed: Vec<&FileEdit> = self
            .edits
            .iter()
            .filter(|edit| edit.text != edit.file.text)
            .collect();
        let total: u64 = changed.iter().filter_map(|edit| edit.replacements).sum();
        let several_in_a_file = changed
            .iter()
            .any(|edit| edit.replacements.is_some_and(|count| count > 1));
        if several_in_a_file {
            let path = match changed.as_slice() {
                [only] => Some(&only.file.path),
                _ => None,
            };
            let entry = replaced_without_expect(path, total, count_u64(changed.len()));
            self.notable.push(entry);
        }
    }

    /// Builds the error of a search that matched nothing.
    fn no_match(&self) -> Error {
        let message = if self.targets == 0 {
            format!(
                "nothing reached `{COMMAND}`: the input is empty or `in` holds no matching files"
            )
        } else {
            format!(
                "the pattern does not occur in {} of `{IN}`: read the current text and give an existing fragment",
                files_text(self.files)
            )
        };
        let mut error = Error::new(ErrorCode::NoMatch, message).with_actual(Json::from(0));
        for nearest in &self.nearest {
            error = error.with_sample(nearest.clone());
        }
        error
    }

    /// Builds the error of an occurrence that does not exist.
    fn occurrence_missing(&self) -> Error {
        let occurrence = self.options.occurrence.map_or(1, NonZeroUsize::get);
        let mut error = Error::new(
            ErrorCode::OutOfRange,
            format!(
                "occurrence {occurrence} does not exist in any file, the pattern occurs {} times: give a smaller `{OCCURRENCE}`",
                self.found
            ),
        )
        .with_expected(Json::from(occurrence))
        .with_actual(Json::from(self.found));
        for candidate in &self.candidates {
            error = error.with_sample(candidate.clone());
        }
        error
    }
}

/// Returns the phrase that names the number of files.
fn files_text(count: u64) -> String {
    if count == 1 {
        "the file".to_owned()
    } else {
        format!("the {count} files")
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
