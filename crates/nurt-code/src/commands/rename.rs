// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::commands::rename
// Responsibility:   The `code.rename` stage.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `code.rename` stage.
//!
//! The plan step locates the symbol, asks the language server for the
//! workspace edit (`source: lsp`, or `auto` with a server) or replaces the
//! whole identifier in code by syntax analysis (`source: syntax`, or `auto`
//! without a server), restricts the edit to the scope, checks the new name
//! for collisions and computes the references the change leaves behind. The
//! preview lists one `rename_edit` record per edit and a `map` record with
//! the plan summary.
//!
//! The apply step changes every file in one transaction: content changes and
//! the resource operations of the workspace edit (create, rename, delete). A
//! file changed after the plan fails with `E_STALE` before anything is
//! written. After the change, syntax errors and language server errors of
//! every written file are compared with those before the change; a new error
//! fails the stage with `E_ROLLED_BACK`, and the executor restores all files.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;

use nurt_contracts::error::{Candidate, Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Etag, Follow};
use nurt_contracts::log::{
    Expect, Mutation, MutationTx, TargetAction, TargetIndex, TargetPath, TargetSpec,
};
use nurt_contracts::record::{
    Effect, EffectStatus, RenameEdit, RenameEditKind, Symbol, SymbolSource,
};
use nurt_contracts::report::{Change, ChangeAction, Notable, NotableEntry};
use nurt_contracts::services::{
    CodeService, ExcludePreset, IssueSeverity, LanguageId, SpanClass, TextPosition, WalkSpec,
};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Fields, Path, Record, RecordKind, Value};

use crate::index::read_bounded;
use crate::semantic::{
    DocumentChange, DocumentPosition, ResourceChange, SemanticError, SemanticErrorKind,
    SemanticProvider, SemanticScope, TextChange,
};

/// Command name in the catalog.
const COMMAND: &str = "code.rename";
/// Largest number of files one rename may change.
const MAX_CHANGED_FILES: usize = 500;
/// Number of locations quoted in the detail of a notable effect.
const SAMPLE: usize = 5;
/// Directories never searched for occurrences.
const SKIPPED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "__pycache__",
    "venv",
    ".venv",
    "target",
    "build",
    "dist",
];
/// Largest part of a file that cannot be read as text which is searched for
/// the old name, in bytes.
const UNREADABLE_SCAN_MAX: u64 = 64 * 1024 * 1024;
/// Bytes read at a time when such a file is searched.
const UNREADABLE_SCAN_CHUNK: usize = 64 * 1024;
/// Extensions of documentation files, for the completeness check.
const DOC_EXTENSIONS: &[&str] = &["md", "markdown", "rst", "txt", "adoc"];
/// Extensions of configuration files, for the completeness check.
const CONFIG_EXTENSIONS: &[&str] = &[
    "json",
    "jsonc",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "xml",
    "properties",
    "env",
];

/// Implementation of `code.rename`.
///
/// ```
/// use nurt_code::commands::rename::CodeRename;
/// use nurt_contracts::stage::StageImpl;
///
/// let stage = CodeRename::new(None);
/// assert_eq!(stage.descriptor().command, "code.rename");
/// assert!(stage.as_effect().is_some());
/// ```
pub struct CodeRename {
    semantic: Option<Arc<dyn SemanticProvider>>,
}

impl CodeRename {
    /// Stage that asks `semantic` for rename edits; without a provider the
    /// rename uses syntax analysis, and `source: lsp` fails with
    /// `E_EXTERNAL_MISSING`.
    #[must_use]
    pub fn new(semantic: Option<Arc<dyn SemanticProvider>>) -> Self {
        Self { semantic }
    }
}

impl StageImpl for CodeRename {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![RecordKind::Symbol]),
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        if let Some(to) = args.text("to")? {
            check_new_name(to)?;
        }
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for CodeRename {
    /// Plans the rename for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let options = Options::from_args(args)?;
        let requests = requests(args, input)?;
        let mut planner = Planner {
            ctx,
            semantic: self.semantic.as_deref(),
            options: &options,
            notes: Vec::new(),
        };
        let mut state = planner.plan(&requests)?;
        state.plan_notes = planner.notes;
        let mut plan = EffectPlan::new();
        plan.changes = state.changes();
        plan.bulk = state.targets.len() > 1;
        plan.preview = state.preview_records();
        plan.notable = state.plan_notes.clone();
        plan.notable.extend(state.notable.iter().cloned());
        Ok(plan.with_state(state))
    }

    /// Applies the planned rename.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let state = plan.take_state::<RenameState>().ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                "the plan of `code.rename` carries no rename; compute the plan again",
            )
        })?;
        let applier = Applier {
            ctx,
            semantic: self.semantic.as_deref(),
            state: &state,
        };
        applier.apply(tx)
    }
}

/// Scope of a rename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Project,
    File,
}

/// Analysis requested by `source`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Auto,
    Lsp,
    Syntax,
}

/// Parameters of one call.
#[derive(Debug, Clone)]
struct Options {
    to: String,
    scope: Scope,
    paths: Vec<PathBuf>,
    comments: bool,
    strings: bool,
    source: Source,
    check_references: bool,
    language: Option<LanguageId>,
    root: Option<PathBuf>,
}

impl Options {
    /// Reads the rename request from the arguments.
    fn from_args(args: &BoundArgs) -> Result<Self> {
        let to = args.text("to")?.ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                "`code.rename` needs the new name in `to`",
            )
        })?;
        check_new_name(to)?;
        let scope = match word(args.value("scope")) {
            Some("file") => Scope::File,
            _ => Scope::Project,
        };
        let source = match word(args.value("source")) {
            Some("lsp") => Source::Lsp,
            Some("syntax") => Source::Syntax,
            _ => Source::Auto,
        };
        let language = match word(args.value("language")) {
            None | Some("auto") => None,
            Some(name) => Some(LanguageId::new(name).map_err(|error| {
                Error::new(ErrorCode::InvalidValue, format!("language: {error}"))
            })?),
        };
        Ok(Self {
            to: to.to_owned(),
            scope,
            paths: path_list(args.value("paths"))?,
            comments: args.bool("include_comments")?.unwrap_or(false),
            strings: args.bool("include_strings")?.unwrap_or(false),
            source,
            check_references: args.bool("check_references")?.unwrap_or(true),
            language,
            root: word(args.value("root")).map(PathBuf::from),
        })
    }
}

/// Text of a text, enumeration or path value.
fn word(value: Option<&Value>) -> Option<&str> {
    match value? {
        Value::Text(text) | Value::Enum(text) | Value::Path(text) => Some(text.as_str()),
        _ => None,
    }
}

/// Returns the list of the paths of the value.
fn path_list(value: Option<&Value>) -> Result<Vec<PathBuf>> {
    let items: Vec<&Value> = match value {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::List(items)) => items.iter().collect(),
        Some(other) => vec![other],
    };
    items
        .into_iter()
        .map(|item| {
            word(Some(item))
                .map(PathBuf::from)
                .ok_or_else(|| Error::new(ErrorCode::Type, "`paths` expects a list of paths"))
        })
        .collect()
}

/// Checks that `name` is an identifier: a letter, `_` or `$`, followed by
/// letters, digits, `_` or `$`.
fn check_new_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let valid = chars
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_' || first == '$')
        && chars.all(is_ident_char);
    if valid {
        Ok(())
    } else {
        Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`{name}` is not an identifier; give `to` a name of letters, digits and `_`"),
        ))
    }
}

/// Returns whether the character can be a part of an identifier.
fn is_ident_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

/// Symbol to rename, as given by the source form or an input record.
#[derive(Debug, Clone)]
struct Request {
    path: PathBuf,
    line: Option<u32>,
    column: Option<u32>,
    symbol: Option<String>,
}

/// Builds the requests from the arguments and the input.
fn requests(args: &BoundArgs, input: StageInput<'_>) -> Result<Vec<Request>> {
    if input.is_none() {
        return Ok(vec![source_request(args)?]);
    }
    let mut requests = Vec::new();
    for record in input.into_records()? {
        let symbol = Symbol::try_from(record?)?;
        let name = match &symbol.container {
            Some(container) => format!("{container}.{}", symbol.name),
            None => symbol.name.clone(),
        };
        requests.push(Request {
            path: PathBuf::from(symbol.path.as_str()),
            line: u32::try_from(symbol.line).ok(),
            column: None,
            symbol: Some(name),
        });
    }
    Ok(requests)
}

/// Builds the request of the source from the arguments.
fn source_request(args: &BoundArgs) -> Result<Request> {
    let path = word(args.value("path")).ok_or_else(|| {
        Error::new(
            ErrorCode::MissingParam,
            "`code.rename` needs `path` with `symbol` or `line`, or `symbol` records as input",
        )
    })?;
    let request = Request {
        path: PathBuf::from(path),
        line: position_arg(args, "line")?,
        column: position_arg(args, "column")?,
        symbol: args.text("symbol")?.map(str::to_owned),
    };
    if request.symbol.is_none() && request.line.is_none() {
        return Err(Error::new(
            ErrorCode::MissingParam,
            "`code.rename` needs `symbol` or `line` to find the symbol in `path`",
        ));
    }
    Ok(request)
}

/// Returns the position given by the argument.
fn position_arg(args: &BoundArgs, name: &str) -> Result<Option<u32>> {
    match args.int(name)? {
        None => Ok(None),
        Some(value) => u32::try_from(value)
            .ok()
            .filter(|value| *value >= 1)
            .map(Some)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    format!("`{name}` counts from 1; give a positive number"),
                )
            }),
    }
}

/// Symbol found in its file.
#[derive(Debug, Clone)]
struct Located {
    path: PathBuf,
    language: Option<LanguageId>,
    name: String,
    position: TextPosition,
}

/// Text file read for the plan.
#[derive(Debug, Clone)]
struct Loaded {
    text: String,
    etag: Etag,
}

/// One replacement in the content a file had before the change.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Edit {
    start: usize,
    end: usize,
    start_pos: TextPosition,
    end_pos: TextPosition,
    old_text: String,
    new_text: String,
    kind: RenameEditKind,
}

/// Where the content of a file before its edits comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Base {
    /// The file on disk at this path.
    Disk(PathBuf),
    /// A file created by the workspace edit.
    Empty,
}

/// Content of one path after the workspace edit.
#[derive(Debug, Clone)]
struct Pending {
    base: Base,
    changes: Vec<TextChange>,
}

/// One target of the transaction.
#[derive(Debug, Clone)]
struct Target {
    path: PathBuf,
    action: TargetKind,
    /// Entity tag of the file the target reads or replaces.
    etag: Option<(PathBuf, Etag)>,
    base: Base,
    edits: Vec<Edit>,
    language: Option<LanguageId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TargetKind {
    Modify,
    Create,
    Delete,
    Rename { from: PathBuf, replace: bool },
}

/// Occurrence of the old name left after the change.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Leftover {
    path: PathBuf,
    line: u32,
    category: &'static str,
}

/// Rename plan carried from the plan step to the apply step.
#[derive(Debug, Clone)]
struct RenameState {
    id: String,
    from: String,
    to: String,
    source: SymbolSource,
    server: Option<String>,
    language: Option<LanguageId>,
    root: PathBuf,
    roots: Vec<PathBuf>,
    targets: Vec<Target>,
    alarms: Vec<String>,
    leftovers: Vec<Leftover>,
    check_references: bool,
    /// Effects of the completeness check.
    notable: Vec<NotableEntry>,
    /// Effects found while planning: fallback, edits outside the scope.
    plan_notes: Vec<NotableEntry>,
}

struct Planner<'a> {
    ctx: &'a ExecCtx,
    semantic: Option<&'a dyn SemanticProvider>,
    options: &'a Options,
    notes: Vec<NotableEntry>,
}

impl Planner<'_> {
    /// Plans the rename of the requests.
    fn plan(&mut self, requests: &[Request]) -> Result<RenameState> {
        let mut located = Vec::new();
        for request in requests {
            self.ctx.checkpoint()?;
            located.push(self.locate(request)?);
        }
        let first = located.first().cloned().ok_or_else(|| {
            Error::new(
                ErrorCode::NoMatch,
                "`code.rename` received no symbol; give `path` and `symbol` or `line`",
            )
        })?;
        if first.name == self.options.to {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "the symbol is already named `{}`; give `to` another name",
                    first.name
                ),
            ));
        }
        let root = self.root_of(&first.path)?;
        let roots = self.roots(&root, &first.path);
        self.note_engine_choice();
        let mut source = SymbolSource::Syntax;
        let mut server = None;
        let mut pending = BTreeMap::new();
        let mut resources = Vec::new();
        for target in &located {
            if covered_by_pending(target, &pending) {
                continue;
            }
            match self.semantic_rename(target, &root)? {
                Some((name, changes)) => {
                    source = SymbolSource::Lsp;
                    server = Some(name);
                    split_changes(changes, &mut pending, &mut resources);
                }
                None => self.syntax_rename(target, &roots, &mut pending)?,
            }
        }
        let scope = ScopeFilter::new(self.options, &root, &first.path);
        let dropped = scope.restrict(&mut pending, &mut resources);
        self.note_dropped(&dropped);
        let mut targets = self.targets(pending, &resources, &first)?;
        if source == SymbolSource::Lsp && (self.options.comments || self.options.strings) {
            self.add_text_occurrences(&first, &roots, &scope, &mut targets)?;
        }
        if targets.len() > MAX_CHANGED_FILES {
            return Err(Error::new(
                ErrorCode::Limit,
                format!(
                    "the rename changes {} files, more than {MAX_CHANGED_FILES}; narrow it with `paths` or `scope: file`",
                    targets.len()
                ),
            ));
        }
        self.check_collisions(&targets)?;
        if source == SymbolSource::Syntax {
            self.check_other_definitions(&first, &targets)?;
        }
        let alarms = unexpected_edits(&targets, &first.name, &self.options.to);
        let mut state = RenameState {
            id: String::new(),
            from: first.name.clone(),
            to: self.options.to.clone(),
            source,
            server,
            language: first.language.clone(),
            root,
            roots,
            targets,
            alarms,
            leftovers: Vec::new(),
            check_references: self.options.check_references,
            notable: Vec::new(),
            plan_notes: Vec::new(),
        };
        state.id = plan_id(&state);
        if self.options.check_references {
            let overrides = self.final_contents(&state)?;
            state.leftovers = leftovers(self.ctx, &state, &overrides)?;
            state.notable = leftover_notes(&state);
        }
        Ok(state)
    }

    /// Locates the symbol of the request.
    fn locate(&self, request: &Request) -> Result<Located> {
        let loaded = read_text(self.ctx, &request.path)?;
        let code = self.ctx.code();
        let language = self.options.language.clone().or_else(|| {
            code.and_then(|code| code.language_of(Some(&request.path), loaded.text.as_bytes()))
        });
        let starts = line_starts(&loaded.text);
        let offset = match &request.symbol {
            Some(symbol) => self.symbol_offset(request, symbol, &loaded.text, language.as_ref())?,
            None => position_offset(request, &loaded.text, &starts, code, language.as_ref())?,
        };
        let (start, end) = identifier_at(&loaded.text, offset).ok_or_else(|| {
            Error::new(
                ErrorCode::SymbolNotFound,
                format!(
                    "no identifier at {}:{}; give `line` and `column` of the name or `symbol`",
                    request.path.display(),
                    request.line.unwrap_or(1)
                ),
            )
        })?;
        Ok(Located {
            path: request.path.clone(),
            language,
            name: loaded.text[start..end].to_owned(),
            position: position_at(&loaded.text, &starts, start),
        })
    }

    /// Returns the offset of the symbol in the request.
    fn symbol_offset(
        &self,
        request: &Request,
        symbol: &str,
        text: &str,
        language: Option<&LanguageId>,
    ) -> Result<usize> {
        let (code, language) = syntax_service(self.ctx, language, &request.path)?;
        let found = code.find_symbol(text.as_bytes(), language, symbol)?;
        let narrowed: Vec<_> = match request.line {
            Some(line) if found.len() > 1 => found
                .iter()
                .filter(|info| info.span.start.line == line || info.name_span.start.line == line)
                .cloned()
                .collect(),
            _ => found,
        };
        match narrowed.as_slice() {
            [] => Err(Error::new(
                ErrorCode::SymbolNotFound,
                format!(
                    "`{symbol}` is not defined in {}; check the name or give `line` and `column`",
                    request.path.display()
                ),
            )),
            [only] => usize::try_from(only.name_span.bytes.start).map_err(|_| limit_error()),
            several => Err(ambiguous(symbol, &request.path, several, &self.options.to)),
        }
    }

    /// Project root of the symbol: `root`, else the root found by
    /// [`crate::root::detect`]. A root that is only the directory of the file
    /// is reported, because references outside it are neither found by the
    /// language server nor changed.
    fn root_of(&mut self, file: &FsPath) -> Result<PathBuf> {
        if let Some(root) = &self.options.root {
            return Ok(root.clone());
        }
        let fs = self.ctx.require_fs()?;
        let exists = |path: &FsPath| {
            AbsPath::new(path.to_path_buf())
                .is_ok_and(|path| fs.metadata(&path, Follow::Follow).is_ok())
        };
        let base = self.ctx.options().base.as_deref().map(FsPath::new);
        let found = crate::root::detect(file, base, &exists);
        if found.basis == crate::root::Basis::FileDirectory
            && self.options.scope == Scope::Project
            && self.options.paths.is_empty()
        {
            let mut note = NotableEntry::new(Notable::RenameIncomplete);
            note.path = Some(found.path.display().to_string());
            note.detail = Some(format!(
                "no project marker (`.git`, `pyproject.toml`, `package.json`, `go.mod` and others) was found above {}, so the language server and the search cover only that directory; pass `root` with the project directory or `paths` to reach files in other directories",
                found.path.display()
            ));
            self.notes.push(note);
        }
        Ok(found.path)
    }

    /// Notes that `source: auto` has no language server to ask.
    fn note_engine_choice(&mut self) {
        if self.options.source == Source::Auto && self.semantic.is_none() {
            let mut note = NotableEntry::new(Notable::SemanticFallback);
            note.detail = Some(
                "this engine was opened without language servers, so the rename went by identifiers (confidence: identifier) and can miss references that a server finds; run the call with the `nurt` program, or open the engine with process components"
                    .to_owned(),
            );
            self.notes.push(note);
        }
    }

    /// Returns the roots that the rename covers.
    fn roots(&self, root: &FsPath, file: &FsPath) -> Vec<PathBuf> {
        match self.options.scope {
            Scope::File => vec![file.to_path_buf()],
            Scope::Project if self.options.paths.is_empty() => vec![root.to_path_buf()],
            Scope::Project => self.options.paths.clone(),
        }
    }

    /// Edits of the language server, or `None` when syntax analysis is
    /// used instead.
    fn semantic_rename(
        &mut self,
        target: &Located,
        root: &FsPath,
    ) -> Result<Option<(String, Vec<DocumentChange>)>> {
        if self.options.source == Source::Syntax {
            return Ok(None);
        }
        let Some(semantic) = self.semantic else {
            return match self.options.source {
                Source::Lsp => Err(SemanticError::new(
                    SemanticErrorKind::Unavailable,
                    "no language server is available for `code.rename`",
                )
                .with_fix("install the language server of the language or use `source: syntax`")
                .to_error()),
                _ => Ok(None),
            };
        };
        let scope = SemanticScope {
            root: root.to_path_buf(),
            language: target.language.clone(),
            timeout: None,
        };
        let at = DocumentPosition {
            path: target.path.clone(),
            position: target.position,
        };
        match semantic.rename(self.ctx, &scope, &at, &self.options.to) {
            Ok(change) if !change.changes.is_empty() => {
                Ok(Some((self.server_name(semantic, target), change.changes)))
            }
            Ok(_) => self.fallback(
                SemanticError::new(
                    SemanticErrorKind::Failed,
                    format!(
                        "the language server found nothing to rename at `{}`",
                        target.name
                    ),
                ),
                ErrorCode::SymbolNotFound,
            ),
            Err(error) => self.fallback(error, ErrorCode::ExternalFailed),
        }
    }

    /// Falls back to the syntax rename after the failure of the server.
    fn fallback(
        &mut self,
        error: SemanticError,
        empty_code: ErrorCode,
    ) -> Result<Option<(String, Vec<DocumentChange>)>> {
        if self.options.source == Source::Lsp || !error.allows_fallback() {
            let failure = error.to_error();
            return Err(if error.kind == SemanticErrorKind::Failed {
                Error::new(empty_code, failure.message.clone())
            } else {
                failure
            });
        }
        let mut note = NotableEntry::new(Notable::SemanticFallback);
        note.detail = Some(format!(
            "{}; the rename went by identifiers (confidence: identifier)",
            error.cause_and_hint()
        ));
        self.notes.push(note);
        Ok(None)
    }

    /// Returns the name of the symbol that the server reports.
    fn server_name(&self, semantic: &dyn SemanticProvider, target: &Located) -> String {
        semantic
            .server_status(self.ctx, target.language.as_ref())
            .into_iter()
            .find_map(|status| status.server)
            .unwrap_or_else(|| "language server".to_owned())
    }

    /// Notes that the listing of the files to search was cut or skipped
    /// directories, so that the rename may leave occurrences in files that
    /// were not searched.
    fn note_listing(&mut self, listing: &Candidates) {
        let mut details = Vec::new();
        if listing.truncated {
            details.push((
                Notable::RenameIncomplete,
                format!(
                    "the file listing stopped at code.index_max_files ({}) files, so files beyond it were not searched; narrow the rename with `paths` or raise the limit",
                    self.ctx.config().code.index_max_files
                ),
            ));
        }
        if listing.unreadable > 0 {
            details.push((
                Notable::SourceUnavailable,
                format!(
                    "{} directories could not be read and were not searched; check their permissions",
                    listing.unreadable
                ),
            ));
        }
        for (code, detail) in details {
            if self
                .notes
                .iter()
                .any(|note| note.detail.as_deref() == Some(detail.as_str()))
            {
                continue;
            }
            let mut note = NotableEntry::new(code);
            note.detail = Some(detail);
            self.notes.push(note);
        }
    }

    /// Renames the symbol by the syntax analysis.
    fn syntax_rename(
        &mut self,
        target: &Located,
        roots: &[PathBuf],
        pending: &mut BTreeMap<PathBuf, Pending>,
    ) -> Result<()> {
        let (code, language) = syntax_service(self.ctx, target.language.as_ref(), &target.path)?;
        let classes = self.classes(true);
        let listing = candidates(self.ctx, roots, &target.path)?;
        self.note_listing(&listing);
        for path in listing.files {
            self.ctx.checkpoint()?;
            let Some(changes) = occurrence_changes(
                self.ctx,
                code,
                &path,
                language,
                &target.name,
                &self.options.to,
                &classes,
            )?
            else {
                continue;
            };
            if !changes.is_empty() {
                pending
                    .entry(path.clone())
                    .or_insert_with(|| Pending {
                        base: Base::Disk(path),
                        changes: Vec::new(),
                    })
                    .changes
                    .extend(changes);
            }
        }
        Ok(())
    }

    /// Returns the classes of the spans that are renamed.
    fn classes(&self, code: bool) -> Vec<SpanClass> {
        let mut classes = Vec::new();
        if code {
            classes.push(SpanClass::Code);
        }
        if self.options.comments {
            classes.push(SpanClass::Comment);
        }
        if self.options.strings {
            classes.push(SpanClass::String);
        }
        classes
    }

    /// Adds occurrences in comments and strings to the edits of a server.
    fn add_text_occurrences(
        &mut self,
        first: &Located,
        roots: &[PathBuf],
        scope: &ScopeFilter,
        targets: &mut Vec<Target>,
    ) -> Result<()> {
        let Ok((code, language)) = syntax_service(self.ctx, first.language.as_ref(), &first.path)
        else {
            return Ok(());
        };
        let classes = self.classes(false);
        let listing = candidates(self.ctx, roots, &first.path)?;
        self.note_listing(&listing);
        for path in listing.files {
            if !scope.allows(&path) {
                continue;
            }
            let Some(changes) = occurrence_changes(
                self.ctx,
                code,
                &path,
                language,
                &first.name,
                &self.options.to,
                &classes,
            )?
            else {
                continue;
            };
            if changes.is_empty() {
                continue;
            }
            let loaded = read_text(self.ctx, &path)?;
            let extra = edits_for(&loaded.text, &changes, &first.name, Some((code, language)));
            merge_into(targets, &path, loaded, extra, Some(language.clone()));
        }
        Ok(())
    }

    /// Records the notes about the dropped changes.
    fn note_dropped(&mut self, dropped: &Dropped) {
        if !dropped.outside.is_empty() {
            let mut note = NotableEntry::new(Notable::OutsideProject);
            note.count = Some(count(dropped.outside.len()));
            note.detail = Some(format!(
                "edits outside the rename scope were not applied: {}; widen `paths` or `root` to include them",
                sample_paths(&dropped.outside)
            ));
            note.path = dropped
                .outside
                .first()
                .map(|path| path.display().to_string());
            self.notes.push(note);
        }
        if !dropped.other_files.is_empty() {
            let mut note = NotableEntry::new(Notable::RenameIncomplete);
            note.count = Some(count(dropped.other_files.len()));
            note.detail = Some(format!(
                "`scope: file` leaves references in other files unchanged: {}",
                sample_paths(&dropped.other_files)
            ));
            self.notes.push(note);
        }
    }

    /// Builds the targets of the pending changes.
    fn targets(
        &self,
        pending: BTreeMap<PathBuf, Pending>,
        resources: &[ResourceChange],
        first: &Located,
    ) -> Result<Vec<Target>> {
        let mut builder = TargetBuilder {
            ctx: self.ctx,
            name: &first.name,
            targets: Vec::new(),
        };
        builder.resources(resources, &pending)?;
        for (path, pending) in pending {
            builder.content(path, pending)?;
        }
        Ok(builder.targets)
    }

    /// Checks the targets for the collisions of the new name.
    fn check_collisions(&self, targets: &[Target]) -> Result<()> {
        let to = &self.options.to;
        for target in targets.iter().filter(|target| !target.edits.is_empty()) {
            let Base::Disk(base) = &target.base else {
                continue;
            };
            let text = read_text(self.ctx, base)?.text;
            let starts = line_starts(&text);
            let hit = code_occurrences(self.ctx, target.language.as_ref(), &text, to)
                .into_iter()
                .next();
            if let Some(offset) = hit {
                let at = position_at(&text, &starts, offset);
                return Err(Error::new(
                    ErrorCode::RenameConflict,
                    format!(
                        "`{to}` is already used in {}:{}; choose another name or rename the existing `{to}` first",
                        base.display(),
                        at.line
                    ),
                )
                .with_found(format!("{}:{}:{}", base.display(), at.line, at.column)));
            }
        }
        Ok(())
    }

    /// Syntax analysis renames every occurrence of the name; when the
    /// changed files define the name more than once, the other definitions
    /// would be renamed with the symbol.
    fn check_other_definitions(&self, first: &Located, targets: &[Target]) -> Result<()> {
        let Some(code) = self.ctx.code() else {
            return Ok(());
        };
        let mut others = Vec::new();
        for target in targets {
            let (Base::Disk(base), Some(language)) = (&target.base, &target.language) else {
                continue;
            };
            let text = read_text(self.ctx, base)?.text;
            for info in code.find_symbol(text.as_bytes(), language, &first.name)? {
                others.push((base.clone(), info));
            }
        }
        if others.len() < 2 {
            return Ok(());
        }
        let mut error = Error::new(
            ErrorCode::SymbolAmbiguous,
            format!(
                "`{}` has {} definitions that syntax analysis would rename together; narrow the rename with `paths` or `scope: file`, or use `source: lsp`",
                first.name,
                others.len()
            ),
        );
        for (rank, (path, info)) in others.iter().take(SAMPLE).enumerate() {
            error = error.with_candidate(Candidate {
                rank: u32::try_from(rank + 1).unwrap_or(u32::MAX),
                reference: None,
                program: format!(
                    "code.rename \"{}\" path: \"{}\" line: {} column: {}",
                    self.options.to,
                    path.display(),
                    info.name_span.start.line,
                    info.name_span.start.column
                ),
                why: Some("another definition with the same name".to_owned()),
            });
        }
        Err(error)
    }

    /// Content of every changed file after the rename, by final path.
    fn final_contents(&self, state: &RenameState) -> Result<BTreeMap<PathBuf, Option<String>>> {
        let mut contents = BTreeMap::new();
        for target in &state.targets {
            match &target.action {
                TargetKind::Delete => {
                    contents.insert(target.path.clone(), None);
                }
                TargetKind::Rename { from, .. } => {
                    contents.insert(from.clone(), None);
                    let text = read_text(self.ctx, from).ok().map(|loaded| loaded.text);
                    contents.insert(target.path.clone(), text);
                }
                TargetKind::Modify | TargetKind::Create => {
                    let base = base_text(self.ctx, &target.base)?;
                    contents.insert(target.path.clone(), Some(apply_edits(&base, &target.edits)));
                }
            }
        }
        Ok(contents)
    }
}

/// Code service and language for syntax analysis of `path`.
fn syntax_service<'c>(
    ctx: &'c ExecCtx,
    language: Option<&'c LanguageId>,
    path: &FsPath,
) -> Result<(&'c dyn CodeService, &'c LanguageId)> {
    match (ctx.code(), language) {
        (Some(code), Some(language)) => Ok((code, language)),
        _ => Err(Error::new(
            ErrorCode::UnsupportedLanguage,
            format!(
                "no syntax analysis is available for {}; give `language` or use a language server",
                path.display()
            ),
        )),
    }
}

/// Builds the error for the ambiguous symbol.
fn ambiguous(
    symbol: &str,
    path: &FsPath,
    found: &[nurt_contracts::services::SymbolInfo],
    to: &str,
) -> Error {
    let mut error = Error::new(
        ErrorCode::SymbolAmbiguous,
        format!(
            "`{symbol}` has {} definitions in {}; give `line` and `column` or a qualified name",
            found.len(),
            path.display()
        ),
    );
    for (rank, info) in found.iter().take(SAMPLE).enumerate() {
        error = error.with_candidate(Candidate {
            rank: u32::try_from(rank + 1).unwrap_or(u32::MAX),
            reference: None,
            program: format!(
                "code.rename \"{to}\" path: \"{}\" line: {} column: {}",
                path.display(),
                info.name_span.start.line,
                info.name_span.start.column
            ),
            why: info
                .container
                .as_ref()
                .map(|container| format!("in `{container}`")),
        });
    }
    error
}

/// Builds the error for the file that is too large.
fn limit_error() -> Error {
    Error::new(
        ErrorCode::Limit,
        "the file is too large to address on this platform",
    )
}

/// Converts the count to a 64-bit number.
fn count(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

/// Returns the text with the sample of the paths.
fn sample_paths(paths: &[PathBuf]) -> String {
    let mut text: Vec<String> = paths
        .iter()
        .take(SAMPLE)
        .map(|path| path.display().to_string())
        .collect();
    if paths.len() > SAMPLE {
        text.push(format!("and {} more", paths.len() - SAMPLE));
    }
    text.join(", ")
}

/// Splits the changes of a server into text changes by path, in order, and
/// resource operations, recording where the content of each path comes
/// from.
/// Whether the name at `target` already lies in an edit planned for an
/// earlier record, so that the record names the same symbol again (its
/// declaration and each use are separate records) and renaming it a second
/// time would repeat the edits.
fn covered_by_pending(target: &Located, pending: &BTreeMap<PathBuf, Pending>) -> bool {
    pending.get(&target.path).is_some_and(|file| {
        file.changes.iter().any(|change| {
            change.range.start <= target.position && target.position < change.range.end
        })
    })
}

/// Splits the changes into the edits of the files and the resource changes.
fn split_changes(
    changes: Vec<DocumentChange>,
    pending: &mut BTreeMap<PathBuf, Pending>,
    resources: &mut Vec<ResourceChange>,
) {
    for change in changes {
        match change {
            DocumentChange::Text(text) => {
                let path = text.range.path.clone();
                pending
                    .entry(path.clone())
                    .or_insert_with(|| Pending {
                        base: Base::Disk(path),
                        changes: Vec::new(),
                    })
                    .changes
                    .push(text);
            }
            DocumentChange::Resource(resource) => {
                move_pending(&resource, pending);
                resources.push(resource);
            }
        }
    }
}

/// Follows a resource operation with the pending content of the paths.
fn move_pending(resource: &ResourceChange, pending: &mut BTreeMap<PathBuf, Pending>) {
    match resource {
        ResourceChange::Create { path, .. } => {
            pending.insert(
                path.clone(),
                Pending {
                    base: Base::Empty,
                    changes: Vec::new(),
                },
            );
        }
        ResourceChange::Rename { from, to, .. } => {
            let moved = pending.remove(from).unwrap_or_else(|| Pending {
                base: Base::Disk(from.clone()),
                changes: Vec::new(),
            });
            pending.insert(to.clone(), moved);
        }
        ResourceChange::Delete { path, .. } => {
            pending.remove(path);
        }
    }
}

/// Edits dropped by the scope.
#[derive(Debug, Default)]
struct Dropped {
    outside: Vec<PathBuf>,
    other_files: Vec<PathBuf>,
}

struct ScopeFilter {
    file_only: Option<PathBuf>,
    roots: Vec<PathBuf>,
    root: PathBuf,
}

impl ScopeFilter {
    /// Creates the scope of the rename.
    fn new(options: &Options, root: &FsPath, file: &FsPath) -> Self {
        Self {
            file_only: (options.scope == Scope::File).then(|| file.to_path_buf()),
            roots: if options.paths.is_empty() {
                vec![root.to_path_buf()]
            } else {
                options.paths.clone()
            },
            root: root.to_path_buf(),
        }
    }

    /// Returns whether the path is inside the project.
    fn in_project(&self, path: &FsPath) -> bool {
        path.starts_with(&self.root) || self.roots.iter().any(|root| path.starts_with(root))
    }

    /// Returns whether the path is inside the selected paths.
    fn in_paths(&self, path: &FsPath) -> bool {
        self.roots.iter().any(|root| path.starts_with(root))
    }

    /// Returns whether the scope allows the path.
    fn allows(&self, path: &FsPath) -> bool {
        match &self.file_only {
            Some(file) => path == file,
            None => self.in_paths(path),
        }
    }

    /// Restricts the changes to the scope.
    fn restrict(
        &self,
        pending: &mut BTreeMap<PathBuf, Pending>,
        resources: &mut Vec<ResourceChange>,
    ) -> Dropped {
        let mut dropped = Dropped::default();
        let mut sort = |path: &FsPath| {
            if self.file_only.is_some() && self.in_project(path) {
                dropped.other_files.push(path.to_path_buf());
            } else {
                dropped.outside.push(path.to_path_buf());
            }
        };
        pending.retain(|path, _| {
            let keep = self.allows(path);
            if !keep {
                sort(path);
            }
            keep
        });
        resources.retain(|resource| {
            let keep = resource_paths(resource)
                .iter()
                .all(|path| self.allows(path));
            if !keep {
                for path in resource_paths(resource) {
                    sort(path);
                }
            }
            keep
        });
        dropped.outside.sort();
        dropped.outside.dedup();
        dropped.other_files.sort();
        dropped.other_files.dedup();
        dropped
    }
}

/// Returns the paths of the resource change.
fn resource_paths(resource: &ResourceChange) -> Vec<&FsPath> {
    match resource {
        ResourceChange::Create { path, .. } | ResourceChange::Delete { path, .. } => {
            vec![path.as_path()]
        }
        ResourceChange::Rename { from, to, .. } => vec![from.as_path(), to.as_path()],
    }
}

struct TargetBuilder<'a> {
    ctx: &'a ExecCtx,
    name: &'a str,
    targets: Vec<Target>,
}

impl TargetBuilder<'_> {
    /// Targets of the resource operations: deletions and renames of entries
    /// whose content does not change. A renamed file that is also edited
    /// becomes a deletion of the old path and a creation of the new one.
    fn resources(
        &mut self,
        resources: &[ResourceChange],
        pending: &BTreeMap<PathBuf, Pending>,
    ) -> Result<()> {
        for resource in resources {
            match resource {
                ResourceChange::Create { .. } => {}
                ResourceChange::Rename {
                    from,
                    to,
                    overwrite,
                    ..
                } => {
                    let edited = pending
                        .get(to)
                        .is_some_and(|pending| !pending.changes.is_empty());
                    let etag = Some((from.clone(), etag_of(self.ctx, from)?));
                    let action = if edited {
                        TargetKind::Delete
                    } else {
                        TargetKind::Rename {
                            from: from.clone(),
                            replace: *overwrite,
                        }
                    };
                    let path = if edited { from.clone() } else { to.clone() };
                    self.push(
                        path,
                        action,
                        etag,
                        Base::Disk(from.clone()),
                        Vec::new(),
                        None,
                    );
                }
                ResourceChange::Delete {
                    path,
                    ignore_if_not_exists,
                    ..
                } => match etag_of(self.ctx, path) {
                    Ok(etag) => self.push(
                        path.clone(),
                        TargetKind::Delete,
                        Some((path.clone(), etag)),
                        Base::Disk(path.clone()),
                        Vec::new(),
                        None,
                    ),
                    Err(_) if *ignore_if_not_exists => {}
                    Err(error) => return Err(error),
                },
            }
        }
        Ok(())
    }

    /// Adds the content change of the path.
    fn content(&mut self, path: PathBuf, pending: Pending) -> Result<()> {
        let moved = pending.base != Base::Disk(path.clone());
        if !moved && pending.changes.is_empty() {
            return Ok(());
        }
        if matches!(&pending.base, Base::Disk(_)) && pending.changes.is_empty() {
            return Ok(());
        }
        let text = base_text(self.ctx, &pending.base)?;
        let language = self
            .ctx
            .code()
            .and_then(|code| code.language_of(Some(&path), text.as_bytes()));
        let service = self.ctx.code().zip(language.as_ref());
        let edits = edits_for(&text, &pending.changes, self.name, service);
        let (action, etag) = match etag_of(self.ctx, &path) {
            Ok(etag) => (TargetKind::Modify, Some((path.clone(), etag))),
            Err(_) => (TargetKind::Create, None),
        };
        self.push(path, action, etag, pending.base, edits, language);
        Ok(())
    }

    /// Adds the target with the action.
    fn push(
        &mut self,
        path: PathBuf,
        action: TargetKind,
        etag: Option<(PathBuf, Etag)>,
        base: Base,
        edits: Vec<Edit>,
        language: Option<LanguageId>,
    ) {
        self.targets.push(Target {
            path,
            action,
            etag,
            base,
            edits,
            language,
        });
    }
}

/// Adds edits to the target of `path`, skipping edits that overlap edits
/// already planned.
fn merge_into(
    targets: &mut Vec<Target>,
    path: &FsPath,
    loaded: Loaded,
    extra: Vec<Edit>,
    language: Option<LanguageId>,
) {
    if let Some(target) = targets
        .iter_mut()
        .find(|target| target.path == path && target.base == Base::Disk(path.to_path_buf()))
    {
        for edit in extra {
            let overlaps = target
                .edits
                .iter()
                .any(|known| edit.start < known.end && known.start < edit.end);
            if !overlaps {
                target.edits.push(edit);
            }
        }
        target.edits.sort_by_key(|edit| edit.start);
        return;
    }
    targets.push(Target {
        path: path.to_path_buf(),
        action: TargetKind::Modify,
        etag: Some((path.to_path_buf(), loaded.etag)),
        base: Base::Disk(path.to_path_buf()),
        edits: extra,
        language,
    });
}

/// Replacements of the occurrences of `name` in the listed classes, or
/// `None` when the file is not text of the language family.
fn occurrence_changes(
    ctx: &ExecCtx,
    code: &dyn CodeService,
    path: &FsPath,
    language: &LanguageId,
    name: &str,
    to: &str,
    classes: &[SpanClass],
) -> Result<Option<Vec<TextChange>>> {
    let Ok(loaded) = read_text(ctx, path) else {
        return Ok(None);
    };
    if !loaded.text.contains(name) {
        return Ok(None);
    }
    let detected = code.language_of(Some(path), loaded.text.as_bytes());
    if detected.as_ref().map(family) != Some(family(language)) {
        return Ok(None);
    }
    let language = detected.as_ref().unwrap_or(language);
    let changes = code
        .references(loaded.text.as_bytes(), language, name)?
        .into_iter()
        .filter(|reference| classes.contains(&reference.class))
        .map(|reference| TextChange {
            range: crate::semantic::Location {
                path: path.to_path_buf(),
                start: reference.span.start,
                end: reference.span.end,
            },
            new_text: to.to_owned(),
        })
        .collect();
    Ok(Some(changes))
}

mod edit_application;
use self::edit_application::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
