// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::commands::edit
// Responsibility:   The `code.edit` stage: a change of a definition named by its symbol.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `code.edit` stage: a change of a definition named by its symbol.
//!
//! The stage finds the one definition the symbol names by syntax analysis and
//! changes it by an action: the body is replaced and the signature kept
//! (`replace_body`), the whole definition is replaced (`replace`) or removed
//! (`remove`), text is inserted before or after it (`insert_before`,
//! `insert_after`) or a member is added at the end of its body
//! (`add_member`). The new text is indented as its surroundings are, and a
//! blank line separates inserted definitions.
//!
//! A symbol that names no definition fails with `E_SYMBOL_NOT_FOUND` and the
//! closest names. A symbol that names several fails with `E_AMBIGUOUS`; every
//! candidate is a complete call that names its definition by `line`. A change
//! that adds a syntax error is not written: the plan fails with
//! `E_ROLLED_BACK` and the position of the first new error.
//!
//! The file is written through the transaction of the executor as `edit`
//! writes it: the file is declared with the entity tag it was read with, so
//! that one log operation holds the change, one `undo` restores it, the
//! preview shows it, `if_match` guards it and a file changed after it was read
//! fails with `E_STALE`. The effect lists the lines of the definition before
//! and after the change in its `summary`, and the change carries the
//! difference with its line numbers.

use std::path::Path;

use indexmap::IndexMap;
use nurt_contracts::error::{Candidate, Error, ErrorCode, Location, Result};
use nurt_contracts::fs::{AbsPath, Etag, EtagExpectation};
use nurt_contracts::log::{
    Expect, Mutation, MutationTx, TargetAction, TargetIndex, TargetPath, TargetSpec,
};
use nurt_contracts::record::{Effect, EffectStatus, Hunk, NO_NEWLINE_MARKER};
use nurt_contracts::report::{Change, ChangeAction, Notable, NotableEntry};
use nurt_contracts::services::{IssueSeverity, LanguageId, SymbolInfo, SymbolKind, SyntaxIssue};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, Event, ExecCtx, InputKinds,
    LogEvent, LogLevel, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
    StaticInfo,
};
use nurt_contracts::value::{Fields, Record, RecordKind, Size, Value};
use serde_json::Value as Json;

use crate::commands::definition::shared;
use crate::definitions::{BodyParts, Wanted, body_parts, closest_names, container_body_parts};
use crate::index::read_source;
use crate::registry::{ParsedSource, Registry};
use crate::symbols::extract;
use crate::symbols::parse_kind;
use crate::syntax_check::check_syntax;

const COMMAND: &str = "code.edit";

/// Values of `action`.
const ACTIONS: [&str; 6] = [
    "replace_body",
    "replace",
    "insert_before",
    "insert_after",
    "add_member",
    "remove",
];

/// Most candidates listed by an ambiguity error.
const CANDIDATES: usize = 8;
/// Number of new syntax errors listed in a rejection.
const ISSUES_SHOWN: usize = 8;
/// Lines of context around the changed lines of the difference.
const DIFF_CONTEXT: usize = 3;
/// Indentation unit of a file that has no indented line.
const DEFAULT_UNIT: &str = "    ";

/// Implementation of `code.edit`.
///
/// ```
/// use nurt_code::commands::edit::CodeEdit;
/// use nurt_contracts::stage::StageImpl;
///
/// let stage = CodeEdit::new();
/// assert_eq!(stage.descriptor().command, "code.edit");
/// assert!(stage.as_effect().is_some());
/// ```
pub struct CodeEdit {
    registry: &'static Registry,
}

impl CodeEdit {
    /// Stage over the built-in grammars.
    #[must_use]
    pub fn new() -> Self {
        Self {
            registry: Registry::builtin(),
        }
    }
}

impl Default for CodeEdit {
    /// Returns the default plan of the edit.
    fn default() -> Self {
        Self::new()
    }
}

/// What the command does to the definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    ReplaceBody,
    Replace,
    InsertBefore,
    InsertAfter,
    AddMember,
    Remove,
}

impl Action {
    /// Parses the edit operation from the name.
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "replace_body" => Self::ReplaceBody,
            "replace" => Self::Replace,
            "insert_before" => Self::InsertBefore,
            "insert_after" => Self::InsertAfter,
            "add_member" => Self::AddMember,
            "remove" => Self::Remove,
            _ => return None,
        })
    }

    /// Returns the name of the edit operation.
    fn name(self) -> &'static str {
        match self {
            Self::ReplaceBody => "replace_body",
            Self::Replace => "replace",
            Self::InsertBefore => "insert_before",
            Self::InsertAfter => "insert_after",
            Self::AddMember => "add_member",
            Self::Remove => "remove",
        }
    }

    /// Returns whether the operation takes the text.
    fn takes_text(self) -> bool {
        self != Self::Remove
    }
}

/// Value of `validate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Validate {
    Off,
    Warn,
    Reject,
}

/// Parameters of one call.
struct Options {
    symbol: String,
    action: Action,
    with: Option<String>,
    kind: Option<SymbolKind>,
    kind_text: Option<String>,
    line: Option<u32>,
    validate: Validate,
    if_match: Option<String>,
}

impl Options {
    /// Parses the edit request from the arguments.
    fn parse(args: &BoundArgs) -> Result<Self> {
        let symbol = args
            .text("symbol")?
            .map(str::to_owned)
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| missing("symbol"))?;
        let action_name = match args.value("action") {
            Some(Value::Enum(text) | Value::Text(text)) => text.clone(),
            None | Some(Value::Null) => return Err(missing("action")),
            Some(_) => return Err(type_error("action", "a value of the enumeration")),
        };
        let action = Action::parse(&action_name).ok_or_else(|| {
            Error::new(
                ErrorCode::UnknownValue,
                format!(
                    "`{action_name}` is not an action of `{COMMAND}`: use one of {}",
                    ACTIONS.join(", ")
                ),
            )
            .with_found(action_name.clone())
            .with_expected(serde_json::json!(ACTIONS))
        })?;
        let with = match args.value("with") {
            None | Some(Value::Null) => None,
            Some(Value::Text(text)) => Some(text.clone()),
            Some(_) => return Err(type_error("with", "a text")),
        };
        match (action.takes_text(), &with) {
            (true, None) => {
                return Err(Error::new(
                    ErrorCode::MissingParam,
                    format!(
                        "`action: {}` needs `with`: the new text of the definition",
                        action.name()
                    ),
                ));
            }
            (false, Some(_)) => {
                return Err(Error::new(
                    ErrorCode::ParamConflict,
                    "`action: remove` takes no `with`; to replace the definition use `action: replace`",
                ));
            }
            _ => {}
        }
        let (kind, kind_text) = kind_param(args)?;
        let line = match args.int("line")? {
            None => None,
            Some(line) => Some(
                u32::try_from(line)
                    .ok()
                    .filter(|line| *line >= 1)
                    .ok_or_else(|| {
                        Error::new(
                            ErrorCode::InvalidValue,
                            "`line` counts from 1; give a positive number",
                        )
                    })?,
            ),
        };
        Ok(Self {
            symbol,
            action,
            with,
            kind,
            kind_text,
            line,
            validate: validate_param(args)?,
            if_match: args.text("if_match")?.map(str::to_owned),
        })
    }
}

/// Returns the kind of the symbol from the arguments.
fn kind_param(args: &BoundArgs) -> Result<(Option<SymbolKind>, Option<String>)> {
    match args.value("kind") {
        None | Some(Value::Null) => Ok((None, None)),
        Some(Value::Enum(text) | Value::Text(text)) if text == "any" => Ok((None, None)),
        Some(Value::Enum(text) | Value::Text(text)) => parse_kind(text)
            .map(|kind| (Some(kind), Some(text.clone())))
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    format!(
                        "unknown symbol kind `{text}`; use a kind listed by the catalog or any"
                    ),
                )
            }),
        Some(_) => Err(type_error("kind", "a value of the enumeration")),
    }
}

/// Returns the validation mode from the arguments.
fn validate_param(args: &BoundArgs) -> Result<Validate> {
    match args.value("validate") {
        None | Some(Value::Null) => Ok(Validate::Reject),
        Some(Value::Enum(text) | Value::Text(text)) => match text.as_str() {
            "off" => Ok(Validate::Off),
            "warn" => Ok(Validate::Warn),
            "reject" => Ok(Validate::Reject),
            other => Err(Error::new(
                ErrorCode::UnknownValue,
                format!("`{other}` is not a value of `validate`: use one of off, warn, reject"),
            )
            .with_found(other)
            .with_expected(serde_json::json!(["off", "warn", "reject"]))),
        },
        Some(_) => Err(type_error("validate", "a value of the enumeration")),
    }
}

/// Builds the error for the missing argument.
fn missing(name: &str) -> Error {
    Error::new(
        ErrorCode::MissingParam,
        format!("`{COMMAND}` needs a value for `{name}`"),
    )
}

/// Builds the error for the argument of the wrong type.
fn type_error(name: &str, expected: &str) -> Error {
    Error::new(
        ErrorCode::Type,
        format!("`{COMMAND}` expects {expected} for `{name}`"),
    )
}

/// Private state of a planned change.
struct PlannedEdit {
    spec: TargetSpec,
    bytes: Vec<u8>,
    changed: bool,
    summary: IndexMap<String, u64>,
}

impl StageImpl for CodeEdit {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        if args.value("action").is_some() {
            Options::parse(args)?;
        }
        let mut info = StaticInfo::default();
        if let Some(path) = args.value("path").and_then(Value::as_str) {
            info.paths.push(path.to_owned());
        }
        Ok(info)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for CodeEdit {
    /// Plans the edit for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let options = Options::parse(args)?;
        let text = shared::path_arg(args, "path")?.ok_or_else(|| missing("path"))?;
        let path = shared::resolve_path(ctx, &text)?;
        let source = read_source(ctx, &path)?;
        let tag = Etag {
            size: source.size,
            modified_ns: source.modified_ns,
            file_id: source.file_id,
            hash: Some(source.etag),
        };
        if let Some(expected) = &options.if_match {
            check_if_match(&path, &tag, expected)?;
        }
        let old_len = source.size;
        let text = String::from_utf8(source.bytes).map_err(|_| {
            Error::new(
                ErrorCode::Encoding,
                format!(
                    "{} is not UTF-8 text; change it with `edit`, which keeps other encodings",
                    path.display()
                ),
            )
        })?;
        let language = self
            .registry
            .detect(Some(&path), text.as_bytes())
            .ok_or_else(|| unsupported(self.registry, &path))?;
        let parsed = self.registry.parse(&language, text.as_bytes())?;
        let symbols = extract(&parsed);
        let info = locate(&symbols, &path, &options)?;
        let mut edited = Edited::make(&parsed, &symbols, &text, &info, &options)?;
        if uniformly_crlf(&text) {
            edited.text = edited.text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        let mut notable = Vec::new();
        self.check_syntax(ctx, &language, &path, &text, &edited.text, options.validate)?;
        let changed = edited.text != text;
        if !changed {
            let mut note = NotableEntry::new(Notable::Unchanged);
            note.path = Some(path.display().to_string());
            notable.push(note);
        }
        let absolute = AbsPath::new(path.clone())?;
        let shown = absolute.to_language_string();
        let mut summary: IndexMap<String, u64> = IndexMap::new();
        summary.insert("before_first".to_owned(), edited.before.0);
        summary.insert("before_last".to_owned(), edited.before.1);
        if let Some((first, last)) = edited.after {
            summary.insert("after_first".to_owned(), first);
            summary.insert("after_last".to_owned(), last);
        }
        let mut change = Change::new(shown.clone(), ChangeAction::Modify);
        change.size_before = Some(Size::from_bytes(old_len));
        change.size_after = Some(Size::from_bytes(
            u64::try_from(edited.text.len()).unwrap_or(u64::MAX),
        ));
        change.replacements = Some(1);
        if let Some((hunk, added, removed)) = difference(&shown, &text, &edited.text) {
            change.added = Some(added);
            change.removed = Some(removed);
            change.diff = Some(vec![hunk]);
        }
        let mut preview = Fields::new();
        preview.insert("symbol".to_owned(), Value::Text(qualified(&info)));
        preview.insert(
            "action".to_owned(),
            Value::Enum(options.action.name().to_owned()),
        );
        preview.insert("language".to_owned(), Value::Text(language.to_string()));
        preview.insert("before".to_owned(), Value::Text(range_text(edited.before)));
        if let Some(after) = edited.after {
            preview.insert("after".to_owned(), Value::Text(range_text(after)));
        }
        let planned = PlannedEdit {
            spec: TargetSpec {
                path: TargetPath::Fs(absolute),
                action: TargetAction::Modify,
                expect: Expect::Etag(tag),
                size_hint: Some(old_len),
            },
            bytes: edited.text.into_bytes(),
            changed,
            summary,
        };
        let mut plan = EffectPlan::new();
        if changed {
            plan.changes = vec![change];
        }
        plan.preview = vec![Record {
            kind: RecordKind::Map,
            fields: preview,
        }];
        plan.notable = notable;
        Ok(plan.with_state(planned))
    }

    /// Applies the planned edit.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let planned: PlannedEdit = plan.take_state().ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                "the plan of `code.edit` carries no change; compute the plan again",
            )
        })?;
        if planned.changed {
            ctx.checkpoint()?;
            // In a block the transaction already holds the targets of the
            // earlier steps, so the target is addressed by the index it got.
            let kept = tx.preserve(std::slice::from_ref(&planned.spec))?;
            let index = kept
                .first()
                .map_or(TargetIndex(0), |preserved| preserved.index);
            tx.apply(index, Mutation::WriteBytes(planned.bytes))?;
        }
        let changes = plan.changes;
        let effect = Effect {
            status: EffectStatus::Ok,
            kind: COMMAND.to_owned(),
            targets: Some(u64::from(planned.changed)),
            summary: Some(planned.summary),
            changes: Some(changes.clone()),
            notable: (!plan.notable.is_empty()).then(|| {
                plan.notable
                    .iter()
                    .map(|entry| entry.code.as_str().to_owned())
                    .collect()
            }),
            ..Effect::default()
        };
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(
            Record::from(effect),
        )));
        outcome.changes = changes;
        outcome.notable = plan.notable;
        Ok(outcome)
    }
}

impl CodeEdit {
    /// Rejects, or reports, the syntax errors that the change adds.
    fn check_syntax(
        &self,
        ctx: &ExecCtx,
        language: &LanguageId,
        path: &Path,
        before: &str,
        after: &str,
        mode: Validate,
    ) -> Result<()> {
        if mode == Validate::Off {
            return Ok(());
        }
        let old = check_syntax(self.registry, before.as_bytes(), language).unwrap_or_default();
        let new = check_syntax(self.registry, after.as_bytes(), language).unwrap_or_default();
        let found = added(&old, new);
        if found.is_empty() {
            return Ok(());
        }
        if mode == Validate::Reject {
            return Err(rejection(path, language, &found).with_effect_applied(false));
        }
        let lines: Vec<String> = found
            .iter()
            .take(ISSUES_SHOWN)
            .map(|issue| issue_line(path, language, issue))
            .collect();
        ctx.emit(Event::Log(LogEvent {
            level: LogLevel::Warn,
            message: format!(
                "the change adds {} to `{}`: {}",
                error_count(found.len()),
                path.display(),
                lines.join("; ")
            ),
            source: Some(COMMAND.to_owned()),
        }));
        Ok(())
    }
}

/// Errors of `after` without a counterpart of the same kind and message in
/// `before`; every error of `before` is the counterpart of one error only.
fn added(before: &[SyntaxIssue], after: Vec<SyntaxIssue>) -> Vec<SyntaxIssue> {
    let is_error = |issue: &SyntaxIssue| matches!(issue.severity, IssueSeverity::Error);
    let mut known: Vec<&SyntaxIssue> = before.iter().filter(|issue| is_error(issue)).collect();
    let mut new = Vec::new();
    for issue in after.into_iter().filter(|issue| is_error(issue)) {
        let counterpart = known
            .iter()
            .position(|old| old.kind == issue.kind && old.message == issue.message);
        match counterpart {
            Some(index) => {
                known.swap_remove(index);
            }
            None => new.push(issue),
        }
    }
    new
}

/// Returns the text of the number of the syntax errors.
fn error_count(count: usize) -> String {
    if count == 1 {
        "1 syntax error".to_owned()
    } else {
        format!("{count} syntax errors")
    }
}

/// Returns the line that describes the syntax issue.
fn issue_line(path: &Path, language: &LanguageId, issue: &SyntaxIssue) -> String {
    format!(
        "{}:{}:{} {} [{language}]",
        path.display(),
        issue.span.start.line,
        issue.span.start.column,
        issue.message
    )
}

/// `E_ROLLED_BACK` for a change that adds syntax errors; the cause is the
/// first of them with its position.
fn rejection(path: &Path, language: &LanguageId, found: &[SyntaxIssue]) -> Error {
    let mut error = Error::new(
        ErrorCode::RolledBack,
        format!(
            "the change adds {} to `{}` and was not written: correct the new text or pass `validate: warn`",
            error_count(found.len()),
            path.display()
        ),
    )
    .with_problem("validate_failed")
    .with_detail("path", Json::from(path.display().to_string()))
    .with_detail("checker", Json::from(language.to_string()))
    .with_actual(serde_json::json!(found.len()));
    for issue in found.iter().take(ISSUES_SHOWN) {
        error = error.with_sample(issue_line(path, language, issue));
    }
    if let Some(first) = found.first() {
        error = error.with_cause(
            Error::new(ErrorCode::DocParse, first.message.clone()).with_location(Location {
                path: path.display().to_string(),
                line: Some(u64::from(first.span.start.line)),
                column: Some(u64::from(first.span.start.column)),
                end_line: Some(u64::from(first.span.end.line)),
                end_column: Some(u64::from(first.span.end.column)),
                byte: Some(first.span.bytes.start),
            }),
        );
    }
    error
}

/// Checks `if_match` against the tag of the file as read. The text is an
/// entity tag as `read` and `info` write it, or `sha256:<hex>`.
fn check_if_match(path: &Path, actual: &Etag, expected: &str) -> Result<()> {
    let wanted = EtagExpectation::parse(expected).ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidValue,
            format!(
                "`{expected}` is not an etag: pass the `etag` field of a record read earlier, or `sha256:<hash>`"
            ),
        )
        .with_problem("etag_syntax")
        .with_found(expected)
    })?;
    if wanted.matches(actual) {
        return Ok(());
    }
    let current = wanted.render_actual(actual);
    Err(Error::new(
        ErrorCode::Stale,
        format!(
            "{} does not have the entity tag `{expected}`; read it again and give the new `etag`",
            path.display()
        ),
    )
    .with_found(path.display().to_string())
    .with_expected(Json::from(wanted.to_text()))
    .with_actual(Json::from(current)))
}

/// `E_UNSUPPORTED_LANGUAGE` with the languages that have a grammar.
fn unsupported(registry: &Registry, path: &Path) -> Error {
    let names: Vec<String> = registry
        .languages()
        .iter()
        .map(|language| language.id.to_string())
        .collect();
    Error::new(
        ErrorCode::UnsupportedLanguage,
        format!(
            "no grammar recognises `{}`; `{COMMAND}` supports {}",
            path.display(),
            names.join(", ")
        ),
    )
    .with_found(path.display().to_string())
    .with_expected(serde_json::json!(names))
}

/// Returns the qualified name of the symbol.
fn qualified(info: &SymbolInfo) -> String {
    match &info.container {
        Some(container) => format!("{container}.{}", info.name),
        None => info.name.clone(),
    }
}

/// Returns the text of the range of lines.
fn range_text((first, last): (u64, u64)) -> String {
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{last}")
    }
}

/// The one definition the symbol names.
fn locate(symbols: &[SymbolInfo], path: &Path, options: &Options) -> Result<SymbolInfo> {
    let wanted = Wanted::parse(&options.symbol);
    let mut found: Vec<&SymbolInfo> = symbols.iter().filter(|info| wanted.matches(info)).collect();
    if let Some(kind) = options.kind {
        found.retain(|info| info.kind == kind);
    }
    if let Some(line) = options.line {
        found.retain(|info| info.span.start.line == line || info.name_span.start.line == line);
    }
    match found.as_slice() {
        [only] => Ok((*only).clone()),
        [] => {
            let names = closest_names(&wanted, symbols.iter());
            let mut message = format!(
                "`{}` is not defined in `{}`",
                options.symbol,
                path.display()
            );
            if names.is_empty() {
                message.push_str("; list the symbols with `code.outline`");
            } else {
                message = format!("{message}; closest names: {}", names.join(", "));
            }
            let mut error =
                Error::new(ErrorCode::SymbolNotFound, message).with_found(options.symbol.clone());
            if !names.is_empty() {
                error = error.with_expected(serde_json::json!(names));
            }
            Err(error)
        }
        several => Err(ambiguous(path, options, several)),
    }
}

/// `E_AMBIGUOUS` whose candidates are the call repeated with the `line` of
/// each definition, and whose `fix` is the first of them.
fn ambiguous(path: &Path, options: &Options, found: &[&SymbolInfo]) -> Error {
    let mut error = Error::new(
        ErrorCode::Ambiguous,
        format!(
            "`{}` names {} definitions in `{}`: give the `line` of one of them or a qualified name",
            options.symbol,
            found.len(),
            path.display()
        ),
    )
    .with_found(options.symbol.clone());
    let mut first_program = None;
    for (rank, info) in found.iter().take(CANDIDATES).enumerate() {
        let mut program = format!(
            "{COMMAND} {} {} action: {}",
            quote(&path.display().to_string()),
            quote(&options.symbol),
            options.action.name()
        );
        if let Some(with) = &options.with {
            program = format!("{program} with: {}", quote(with));
        }
        if let Some(kind) = &options.kind_text {
            program = format!("{program} kind: {kind}");
        }
        program = format!("{program} line: {}", info.span.start.line);
        if first_program.is_none() {
            first_program = Some(program.clone());
        }
        error = error.with_candidate(Candidate {
            rank: u32::try_from(rank + 1).unwrap_or(u32::MAX),
            reference: None,
            program,
            why: Some(format!(
                "{} {} at line {}",
                crate::symbols::kind_name(info.kind),
                qualified(info),
                info.span.start.line
            )),
        });
    }
    match first_program {
        Some(program) => error.with_fix(program),
        None => error,
    }
}

/// Text in double quotes with the escapes of the language.
fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// New text of the file and the lines the change concerns.
struct Edited {
    text: String,
    /// First and last line of the definition (or of the removed lines) in the
    /// text before.
    before: (u64, u64),
    /// First and last line of the changed definition, or of the inserted
    /// text, in the text after; `None` for a removal.
    after: Option<(u64, u64)>,
}

impl Edited {
    /// Builds the edit of the symbol.
    fn make(
        parsed: &ParsedSource<'_>,
        symbols: &[SymbolInfo],
        text: &str,
        info: &SymbolInfo,
        options: &Options,
    ) -> Result<Self> {
        let start = to_index(info.span.bytes.start);
        let end = to_index(info.span.bytes.end).max(start).min(text.len());
        let indent = leading_space(text, start);
        let unit = indent_unit(text);
        let first = line_of(text, start);
        let last = line_of(text, end.saturating_sub(1).max(start));
        let with = options.with.as_deref().unwrap_or_default();
        match options.action {
            Action::Replace => {
                let block = reindent(with, &indent, false);
                let edited = splice(text, start, end, &block);
                Ok(Self {
                    after: Some((first, first + newlines(&block))),
                    text: edited,
                    before: (first, last),
                })
            }
            Action::InsertBefore => {
                let at = leading_start(text, start);
                let block = format!("{}\n\n", reindent(with, &indent, true));
                let inserted = splice(text, at, at, &block);
                let from = line_of(text, at);
                Ok(Self {
                    after: Some((from, from + newlines(&block).saturating_sub(2))),
                    text: inserted,
                    before: (first, last),
                })
            }
            Action::InsertAfter => {
                let at = after_range(text, end);
                let prefix = if at == text.len() && !text.ends_with('\n') {
                    "\n"
                } else {
                    ""
                };
                let block = reindent(with, &indent, true);
                let inserted = splice(text, at, at, &format!("{prefix}\n{block}\n"));
                let from = last + 2;
                Ok(Self {
                    after: Some((from, from + newlines(&block))),
                    text: inserted,
                    before: (first, last),
                })
            }
            Action::Remove => {
                let mut from = leading_start(text, start);
                let to = after_range(text, end);
                if blank_line_before(text, from) && (to >= text.len() || blank_line_at(text, to)) {
                    from = previous_line_start(text, from);
                }
                let removed = splice(text, from, to, "");
                Ok(Self {
                    after: None,
                    text: removed,
                    before: (line_of(text, from), last),
                })
            }
            Action::ReplaceBody => {
                let body = body_parts(parsed, info).ok_or_else(|| no_body(info))?;
                let edited = if body.braced {
                    let inner = reindent(with, &format!("{indent}{unit}"), true);
                    let block = if inner.is_empty() {
                        format!("{{\n{indent}}}")
                    } else {
                        format!("{{\n{inner}\n{indent}}}")
                    };
                    splice(text, body.start, body.end, &block)
                } else {
                    match leading_space_if_blank(text, body.start) {
                        Some(body_indent) => {
                            let from = line_start(text, body.start);
                            splice(text, from, body.end, &reindent(with, &body_indent, true))
                        }
                        None => {
                            let body_indent = format!("{indent}{unit}");
                            let block = format!("\n{}", reindent(with, &body_indent, true));
                            splice(text, body.start, body.end, &block)
                        }
                    }
                };
                Ok(Self::within(text, edited, first, last))
            }
            Action::AddMember => add_member(parsed, symbols, text, info, with, &indent, &unit),
        }
    }

    /// Change confined to the lines `first..=last` of the definition: the
    /// last line moves by the number of lines the change added.
    fn within(text: &str, edited: String, first: u64, last: u64) -> Self {
        let after_last = last
            .saturating_add(newlines(&edited))
            .saturating_sub(newlines(text))
            .max(first);
        Self {
            text: edited,
            before: (first, last),
            after: Some((first, after_last)),
        }
    }
}

/// Builds the error for the symbol without a body.
fn no_body(info: &SymbolInfo) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!(
            "`{}` has no body to change; use `action: replace` to change the whole definition",
            qualified(info)
        ),
    )
    .with_found(qualified(info))
}

/// Adds `with` at the end of the body of the definition, or, for a method
/// given to a Rust structure or enumeration, at the end of its `impl` block.
fn add_member(
    parsed: &ParsedSource<'_>,
    symbols: &[SymbolInfo],
    text: &str,
    info: &SymbolInfo,
    with: &str,
    indent: &str,
    unit: &str,
) -> Result<Edited> {
    let first = line_of(text, to_index(info.span.bytes.start));
    let last = line_of(text, to_index(info.span.bytes.end).saturating_sub(1));
    let into_impl = parsed.language.as_str() == "rust"
        && matches!(info.kind, SymbolKind::Struct | SymbolKind::Enum)
        && looks_like_function(with);
    let (body, scope_indent): (BodyParts, String) = if into_impl {
        let method = symbols
            .iter()
            .filter(|other| {
                matches!(other.kind, SymbolKind::Method | SymbolKind::Function)
                    && other.container.as_deref().is_some_and(|container| {
                        container.split(['<', ' ']).next() == Some(info.name.as_str())
                    })
            })
            .max_by_key(|other| other.span.bytes.start)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::NoMatch,
                    format!(
                        "`{}` has no `impl` block with methods in this file; add one with `action: insert_after`",
                        info.name
                    ),
                )
            })?;
        let body = container_body_parts(parsed, method).ok_or_else(|| no_body(info))?;
        let scope = leading_space(text, to_index(method.span.bytes.start));
        let outer = scope
            .strip_suffix(unit)
            .map_or_else(String::new, str::to_owned);
        (body, outer)
    } else {
        (
            body_parts(parsed, info).ok_or_else(|| no_body(info))?,
            indent.to_owned(),
        )
    };
    let multiline = with.trim_matches('\n').contains('\n');
    let edited = if body.braced {
        let inner_start = body.start + 1;
        let inner_end = body.end.saturating_sub(1).max(inner_start);
        let inner = &text[inner_start..inner_end];
        let member_indent =
            member_indent_of(inner).unwrap_or_else(|| format!("{scope_indent}{unit}"));
        let members = reindent(with, &member_indent, true);
        let empty = inner.trim().is_empty();
        let separator = if !empty && multiline { "\n\n" } else { "\n" };
        let from = if empty {
            inner_start
        } else {
            inner_start + inner.trim_end().len()
        };
        splice(
            text,
            from,
            inner_end,
            &format!("{separator}{members}\n{scope_indent}"),
        )
    } else {
        let member_indent = leading_space_if_blank(text, body.start)
            .unwrap_or_else(|| format!("{scope_indent}{unit}"));
        let members = reindent(with, &member_indent, true);
        let separator = if multiline { "\n\n" } else { "\n" };
        splice(text, body.end, body.end, &format!("{separator}{members}"))
    };
    Ok(Edited::within(text, edited, first, last))
}

/// Whether `text` starts a function item: optional visibility and qualifiers,
/// then `fn`.
fn looks_like_function(text: &str) -> bool {
    let mut rest = text.trim_start();
    loop {
        if let Some(after) = rest.strip_prefix("pub") {
            rest = after.trim_start();
            if let Some(restricted) = rest.strip_prefix('(')
                && let Some((_, after)) = restricted.split_once(')')
            {
                rest = after.trim_start();
            }
            continue;
        }
        let mut changed = false;
        for qualifier in ["const ", "async ", "unsafe ", "default "] {
            if let Some(after) = rest.strip_prefix(qualifier) {
                rest = after.trim_start();
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    rest.starts_with("fn ") || rest.starts_with("fn(")
}

/// Converts the value to an index.
fn to_index(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// Replaces the part of the text with the new text.
fn splice(text: &str, from: usize, to: usize, with: &str) -> String {
    let from = from.min(text.len());
    let to = to.clamp(from, text.len());
    let mut out = String::with_capacity(text.len() + with.len());
    out.push_str(&text[..from]);
    out.push_str(with);
    out.push_str(&text[to..]);
    out
}

/// Returns the number of the line breaks of the text.
fn newlines(text: &str) -> u64 {
    u64::try_from(text.matches('\n').count()).unwrap_or(u64::MAX)
}

/// Whether every line ending of the text is `\r\n`.
fn uniformly_crlf(text: &str) -> bool {
    let crlf = text.matches("\r\n").count();
    crlf > 0 && crlf == text.matches('\n').count()
}

/// Line of a byte offset, counted from 1.
fn line_of(text: &str, byte: usize) -> u64 {
    let byte = byte.min(text.len());
    1 + newlines(&text[..byte])
}

/// Returns the start of the line that contains the byte.
fn line_start(text: &str, byte: usize) -> usize {
    let byte = byte.min(text.len());
    text[..byte].rfind('\n').map_or(0, |at| at + 1)
}

/// Offset after the line ending of the line that holds `byte`, or the length
/// of the text for the last line.
fn after_line(text: &str, byte: usize) -> usize {
    let byte = byte.min(text.len());
    text[byte..]
        .find('\n')
        .map_or(text.len(), |at| byte + at + 1)
}

/// Offset after the line that ends a range that stops at `end`, exclusive: `end`
/// itself when the range includes its last line ending, else the offset after
/// the line that holds `end`. [`after_line`] would take the line below for a
/// range that ends at the start of a line.
fn after_range(text: &str, end: usize) -> usize {
    let end = end.min(text.len());
    if end > 0 && text.as_bytes().get(end - 1) == Some(&b'\n') {
        end
    } else {
        after_line(text, end)
    }
}

/// Whitespace the line that holds `byte` starts with.
fn leading_space(text: &str, byte: usize) -> String {
    let start = line_start(text, byte);
    text[start..]
        .chars()
        .take_while(|character| *character == ' ' || *character == '\t')
        .collect()
}

/// The whitespace before `byte` on its line when nothing else precedes it.
fn leading_space_if_blank(text: &str, byte: usize) -> Option<String> {
    let byte = byte.min(text.len());
    let before = &text[line_start(text, byte)..byte];
    before
        .chars()
        .all(|character| character == ' ' || character == '\t')
        .then(|| before.to_owned())
}

/// Indentation of the first non-blank line of the inside of a body that
/// starts after the line of the opening brace.
fn member_indent_of(inner: &str) -> Option<String> {
    let mut lines = inner.split('\n');
    lines.next();
    lines.find(|line| !line.trim().is_empty()).map(|line| {
        line.chars()
            .take_while(|character| *character == ' ' || *character == '\t')
            .collect()
    })
}

/// The indentation step of the file: a tab, or the width of its first
/// indented line.
fn indent_unit(text: &str) -> String {
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with('\t') {
            return "\t".to_owned();
        }
        let width = line
            .chars()
            .take_while(|character| *character == ' ')
            .count();
        if width > 0 {
            return " ".repeat(if width <= 8 { width } else { 4 });
        }
    }
    DEFAULT_UNIT.to_owned()
}

/// Start of the lines of attributes, decorators and documentation directly
/// above a definition that starts at `byte`.
fn leading_start(text: &str, byte: usize) -> usize {
    let mut start = line_start(text, byte);
    while start > 0 {
        let before = previous_line_start(text, start);
        let line = text[before..start].trim();
        if line.starts_with("#[") || is_decorator(line) || line.starts_with("///") {
            start = before;
        } else {
            break;
        }
    }
    start
}

/// Whether a line is a decorator or an annotation: `@name` or `@name(...)`.
/// A line such as `@count = 0` of Ruby is not one.
fn is_decorator(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('@') else {
        return false;
    };
    let after = rest.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '.');
    let name_length = rest.len() - after.len();
    name_length > 0
        && !rest.starts_with(|c: char| c.is_ascii_digit())
        && (after.is_empty() || after.starts_with('('))
}

/// Returns the start of the line before the start.
fn previous_line_start(text: &str, start: usize) -> usize {
    if start == 0 {
        return 0;
    }
    line_start(text, start - 1)
}

/// Returns whether a blank line precedes the start.
fn blank_line_before(text: &str, start: usize) -> bool {
    start > 0
        && text[previous_line_start(text, start)..start]
            .trim()
            .is_empty()
}

/// Returns whether a blank line begins at the start.
fn blank_line_at(text: &str, start: usize) -> bool {
    let end = after_line(text, start);
    start < text.len() && text[start..end].trim().is_empty()
}

/// Lines of `text` moved to the indentation `indent`.
///
/// The common indentation of the lines is removed first, so that the relative
/// indentation is kept; blank lines at the ends are dropped. With
/// `first_too` false the first line is not indented, because it is placed
/// after the indentation of an existing line.
fn reindent(text: &str, indent: &str, first_too: bool) -> String {
    let lines: Vec<&str> = text.trim_matches(['\n', '\r']).lines().collect();
    let common = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.chars()
                .take_while(|character| *character == ' ' || *character == '\t')
                .count()
        })
        .min()
        .unwrap_or(0);
    let mut out = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        let body: String = line.chars().skip(common).collect();
        let body = body.trim_end().to_owned();
        if body.is_empty() {
            out.push(String::new());
        } else if index == 0 && !first_too {
            out.push(body);
        } else {
            out.push(format!("{indent}{body}"));
        }
    }
    out.join("\n")
}

/// The difference between two texts as one hunk with its context, and the
/// numbers of added and removed lines; `None` when the texts are equal.
///
/// A change of one region of a file, as `code.edit` makes it, is one hunk.
pub(crate) fn difference(path: &str, old: &str, new: &str) -> Option<(Hunk, u64, u64)> {
    if old == new {
        return None;
    }
    let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
    let common = old_lines.len().min(new_lines.len());
    let mut prefix = 0;
    while prefix < common && old_lines.get(prefix) == new_lines.get(prefix) {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < common - prefix
        && old_lines.get(old_lines.len() - 1 - suffix)
            == new_lines.get(new_lines.len() - 1 - suffix)
    {
        suffix += 1;
    }
    let from = prefix.saturating_sub(DIFF_CONTEXT);
    let after = suffix.min(DIFF_CONTEXT);
    let old_end = old_lines.len() - suffix;
    let new_end = new_lines.len() - suffix;
    let mut lines = Vec::new();
    let mut push = |sign: char, line: &str| {
        lines.push(format!("{sign}{}", line.strip_suffix('\n').unwrap_or(line)));
        if !line.ends_with('\n') {
            lines.push(NO_NEWLINE_MARKER.to_owned());
        }
    };
    for line in old_lines.get(from..prefix).unwrap_or_default() {
        push(' ', line);
    }
    for line in old_lines.get(prefix..old_end).unwrap_or_default() {
        push('-', line);
    }
    for line in new_lines.get(prefix..new_end).unwrap_or_default() {
        push('+', line);
    }
    for line in old_lines.get(old_end..old_end + after).unwrap_or_default() {
        push(' ', line);
    }
    let old_len = old_end + after - from;
    let new_len = new_end + after - from;
    let start = |len: usize| u64::try_from(if len == 0 { from } else { from + 1 }).unwrap_or(0);
    let hunk = Hunk {
        path: nurt_contracts::value::Path::new(path),
        old_start: start(old_len),
        old_len: u64::try_from(old_len).unwrap_or(u64::MAX),
        new_start: start(new_len),
        new_len: u64::try_from(new_len).unwrap_or(u64::MAX),
        lines,
        ..Hunk::default()
    };
    let removed = u64::try_from(old_end - prefix).unwrap_or(u64::MAX);
    let added = u64::try_from(new_end - prefix).unwrap_or(u64::MAX);
    Some((hunk, added, removed))
}

/// Line differences between two texts of a file, one hunk per group of
/// changes with [`DIFF_CONTEXT`] lines around it, and the numbers of added and
/// removed lines; `None` when the texts are equal.
///
/// Changes far apart, such as the places of a renamed name, make separate
/// hunks instead of one hunk from the first change to the last.
pub(crate) fn differences(path: &str, old: &str, new: &str) -> Option<(Vec<Hunk>, u64, u64)> {
    if old == new {
        return None;
    }
    let diff = similar::TextDiff::from_lines(old, new);
    let mut hunks = Vec::new();
    let mut added = 0_u64;
    let mut removed = 0_u64;
    for group in diff.grouped_ops(DIFF_CONTEXT) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        let old_range = first.old_range().start..last.old_range().end;
        let new_range = first.new_range().start..last.new_range().end;
        let mut lines = Vec::new();
        for op in &group {
            for change in diff.iter_changes(op) {
                let sign = match change.tag() {
                    similar::ChangeTag::Equal => ' ',
                    similar::ChangeTag::Delete => {
                        removed += 1;
                        '-'
                    }
                    similar::ChangeTag::Insert => {
                        added += 1;
                        '+'
                    }
                };
                let text = change.value();
                lines.push(format!("{sign}{}", text.strip_suffix('\n').unwrap_or(text)));
                if !text.ends_with('\n') {
                    lines.push(NO_NEWLINE_MARKER.to_owned());
                }
            }
        }
        let start = |range: &std::ops::Range<usize>| {
            u64::try_from(if range.is_empty() {
                range.start
            } else {
                range.start + 1
            })
            .unwrap_or(0)
        };
        hunks.push(Hunk {
            path: nurt_contracts::value::Path::new(path),
            old_start: start(&old_range),
            old_len: u64::try_from(old_range.len()).unwrap_or(u64::MAX),
            new_start: start(&new_range),
            new_len: u64::try_from(new_range.len()).unwrap_or(u64::MAX),
            lines,
            ..Hunk::default()
        });
    }
    Some((hunks, added, removed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: changes far apart make separate hunks with only the
    /// changed lines marked.
    #[test]
    fn changes_far_apart_make_separate_hunks() {
        let old: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        let new = old
            .replace("line 2\n", "line two\n")
            .replace("line 18\n", "line eighteen\n");
        let (hunks, added, removed) = differences("/a.txt", &old, &new).unwrap();
        assert_eq!((added, removed), (2, 2));
        assert_eq!(hunks.len(), 2);
        assert_eq!((hunks[0].old_start, hunks[0].old_len), (1, 5));
        assert_eq!((hunks[1].old_start, hunks[1].old_len), (15, 6));
        let marked = |hunk: &Hunk| {
            hunk.lines
                .iter()
                .filter(|line| !line.starts_with(' '))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(marked(&hunks[0]), ["-line 2", "+line two"]);
        assert_eq!(marked(&hunks[1]), ["-line 18", "+line eighteen"]);
        assert!(differences("/a.txt", &old, &old).is_none());
    }

    /// Covers the case: text is reindented with its relative indentation.
    #[test]
    fn text_is_reindented_with_its_relative_indentation() {
        let text = "    if x:\n        return 1\n    return 2\n";
        assert_eq!(
            reindent(text, "  ", true),
            "  if x:\n      return 1\n  return 2"
        );
        assert_eq!(reindent("a\n\n  b", "\t", false), "a\n\n\t  b");
    }

    /// Covers the case: the indentation unit is read from the file.
    #[test]
    fn the_indentation_unit_is_read_from_the_file() {
        assert_eq!(indent_unit("fn f() {\n\tx;\n}\n"), "\t");
        assert_eq!(indent_unit("class A:\n  def f(self):\n    pass\n"), "  ");
        assert_eq!(indent_unit("x = 1\n"), DEFAULT_UNIT);
    }

    /// Covers the case: lines are found around an offset.
    #[test]
    fn lines_are_found_around_an_offset() {
        let text = "a\nbb\nccc";
        assert_eq!(line_of(text, 3), 2);
        assert_eq!(line_start(text, 4), 2);
        assert_eq!(after_line(text, 3), 5);
        assert_eq!(after_line(text, 2), 5);
        assert_eq!(after_line(text, 7), text.len());
        assert_eq!(after_range(text, 2), 2);
        assert_eq!(after_range(text, 4), 5);
        assert_eq!(leading_space("x\n  y", 3), "  ");
    }

    /// Covers the case: attributes and decorators belong to the definition above.
    #[test]
    fn attributes_and_decorators_belong_to_the_definition_above() {
        let text = "fn a() {}\n\n#[test]\n/// doc\nfn b() {}\n";
        let at = text.find("fn b").unwrap();
        assert_eq!(
            &text[leading_start(text, at)..],
            "#[test]\n/// doc\nfn b() {}\n"
        );
    }

    /// Covers the case: a statement that starts with an at sign is not a decorator.
    #[test]
    fn a_statement_that_starts_with_an_at_sign_is_not_a_decorator() {
        assert!(is_decorator("@property"));
        assert!(is_decorator("@app.route(\"/\")"));
        assert!(is_decorator("@Override"));
        assert!(!is_decorator("@count = 0"));
        assert!(!is_decorator("@@total"));
        assert!(!is_decorator("@"));
        let text = "@count = 0\ndef run; end\n";
        let at = text.find("def").unwrap();
        assert_eq!(&text[leading_start(text, at)..], "def run; end\n");
    }

    /// Covers the case: functions are told from fields.
    #[test]
    fn functions_are_told_from_fields() {
        assert!(looks_like_function("pub fn run(&self) {}"));
        assert!(looks_like_function("pub(crate) async fn run() {}"));
        assert!(looks_like_function("const unsafe fn run() {}"));
        assert!(!looks_like_function("pub count: u32,"));
        assert!(!looks_like_function("fnord: u32,"));
    }

    /// Covers the case: a program text is quoted with escapes.
    #[test]
    fn a_program_text_is_quoted_with_escapes() {
        assert_eq!(quote("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    /// Covers the case: line endings are told apart.
    #[test]
    fn line_endings_are_told_apart() {
        assert!(uniformly_crlf("a\r\nb\r\n"));
        assert!(!uniformly_crlf("a\r\nb\n"));
        assert!(!uniformly_crlf("a\nb\n"));
    }

    /// Covers the case: an entity tag of read is parsed.
    #[test]
    fn an_entity_tag_of_read_is_parsed() {
        let tag = Etag::parse_text("ff-10-1-2-0").unwrap();
        assert_eq!((tag.size, tag.modified_ns), (255, 16));
        assert_eq!(
            tag.file_id,
            nurt_contracts::fs::FileId {
                volume: 1,
                low: 2,
                high: 0
            }
        );
        assert_eq!(tag.hash, None);
        assert!(Etag::parse_text("ff-10-1").is_none());
        assert!(Etag::parse_text("zz-10-1-2-0").is_none());
        assert!(Etag::parse_text("ff-10-1-2-0-sha256:00-1").is_none());
    }

    /// Covers the case: the difference is one hunk with context.
    #[test]
    fn the_difference_is_one_hunk_with_context() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\n4\nfive\nsix\n6\n7\n8\n9\n";
        let (hunk, added, removed) = difference("/p", old, new).unwrap();
        assert_eq!((added, removed), (2, 1));
        assert_eq!((hunk.old_start, hunk.old_len), (2, 7));
        assert_eq!((hunk.new_start, hunk.new_len), (2, 8));
        assert_eq!(
            hunk.lines,
            [" 2", " 3", " 4", "-5", "+five", "+six", " 6", " 7", " 8"]
        );
        assert!(difference("/p", old, old).is_none());
    }

    /// Covers the case: a line without a line ending is marked.
    #[test]
    fn a_line_without_a_line_ending_is_marked() {
        let (hunk, _, _) = difference("/p", "a\nb", "a\nc").unwrap();
        assert_eq!(
            hunk.lines,
            [" a", "-b", NO_NEWLINE_MARKER, "+c", NO_NEWLINE_MARKER]
        );
    }

    /// Covers the case: syntax errors that the file had do not count as added.
    #[test]
    fn syntax_errors_that_the_file_had_do_not_count_as_added() {
        let issue = |message: &str| SyntaxIssue {
            severity: IssueSeverity::Error,
            message: message.to_owned(),
            span: nurt_contracts::services::TextSpan {
                bytes: nurt_contracts::services::ByteRange::new(0, 1),
                start: nurt_contracts::services::TextPosition { line: 1, column: 1 },
                end: nurt_contracts::services::TextPosition { line: 1, column: 2 },
            },
            kind: Some("unexpected".to_owned()),
        };
        let found = added(&[issue("a")], vec![issue("a"), issue("b")]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].message, "b");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
