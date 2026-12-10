// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::commands::read
// Responsibility:   The `code.read` stage.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `code.read` stage.
//!
//! The stage reads the definition of a named symbol instead of the whole file:
//! a function, a method, a class or a structure, a constant. The symbol is
//! searched in one file or in the files of a directory. Every definition found
//! is one `content` record with the lines of the definition, the range of
//! those lines and the `symbol` record of the definition, so the text report
//! shows the lines with the gutter of `read`.
//!
//! Syntax analysis finds the definitions of a file that has a grammar; a file
//! without a grammar is asked of the language server, and `source: lsp` asks
//! the server for every file. A name with several definitions gives all of
//! them, or, with `single: true`, the list of the candidates (`symbol`
//! records) without an error. A name without a definition fails with
//! `E_SYMBOL_NOT_FOUND` and the closest names.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use globset::{Glob, GlobMatcher};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FileKind, Follow};
use nurt_contracts::record::{Content, LineEnding, Symbol};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::services::{LanguageId, SymbolInfo, SymbolKind};
use nurt_contracts::stage::{
    BoundArgs, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput,
};
use nurt_contracts::value::{Range, Record, Size, Value};

use crate::commands::definition::shared::{self, Source};
use crate::definitions::{BodyParts, Wanted, body_parts, closest_names};
use crate::index::{SourceFilter, list_sources, read_source};
use crate::registry::Registry;
use crate::semantic::{SemanticProvider, SemanticScope};
use crate::symbols::records::{FileFacts, RecordFields, semantic_record, symbol_record};
use crate::symbols::{extract, parse_kind};

const COMMAND: &str = "code.read";

/// Most files named in the notes of a directory search.
const SAMPLE: usize = 5;

/// Implementation of `code.read`.
///
/// ```
/// use nurt_code::commands::read::CodeRead;
/// use nurt_contracts::stage::StageImpl;
///
/// let stage = CodeRead::new(None);
/// assert_eq!(stage.descriptor().command, "code.read");
/// assert!(stage.as_read().is_some());
/// ```
pub struct CodeRead {
    semantic: Option<Arc<dyn SemanticProvider>>,
    registry: &'static Registry,
}

impl CodeRead {
    /// Stage that asks `semantic` for files without a grammar; without a
    /// provider every answer comes from syntax analysis.
    #[must_use]
    pub fn new(semantic: Option<Arc<dyn SemanticProvider>>) -> Self {
        Self {
            semantic,
            registry: Registry::builtin(),
        }
    }
}

/// Parameters of one call.
struct Options {
    path: PathBuf,
    name: String,
    wanted: Wanted,
    kind: Option<SymbolKind>,
    context: usize,
    signature_only: bool,
    single: bool,
    glob: Option<GlobMatcher>,
    filter: SourceFilter,
    source: Source,
    language: Option<LanguageId>,
}

impl Options {
    /// Parses the options of the read from the arguments.
    fn parse(args: &BoundArgs, ctx: &ExecCtx, registry: &Registry) -> Result<Self> {
        let path = shared::path_arg(args, "path")?.ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                format!("`{COMMAND}` needs `path`: the file or the directory to search"),
            )
        })?;
        let name = shared::word_arg(args, "symbol")?.ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                format!("`{COMMAND}` needs `symbol`: the name of the symbol to read"),
            )
        })?;
        if name.trim().is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`symbol` is empty; give the name of a definition, such as `Stack.push`",
            ));
        }
        let context = match args.int("context")? {
            None => 0,
            Some(lines) => usize::try_from(lines).map_err(|_| {
                Error::new(
                    ErrorCode::InvalidValue,
                    format!("`context` must be 0 or more, not {lines}"),
                )
            })?,
        };
        Ok(Self {
            path: shared::resolve_path(ctx, &path)?,
            wanted: Wanted::parse(&name),
            name,
            kind: kind_arg(args)?,
            context,
            signature_only: args.bool("signature_only")?.unwrap_or(false),
            single: args.bool("single")?.unwrap_or(false),
            glob: glob_arg(args)?,
            filter: SourceFilter {
                globs: Vec::new(),
                exclude: texts(args, "exclude")?,
                presets: Vec::new(),
            },
            source: Source::from_args(args)?,
            language: language_arg(args, registry)?,
        })
    }
}

/// Returns the kind of the symbol from the arguments.
fn kind_arg(args: &BoundArgs) -> Result<Option<SymbolKind>> {
    match shared::word_arg(args, "kind")?.as_deref() {
        None | Some("any") => Ok(None),
        Some(text) => parse_kind(text).map(Some).ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("unknown symbol kind `{text}`; use a kind listed by the catalog or any"),
            )
        }),
    }
}

/// Returns the language from the arguments.
fn language_arg(args: &BoundArgs, registry: &Registry) -> Result<Option<LanguageId>> {
    match shared::word_arg(args, "language")?.as_deref() {
        None | Some("auto") => Ok(None),
        Some(name) => registry.resolve_name(name).map(Some).ok_or_else(|| {
            Error::new(
                ErrorCode::UnsupportedLanguage,
                format!("unknown language `{name}`; list the languages with `code.languages`"),
            )
        }),
    }
}

/// Returns the glob matcher from the arguments.
fn glob_arg(args: &BoundArgs) -> Result<Option<GlobMatcher>> {
    let text = match args.value("glob") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Glob(text) | Value::Text(text)) => text.clone(),
        Some(_) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!("`{COMMAND}` expects a glob for `glob`"),
            ));
        }
    };
    if text == "**" {
        return Ok(None);
    }
    Glob::new(&text)
        .map(|glob| Some(glob.compile_matcher()))
        .map_err(|error| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("invalid glob `{text}`: {error}"),
            )
        })
}

/// Returns the texts of the argument.
fn texts(args: &BoundArgs, name: &str) -> Result<Vec<String>> {
    let items = match args.value(name) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::List(items)) => items.clone(),
        Some(other) => vec![other.clone()],
    };
    items
        .into_iter()
        .map(|item| match item {
            Value::Text(text) | Value::Glob(text) | Value::Enum(text) => Ok(text),
            _ => Err(Error::new(
                ErrorCode::Type,
                format!("`{COMMAND}` expects a list of text for `{name}`"),
            )),
        })
        .collect()
}

/// File whose text was read for one search.
struct Loaded {
    path: PathBuf,
    text: String,
    /// Entity tag of the file, the form of `symbol` records.
    etag: String,
    /// Entity tag in the form of `read`, which `if_match` accepts.
    entity_tag: String,
    size: u64,
}

/// One definition found.
struct Hit {
    file: Arc<Loaded>,
    symbol: Symbol,
    /// First and last line of the whole definition, from 1.
    first: u64,
    last: u64,
    /// Bytes of the definition and of its body, when syntax analysis found
    /// them.
    bytes: Option<(usize, usize)>,
    body: Option<BodyParts>,
}

/// What the search of the files gave.
#[derive(Default)]
struct Search {
    hits: Vec<Hit>,
    known: Vec<SymbolInfo>,
    skipped: Vec<PathBuf>,
    searched: usize,
    truncated: bool,
}

impl CodeRead {
    /// Returns the files to read and whether the list was truncated.
    fn files(&self, ctx: &ExecCtx, options: &Options) -> Result<(Vec<PathBuf>, bool, bool)> {
        let fs = ctx.require_fs()?;
        let meta = fs.metadata(&AbsPath::new(options.path.clone())?, Follow::Follow)?;
        if meta.kind != FileKind::Directory {
            return Ok((vec![options.path.clone()], false, false));
        }
        let accept = |path: &Path| {
            let selected = options.glob.as_ref().is_none_or(|glob| {
                let relative = path.strip_prefix(&options.path).unwrap_or(path);
                glob.is_match(relative.to_string_lossy().replace('\\', "/"))
            });
            selected
                && (self.registry.detect_by_name(path).is_some()
                    || (self.semantic.is_some() && options.source != Source::Syntax))
        };
        let max = usize::try_from(ctx.config().code.index_max_files).unwrap_or(usize::MAX);
        let listing = list_sources(ctx, &options.path, &options.filter, &accept, max)?;
        Ok((listing.files, listing.truncated, true))
    }

    /// Searches the files according to the options.
    fn search(&self, ctx: &ExecCtx, options: &Options) -> Result<Search> {
        let (files, truncated, directory) = self.files(ctx, options)?;
        let mut search = Search {
            truncated,
            ..Search::default()
        };
        for path in &files {
            ctx.checkpoint()?;
            self.search_file(ctx, options, path, directory, false, &mut search)?;
        }
        if search.hits.is_empty() {
            for path in &files {
                ctx.checkpoint()?;
                self.search_file(ctx, options, path, directory, true, &mut search)?;
            }
        }
        Ok(search)
    }

    /// Loads the file and its syntax tree.
    fn load(&self, ctx: &ExecCtx, path: &Path) -> Result<Arc<Loaded>> {
        let source = read_source(ctx, path)?;
        let etag = source.entity_tag();
        let entity = etag.clone();
        let size = source.size;
        let text = String::from_utf8(source.bytes).map_err(|_| {
            Error::new(
                ErrorCode::Encoding,
                format!(
                    "{} is not UTF-8 text; read lines of it with `read`",
                    path.display()
                ),
            )
        })?;
        Ok(Arc::new(Loaded {
            path: path.to_path_buf(),
            text,
            etag,
            entity_tag: entity,
            size,
        }))
    }

    /// Adds the definitions of one file. With `collect` the file only adds
    /// its symbols to the names offered for a mistyped name.
    fn search_file(
        &self,
        ctx: &ExecCtx,
        options: &Options,
        path: &Path,
        directory: bool,
        collect: bool,
        search: &mut Search,
    ) -> Result<()> {
        let name_bytes = options.wanted.simple.as_bytes();
        let language = options.language.clone().or_else(|| {
            self.registry.detect_by_name(path).or_else(|| {
                read_head(ctx, path).and_then(|head| self.registry.detect(Some(path), &head))
            })
        });
        if let Some(language) = language.clone().filter(|_| options.source != Source::Lsp) {
            let loaded = match self.load(ctx, path) {
                Ok(loaded) => loaded,
                Err(_) if directory => {
                    search.skipped.push(path.to_path_buf());
                    return Ok(());
                }
                Err(error) => return Err(error),
            };
            if directory && !collect && !contains(loaded.text.as_bytes(), name_bytes) {
                search.searched += 1;
                return Ok(());
            }
            if !collect {
                search.searched += 1;
            }
            return self.syntax_file(options, &loaded, &language, collect, search);
        }
        if collect {
            return Ok(());
        }
        let directory_of = path
            .parent()
            .map_or_else(|| path.to_path_buf(), Path::to_path_buf);
        let scope = SemanticScope::new(directory_of);
        let served = shared::ask(self.semantic.as_deref(), options.source, ctx, |provider| {
            provider.document_symbols(ctx, &scope, path)
        })?;
        match served {
            Some(symbols) => {
                let name = language.as_ref().map_or_else(
                    || {
                        path.extension()
                            .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
                            .unwrap_or_default()
                    },
                    LanguageId::to_string,
                );
                let loaded = self.load(ctx, path)?;
                search.searched += 1;
                for symbol in &symbols {
                    let container_ok = options.wanted.container.as_deref().is_none_or(|wanted| {
                        symbol.container.as_deref().is_some_and(|actual| {
                            let actual = actual.replace("::", ".");
                            actual == wanted
                                || actual
                                    .strip_suffix(wanted)
                                    .is_some_and(|outer| outer.ends_with('.'))
                        })
                    });
                    let kind_ok = options.kind.is_none_or(|kind| {
                        crate::symbols::records::record_kind(kind) == symbol.kind
                    });
                    if symbol.name != options.wanted.simple || !container_ok || !kind_ok {
                        continue;
                    }
                    let record = semantic_record(
                        symbol,
                        &name,
                        &loaded.etag,
                        RecordFields {
                            signature: true,
                            references: None,
                        },
                    );
                    let last = if symbol.location.end.column <= 1 {
                        symbol.location.end.line.saturating_sub(1)
                    } else {
                        symbol.location.end.line
                    };
                    search.hits.push(Hit {
                        file: Arc::clone(&loaded),
                        symbol: record,
                        first: u64::from(symbol.location.start.line),
                        last: u64::from(last.max(symbol.location.start.line)),
                        bytes: None,
                        body: None,
                    });
                }
                Ok(())
            }
            None if directory => Ok(()),
            None => Err(Error::new(
                ErrorCode::UnsupportedLanguage,
                format!(
                    "no grammar for {}; list the languages with `code.languages`, give `language`, or use a file with a grammar",
                    path.display()
                ),
            )),
        }
    }

    /// Returns the syntax of the file for the options.
    fn syntax_file(
        &self,
        options: &Options,
        loaded: &Arc<Loaded>,
        language: &LanguageId,
        collect: bool,
        search: &mut Search,
    ) -> Result<()> {
        let parsed = self.registry.parse(language, loaded.text.as_bytes())?;
        let facts = FileFacts {
            path: &loaded.path,
            language,
            etag: &loaded.etag,
        };
        for info in extract(&parsed) {
            if collect {
                search.known.push(info);
                continue;
            }
            if !options.wanted.matches(&info) || options.kind.is_some_and(|kind| kind != info.kind)
            {
                continue;
            }
            let symbol = symbol_record(
                &info,
                &facts,
                RecordFields {
                    signature: true,
                    references: None,
                },
            );
            let body = body_parts(&parsed, &info);
            let start = usize::try_from(info.span.bytes.start).unwrap_or(0);
            let end = usize::try_from(info.span.bytes.end).unwrap_or(start);
            search.hits.push(Hit {
                file: Arc::clone(loaded),
                symbol,
                first: u64::from(info.span.start.line),
                last: last_line(&info),
                bytes: Some((start, end)),
                body,
            });
        }
        Ok(())
    }
}

/// First bytes of a file, for the detection of a language by content.
fn read_head(ctx: &ExecCtx, path: &Path) -> Option<Vec<u8>> {
    let fs = ctx.require_fs().ok()?;
    let mut handle = fs.open_read(&AbsPath::new(path.to_path_buf()).ok()?).ok()?;
    let mut head = vec![0_u8; 256];
    let read = std::io::Read::read(&mut handle, &mut head).ok()?;
    head.truncate(read);
    Some(head)
}

/// Returns whether the haystack contains the needle.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// Last line of a definition: the line of its last character.
fn last_line(info: &SymbolInfo) -> u64 {
    let end = info.span.end;
    let line = if end.column <= 1 && end.line > info.span.start.line {
        end.line - 1
    } else {
        end.line
    };
    u64::from(line)
}

/// Lines `first..=last` (from 1) of `text`, with their line endings.
fn lines_of(text: &str, first: u64, last: u64) -> String {
    let skip = usize::try_from(first.saturating_sub(1)).unwrap_or(usize::MAX);
    let take = usize::try_from(last.saturating_sub(first) + 1).unwrap_or(usize::MAX);
    text.split_inclusive('\n').skip(skip).take(take).collect()
}

/// Returns the line ending of the text.
fn line_ending_of(text: &str) -> LineEnding {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count();
    match (crlf, lf) {
        (_, 0) => LineEnding::None,
        (0, _) => LineEnding::Lf,
        (many, total) if many == total => LineEnding::Crlf,
        _ => LineEnding::Mixed,
    }
}

impl Hit {
    /// `content` record of the definition with the lines around it.
    fn content(&self, options: &Options) -> Result<Content> {
        let text = &self.file.text;
        let total = u64::try_from(text.split_inclusive('\n').count()).unwrap_or(u64::MAX);
        let mut first = self.first.max(1);
        let mut last = self.last.max(first).min(total.max(1));
        let mut shown = None;
        if options.signature_only
            && let (Some((start, _)), Some(body)) = (self.bytes, self.body)
            && body.start > start
        {
            let line_start = text[..start].rfind('\n').map_or(0, |at| at + 1);
            let header = text[line_start..body.start].trim_end();
            let lines = header.split_inclusive('\n').count().max(1);
            last = first + u64::try_from(lines).unwrap_or(1) - 1;
            shown = Some(header.to_owned());
        }
        let context = u64::try_from(options.context).unwrap_or(u64::MAX);
        let (from, to) = if shown.is_some() {
            (first, last)
        } else {
            (
                first.saturating_sub(context).max(1),
                last.saturating_add(context).min(total.max(1)),
            )
        };
        let body_text = match shown {
            Some(header) => header,
            None => lines_of(text, from, to),
        };
        first = from;
        last = to;
        let count = u64::try_from(body_text.split_inclusive('\n').count()).unwrap_or(0);
        let range = Range::new(
            Some(i64::try_from(first).unwrap_or(i64::MAX)),
            Some(i64::try_from(last).unwrap_or(i64::MAX)),
        )
        .map_err(|error| Error::new(ErrorCode::StageFailed, error.to_string()))?;
        Ok(Content {
            path: self.symbol.path.clone(),
            text: body_text,
            lines: count,
            size: Size::from_bytes(self.file.size),
            etag: self.file.entity_tag.clone(),
            encoding: "utf-8".to_owned(),
            bom: text.starts_with('\u{feff}'),
            line_ending: line_ending_of(text),
            range: Some(range),
            total_lines: Some(total),
            symbols: Some(vec![self.symbol.clone()]),
            ..Content::default()
        })
    }
}

impl CodeRead {
    /// Builds the records of the search.
    fn records(&self, ctx: &ExecCtx, options: &Options) -> Result<Vec<Record>> {
        let mut search = self.search(ctx, options)?;
        if search.truncated {
            let mut note = NotableEntry::new(Notable::SourceUnavailable);
            note.detail = Some(format!(
                "the file listing stopped at code.index_max_files ({}) files; narrow `path` or `glob`",
                ctx.config().code.index_max_files
            ));
            ctx.note(note);
        }
        if !search.skipped.is_empty() {
            let names: Vec<String> = search
                .skipped
                .iter()
                .take(SAMPLE)
                .map(|path| path.display().to_string())
                .collect();
            let mut note = NotableEntry::new(Notable::SourceUnavailable);
            note.count = Some(u64::try_from(search.skipped.len()).unwrap_or(u64::MAX));
            note.detail = Some(format!(
                "files that could not be read as text: {}",
                names.join(", ")
            ));
            ctx.note(note);
        }
        if search.hits.is_empty() {
            return Err(not_found(options, &search));
        }
        search.hits.sort_by(|left, right| {
            (left.symbol.path.as_str(), left.first).cmp(&(right.symbol.path.as_str(), right.first))
        });
        if options.single && search.hits.len() > 1 {
            return Ok(search
                .hits
                .iter()
                .map(|hit| Record::from(hit.symbol.clone()))
                .collect());
        }
        search
            .hits
            .iter()
            .map(|hit| hit.content(options).map(Record::from))
            .collect()
    }
}

/// Error of a name without a definition, with the closest names.
fn not_found(options: &Options, search: &Search) -> Error {
    let names = closest_names(&options.wanted, search.known.iter());
    let shown = options.path.display();
    let mut message = if search.searched == 0 && search.known.is_empty() {
        format!(
            "`{}` was not found: no file with a supported language was searched under {shown}",
            options.name
        )
    } else {
        format!("`{}` is not defined under {shown}", options.name)
    };
    if names.is_empty() {
        message.push_str("; list the symbols with `code.outline` or `code.symbols`");
    } else {
        message = format!("{message}; closest names: {}", names.join(", "));
    }
    let mut error = Error::new(ErrorCode::SymbolNotFound, message).with_found(options.name.clone());
    if !names.is_empty() {
        error = error.with_expected(serde_json::json!(names));
        if let Some(best) = names.first() {
            error = error.with_fix(format!(
                "code.read \"{}\" \"{best}\"",
                options.path.display()
            ));
        }
    }
    error
}

impl StageImpl for CodeRead {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for CodeRead {
    /// Executes the stage and returns the records.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let options = Options::parse(args, ctx, self.registry)?;
        let records = self.records(ctx, &options)?;
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: lines are cut with their endings.
    #[test]
    fn lines_are_cut_with_their_endings() {
        let text = "a\nb\r\nc\nd";
        assert_eq!(lines_of(text, 2, 3), "b\r\nc\n");
        assert_eq!(lines_of(text, 4, 9), "d");
        assert_eq!(lines_of(text, 1, 1), "a\n");
    }

    /// Covers the case: line endings are classified.
    #[test]
    fn line_endings_are_classified() {
        assert_eq!(line_ending_of("a\nb\n"), LineEnding::Lf);
        assert_eq!(line_ending_of("a\r\nb\r\n"), LineEnding::Crlf);
        assert_eq!(line_ending_of("a\r\nb\n"), LineEnding::Mixed);
        assert_eq!(line_ending_of("ab"), LineEnding::None);
    }

    /// Covers the case: a needle is found in bytes.
    #[test]
    fn a_needle_is_found_in_bytes() {
        assert!(contains(b"fn push()", b"push"));
        assert!(!contains(b"fn pop()", b"push"));
        assert!(contains(b"", b""));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
