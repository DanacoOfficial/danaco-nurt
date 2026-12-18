// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::search
// Responsibility:   The `search` command: search file content for literal text, regular expressions or syntax patterns.
// Dependencies:     nurt_contracts, nurt_testkit, nurt_text
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `search` command: search file content for literal text, regular
//! expressions or syntax patterns.
//!
//! The source form walks the given files and directories with the walker of
//! this crate (`glob`, `exclude`, `exclude_preset`, `hidden`, `gitignore`)
//! and keeps the files selected by `file_type` and `exclude_file_type`. The
//! stage form searches the files of input `entry` records (a directory is
//! walked as in the source form), the text of input `content` records and
//! the text of input `line` records.
//!
//! A file is read whole, through the mapping of the file system when it
//! offers one. Binary files are skipped and counted unless `binary: text` is
//! given. Text in an encoding other than UTF-8 is decoded before matching;
//! byte offsets in `match` records still count bytes of the file as stored.
//! A file larger than the text limit of the execution and not mapped by the
//! file system is searched as a stream of UTF-8 bytes.
//!
//! With `output: matches` every matching line is one `match` record with the
//! position of its first match; with `only_matching` every match is one
//! record. `output: counts` gives one record per file (per pattern with a
//! list of patterns) whose `count` is the number of matches, `files` and
//! `unmatched` give `entry` records with `match_count`.
//!
//! Results follow `sort`: `path` keeps the order of the walk (roots in the
//! order given, then depth first by name) or of the input records and is
//! produced lazily; `modified`, `count` and `rank` search every file first.
//! Files are searched in parallel by up to [`Limits::threads`] threads; the
//! order of the results does not depend on the number of threads.
//!
//! `scope`, `enclosing` and `mode: syntax` use the code service of the
//! execution context. Without the service `scope` other than `any` and
//! `mode: syntax` fail with `E_UNSUPPORTED`, and `enclosing` adds no
//! `container`. A file whose language is unknown counts as code only.
//!
//! [`Limits::threads`]: nurt_contracts::stage::Limits::threads

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, Read};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Follow, FsError, FsErrorKind, ReadHandle};
use nurt_contracts::record::{
    self, Content, Entry, EntryType, Line, Match, MatchContainer, MatchPart, RegexEngine,
};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::services::{
    ClassifiedSpan, CodeService, LanguageId, SpanClass, SymbolKind, SyntaxMatch, SyntaxPattern,
    TextCodecService, TextEncoding,
};
use nurt_contracts::stage::{
    BoundArgs, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_text::codec::decode;
use nurt_text::search::{
    self as text_search, Hit, Pattern, SearchOptions, Searcher, Summary, regex_crosses_lines,
};

use super::file_types::TypeFilter;
use super::lines::{LineNumbers, OffsetMapper, record_etag};
use crate::common::entry::entry_record;
use crate::common::notable::counted;
use crate::common::params::{WalkFilters, walk_filters};
use crate::common::path::{path_field, path_list_arg, record_path, resolve};
use crate::common::text::text_codec;
use crate::walk::{KindFilter, WalkItem, WalkOptions, Walker};

/// Name of the command.
const COMMAND: &str = "search";

const PATTERN: &str = "pattern";
const PATH: &str = "path";
const GLOB: &str = "glob";
const MODE: &str = "mode";
const CASE_SENSITIVE: &str = "case_sensitive";
const WHOLE_WORD: &str = "whole_word";
const MULTILINE: &str = "multiline";
const INVERT: &str = "invert";
const ONLY_MATCHING: &str = "only_matching";
const TRIM: &str = "trim";
const DEDUPE: &str = "dedupe";
const SCOPE: &str = "scope";
const ENCLOSING: &str = "enclosing";
const MAX_LINE: &str = "max_line";
const CONTEXT: &str = "context";
const BEFORE: &str = "before";
const AFTER: &str = "after";
const OUTPUT: &str = "output";
const MAX_PER_FILE: &str = "max_per_file";
const BINARY: &str = "binary";
const WHITESPACE: &str = "whitespace";
const LANGUAGE: &str = "language";
const FILE_TYPE: &str = "file_type";
const EXCLUDE_FILE_TYPE: &str = "exclude_file_type";
const SORT: &str = "sort";
const ADAPTIVE: &str = "adaptive";

/// Default of `glob`: every file.
const DEFAULT_GLOB: &str = "**";
/// Default of `max_line`, in characters.
const DEFAULT_MAX_LINE: usize = 500;
/// Files handed to the threads at once, per thread.
const BATCH_PER_THREAD: usize = 16;
/// Bytes examined for binary content before a file is searched as a stream.
const STREAM_PREFIX: usize = 64 * 1024;

/// Fields of `match` records filled from capture groups.
const GROUP_FIELDS: [&str; 2] = ["groups", "named"];

/// Byte order marks of UTF-16 text: little endian, then big endian.
const UTF16_LE_MARK: [u8; 2] = [0xFF, 0xFE];
const UTF16_BE_MARK: [u8; 2] = [0xFE, 0xFF];

/// `prefix` without the character its end cuts in two: the detection of a
/// large file sees whole characters, as a cut one reads as damaged text and
/// can make the file look binary.
fn whole_characters(prefix: &[u8]) -> &[u8] {
    let big_endian = if prefix.starts_with(&UTF16_LE_MARK) {
        Some(false)
    } else if prefix.starts_with(&UTF16_BE_MARK) {
        Some(true)
    } else {
        None
    };
    if let Some(big_endian) = big_endian {
        let units = prefix.get(..prefix.len() & !1).unwrap_or_default();
        let cut_pair = units.last_chunk::<2>().is_some_and(|bytes| {
            let unit = if big_endian {
                u16::from_be_bytes(*bytes)
            } else {
                u16::from_le_bytes(*bytes)
            };
            (0xD800..0xDC00).contains(&unit)
        });
        return units
            .get(..units.len() - if cut_pair { 2 } else { 0 })
            .unwrap_or_default();
    }
    match std::str::from_utf8(prefix) {
        Err(error) if error.error_len().is_none() => {
            prefix.get(..error.valid_up_to()).unwrap_or_default()
        }
        _ => prefix,
    }
}

/// Stage of the `search` command.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Search;

/// Stage implementations of this module.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Search)]
}

impl StageImpl for Search {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![
                RecordKind::Entry,
                RecordKind::Content,
                RecordKind::Line,
            ]),
        }
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Search {
    /// Runs the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let params = Params::read(args, ctx)?;
        let matcher = Matcher::new(&params)?;
        // A syntax pattern of a given language is compiled before any file is
        // read, so a pattern that does not parse fails with `E_PATTERN_SYNTAX`
        // also when no file of the language is found.
        if let (Matcher::Syntax(syntax), Some(language), Some(service)) =
            (&matcher, &params.language, ctx.code())
        {
            syntax.compiled(service, language, true, ctx)?;
        }
        let run = Arc::new(Run::new(params, matcher, ctx));
        let source = input.is_none();
        let results: ResultIter<'a> = if source {
            let roots = path_list_arg(args, PATH, ctx)?;
            if roots.is_empty() {
                return Err(Error::new(
                    ErrorCode::MissingParam,
                    format!("`{COMMAND}` needs files or directories: give `{PATH}`"),
                ));
            }
            let jobs = run.collect_jobs(&roots)?;
            Box::new(FileScanner::new(Arc::clone(&run), jobs))
        } else {
            Box::new(InputScanner::new(Arc::clone(&run), input.into_records()?))
        };
        let mut emitter = Emitter::new(run, results);
        if source && emitter.collects_all() {
            emitter.prepare_all()?;
        }
        Ok(StageOutput::records(RecordStream::new(emitter)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Auto,
    Literal,
    Regex,
    Syntax,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Output {
    Matches,
    Files,
    Counts,
    Unmatched,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Any,
    Code,
    Comments,
    Strings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whitespace {
    Exact,
    Trailing,
    Indent,
    Normalize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortKey {
    Path,
    Modified,
    Count,
    Rank,
}

const MODES: [(&str, Mode); 4] = [
    ("auto", Mode::Auto),
    ("literal", Mode::Literal),
    ("regex", Mode::Regex),
    ("syntax", Mode::Syntax),
];
const OUTPUTS: [(&str, Output); 4] = [
    ("matches", Output::Matches),
    ("files", Output::Files),
    ("counts", Output::Counts),
    ("unmatched", Output::Unmatched),
];
const SCOPES: [(&str, Scope); 4] = [
    ("any", Scope::Any),
    ("code", Scope::Code),
    ("comments", Scope::Comments),
    ("strings", Scope::Strings),
];
const WHITESPACES: [(&str, Whitespace); 4] = [
    ("exact", Whitespace::Exact),
    ("trailing", Whitespace::Trailing),
    ("indent", Whitespace::Indent),
    ("normalize", Whitespace::Normalize),
];
const SORTS: [(&str, SortKey); 4] = [
    ("path", SortKey::Path),
    ("modified", SortKey::Modified),
    ("count", SortKey::Count),
    ("rank", SortKey::Rank),
];
const BINARIES: [(&str, bool); 2] = [("skip", false), ("text", true)];

/// One pattern of the search.
#[derive(Debug, Clone)]
struct PatternSpec {
    pattern: Pattern,
    /// The pattern is a regular expression as written.
    regex: bool,
    /// Source text, for syntax patterns.
    source: String,
}

/// Parameters of one execution.
#[derive(Debug, Clone)]
struct Params {
    patterns: Vec<PatternSpec>,
    listed: bool,
    mode: Mode,
    options: SearchOptions,
    multiline: bool,
    invert: bool,
    only_matching: bool,
    trim: bool,
    dedupe: bool,
    scope: Scope,
    enclosing: bool,
    language: Option<LanguageId>,
    before: usize,
    after: usize,
    max_line: usize,
    max_per_file: Option<u64>,
    output: Output,
    binary_text: bool,
    globs: Vec<String>,
    filters: WalkFilters,
    types: TypeFilter,
    sort: SortKey,
    adaptive: bool,
    groups: bool,
}

impl Params {
    /// Reads the parameters of the search from the arguments.
    fn read(args: &BoundArgs, ctx: &ExecCtx) -> Result<Self> {
        let mode = choice(args, MODE, &MODES)?;
        let whitespace = choice(args, WHITESPACE, &WHITESPACES)?;
        let (patterns, listed) = read_patterns(args, mode, whitespace)?;
        let multiline = flag(args, MULTILINE, false)?
            || patterns.iter().any(|spec| {
                mode != Mode::Syntax
                    && if spec.regex {
                        regex_crosses_lines(&spec.source)
                    } else {
                        spec.source.contains('\n')
                    }
            });
        let context = amount(args, CONTEXT)?.unwrap_or(0);
        let mut params = Self {
            listed,
            mode,
            multiline,
            invert: flag(args, INVERT, false)?,
            only_matching: flag(args, ONLY_MATCHING, false)?,
            trim: flag(args, TRIM, false)?,
            dedupe: flag(args, DEDUPE, false)?,
            scope: choice(args, SCOPE, &SCOPES)?,
            enclosing: flag(args, ENCLOSING, false)?,
            language: language_param(args)?,
            before: amount(args, BEFORE)?.unwrap_or(context),
            after: amount(args, AFTER)?.unwrap_or(context),
            max_line: amount(args, MAX_LINE)?.unwrap_or(DEFAULT_MAX_LINE),
            max_per_file: amount(args, MAX_PER_FILE)?
                .filter(|&limit| limit > 0)
                .map(|limit| u64::try_from(limit).unwrap_or(u64::MAX)),
            output: choice(args, OUTPUT, &OUTPUTS)?,
            binary_text: choice(args, BINARY, &BINARIES)?,
            globs: text_list(args, GLOB)?,
            filters: walk_filters(args)?,
            types: TypeFilter::new(
                &text_list(args, FILE_TYPE)?,
                &text_list(args, EXCLUDE_FILE_TYPE)?,
                FILE_TYPE,
                EXCLUDE_FILE_TYPE,
            )?,
            sort: choice(args, SORT, &SORTS)?,
            adaptive: flag(args, ADAPTIVE, false)?,
            groups: GROUP_FIELDS
                .iter()
                .any(|field| ctx.demand().fields.wants(field)),
            options: SearchOptions::new(),
            patterns,
        };
        if params.globs.is_empty() {
            params.globs.push(DEFAULT_GLOB.to_owned());
        }
        params.check(args, ctx)?;
        params.options = params.search_options(
            flag(args, CASE_SENSITIVE, true)?,
            flag(args, WHOLE_WORD, false)?,
        );
        Ok(params)
    }

    /// Checks the parameters against the arguments and the context.
    fn check(&self, args: &BoundArgs, ctx: &ExecCtx) -> Result<()> {
        let needs_code = self.scope != Scope::Any || self.mode == Mode::Syntax;
        if needs_code && ctx.code().is_none() {
            let name = if self.mode == Mode::Syntax {
                MODE
            } else {
                SCOPE
            };
            return Err(Error::new(
                ErrorCode::Unsupported,
                format!(
                    "`{name}` needs the code command group, which is not loaded: search with `{SCOPE}: any` and a text pattern"
                ),
            ));
        }
        if self.invert && needs_code {
            let other = if self.mode == Mode::Syntax {
                MODE
            } else {
                SCOPE
            };
            return Err(Error::new(
                ErrorCode::ParamConflict,
                format!(
                    "`{}` cannot combine `{INVERT}` with `{other}`: leave out one of them",
                    args.command()
                ),
            ));
        }
        Ok(())
    }

    /// Whether `max_per_file` is applied after the matches are filtered by
    /// scope, instead of by the searcher.
    fn filters_matches(&self) -> bool {
        self.scope != Scope::Any
    }

    /// Builds the search options for the case and the word settings.
    fn search_options(&self, case_sensitive: bool, whole_word: bool) -> SearchOptions {
        let searcher_limit = match self.output {
            _ if self.filters_matches() => None,
            Output::Unmatched => Some(1),
            _ => self.max_per_file,
        };
        SearchOptions::new()
            .case_sensitive(case_sensitive)
            .whole_word(whole_word)
            .multiline(self.multiline)
            .invert(self.invert)
            .only_matching(self.only_matching)
            .before(self.before)
            .after(self.after)
            .max_line(self.max_line)
            .max_per_file(searcher_limit)
    }
}

/// Reads the patterns given in the arguments.
fn read_patterns(
    args: &BoundArgs,
    mode: Mode,
    whitespace: Whitespace,
) -> Result<(Vec<PatternSpec>, bool)> {
    let (items, listed) = match args.require(PATTERN)? {
        Value::List(items) => (items.iter().collect::<Vec<_>>(), true),
        value => (vec![value], false),
    };
    if items.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`{COMMAND}` needs at least one pattern in `{PATTERN}`"),
        ));
    }
    let specs = items
        .into_iter()
        .map(|item| pattern_spec(item, mode, whitespace))
        .collect::<Result<Vec<_>>>()?;
    Ok((specs, listed))
}

/// Builds the specification of a pattern from the value.
fn pattern_spec(value: &Value, mode: Mode, whitespace: Whitespace) -> Result<PatternSpec> {
    let literal = |text: &str| match whitespace {
        Whitespace::Exact => Pattern::literal(text),
        tolerance => Pattern::regex(tolerant_regex(text, tolerance)),
    };
    let (pattern, regex, source) = match (value, mode) {
        (Value::Text(text) | Value::Enum(text), Mode::Regex) => {
            (Pattern::regex(text.as_str()), true, text)
        }
        (Value::Text(text) | Value::Enum(text), _) => (literal(text), false, text),
        (Value::Regex(regex), Mode::Literal) => (literal(&regex.pattern), false, &regex.pattern),
        (Value::Regex(_), Mode::Syntax) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!("a syntax pattern of `{COMMAND}` is text, not a regular expression"),
            ));
        }
        (Value::Regex(regex), _) => (
            Pattern::regex_with_flags(regex.pattern.as_str(), regex.flags),
            true,
            &regex.pattern,
        ),
        _ => {
            return Err(Error::new(
                ErrorCode::Type,
                format!("`{COMMAND}` expects text or a regular expression for `{PATTERN}`"),
            ));
        }
    };
    Ok(PatternSpec {
        pattern,
        regex,
        source: source.clone(),
    })
}

/// Regular expression of a literal that tolerates differences of spaces and
/// tabs: at the end of every line (`trailing`), at the start of every line
/// (`indent`), or in every run of white space (`normalize`).
fn tolerant_regex(text: &str, whitespace: Whitespace) -> String {
    const BLANKS: &str = "[ \\t]*";
    let lines = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .map(|line| match whitespace {
            Whitespace::Exact => escape(line),
            Whitespace::Trailing => format!("{}{BLANKS}", escape(line.trim_end())),
            Whitespace::Indent => format!("{BLANKS}{}{BLANKS}", escape(line.trim())),
            Whitespace::Normalize => {
                let words: Vec<String> = line.split_whitespace().map(escape).collect();
                format!("{BLANKS}{}{BLANKS}", words.join("[ \\t]+"))
            }
        })
        .collect::<Vec<_>>();
    lines.join("\\r?\\n")
}

/// Escapes the characters with a meaning in regular expressions.
fn escape(text: &str) -> String {
    const SPECIAL: &str = "\\.+*?()|[]{}^$#&-~";
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if SPECIAL.contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Returns the flag given in the arguments, or the default.
fn flag(args: &BoundArgs, name: &str, default: bool) -> Result<bool> {
    Ok(args.bool(name)?.unwrap_or(default))
}

/// Returns the amount given in the arguments.
fn amount(args: &BoundArgs, name: &str) -> Result<Option<usize>> {
    match args.int(name)? {
        None => Ok(None),
        Some(number) if number >= 0 => Ok(Some(usize::try_from(number).unwrap_or(usize::MAX))),
        Some(number) => Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`{name}` cannot be negative, not {number}: give 0 or more"),
        )
        .with_found(number.to_string())),
    }
}

/// Returns the choice of the argument from the table.
fn choice<T: Copy>(args: &BoundArgs, name: &str, table: &[(&str, T)]) -> Result<T> {
    let text = match args.value(name) {
        None | Some(Value::Null) => None,
        Some(Value::Text(text) | Value::Enum(text)) => Some(text.as_str()),
        Some(_) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`{}` expects a value of the enumeration for `{name}`",
                    args.command()
                ),
            ));
        }
    };
    let found = match text {
        None => table.first(),
        Some(text) => table.iter().find(|(label, _)| *label == text),
    };
    found.map(|(_, value)| *value).ok_or_else(|| {
        let labels: Vec<&str> = table.iter().map(|(label, _)| *label).collect();
        let given = text.unwrap_or_default();
        Error::new(
            ErrorCode::UnknownValue,
            format!(
                "`{given}` is not a value of `{name}`: use one of {}",
                labels.join(", ")
            ),
        )
        .with_found(given)
        .with_expected(serde_json::json!(labels))
    })
}

/// Returns the list of texts given in the argument.
fn text_list(args: &BoundArgs, name: &str) -> Result<Vec<String>> {
    let item = |value: &Value| match value {
        Value::Glob(text) | Value::Text(text) | Value::Enum(text) => Ok(text.clone()),
        _ => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{}` expects text or a list of texts for `{name}`",
                args.command()
            ),
        )),
    };
    match args.value(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::List(items)) => items.iter().map(item).collect(),
        Some(value) => item(value).map(|text| vec![text]),
    }
}

/// Returns the language given in the arguments.
fn language_param(args: &BoundArgs) -> Result<Option<LanguageId>> {
    let Some(text) = args.text(LANGUAGE)? else {
        return Ok(None);
    };
    LanguageId::new(text.trim().to_lowercase())
        .map(Some)
        .map_err(|_| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("`{text}` is not a language name: give a name such as rust or python"),
            )
            .with_found(text)
        })
}

/// Compiled patterns.
enum Matcher {
    Text {
        searcher: Box<Searcher>,
        engines: Vec<Option<RegexEngine>>,
    },
    Syntax(SyntaxSearch),
}

impl Matcher {
    /// Creates the matcher from the parameters.
    fn new(params: &Params) -> Result<Self> {
        if params.mode == Mode::Syntax {
            return Ok(Self::Syntax(SyntaxSearch {
                sources: params
                    .patterns
                    .iter()
                    .map(|spec| spec.source.clone())
                    .collect(),
                compiled: Mutex::new(HashMap::new()),
            }));
        }
        let patterns: Vec<Pattern> = params
            .patterns
            .iter()
            .map(|spec| spec.pattern.clone())
            .collect();
        let searcher = Searcher::new(&patterns, params.options.clone()).map_err(|error| {
            let found = match &error {
                text_search::SearchError::Pattern { pattern, .. }
                | text_search::SearchError::TooLarge { pattern, .. } => params
                    .patterns
                    .get(*pattern)
                    .map(|spec| spec.source.clone()),
                _ => None,
            };
            let converted = Error::new(error.code(), error.to_string());
            match found {
                Some(source) => converted.with_found(source),
                None => converted,
            }
        })?;
        let engines = params
            .patterns
            .iter()
            .enumerate()
            .map(|(index, spec)| {
                if spec.regex {
                    searcher.engine(index)
                } else {
                    None
                }
            })
            .collect();
        Ok(Self::Text {
            searcher: Box::new(searcher),
            engines,
        })
    }
}

type CompiledPatterns = Arc<Vec<Box<dyn SyntaxPattern>>>;

/// Syntax patterns, compiled once per language.
struct SyntaxSearch {
    sources: Vec<String>,
    compiled: Mutex<HashMap<String, CompiledPatterns>>,
}

impl SyntaxSearch {
    /// Patterns compiled for `language`. A pattern that does not compile
    /// fails when the language was given; for a detected language the files
    /// of the language are not searched and the note `nothing_matched` says
    /// why, once per language.
    fn compiled(
        &self,
        service: &dyn CodeService,
        language: &LanguageId,
        given: bool,
        ctx: &ExecCtx,
    ) -> Result<CompiledPatterns> {
        let mut cache = self.compiled.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(patterns) = cache.get(language.as_str()) {
            return Ok(Arc::clone(patterns));
        }
        let compiled: Result<Vec<_>> = self
            .sources
            .iter()
            .map(|source| service.compile_pattern(source, language))
            .collect();
        let patterns = match compiled {
            Ok(patterns) => Arc::new(patterns),
            Err(error) if given => return Err(error),
            Err(error) => {
                ctx.note(NotableEntry {
                    detail: Some(format!(
                        "the syntax pattern does not parse as {name}, so the {name} files were not searched: {}; write a complete construct of the language or give `language:`",
                        error.message,
                        name = language.as_str()
                    )),
                    ..NotableEntry::new(Notable::NothingMatched)
                });
                Arc::new(Vec::new())
            }
        };
        cache.insert(language.as_str().to_owned(), Arc::clone(&patterns));
        Ok(patterns)
    }
}

/// File of the source form to search.
#[derive(Debug, Clone)]
struct FileJob {
    path: AbsPath,
    modified_ns: i64,
}

/// Match of one pattern, with offsets in the file.
#[derive(Debug, Clone, Default)]
struct FoundMatch {
    pattern: usize,
    start: u64,
    end: u64,
    line: u64,
    column: u64,
    end_line: u64,
    end_column: u64,
    text: String,
    engine: Option<RegexEngine>,
    groups: Option<Vec<Option<String>>>,
    named: Option<Vec<(String, Option<String>)>>,
    container: Option<MatchContainer>,
}

/// Line or block of lines with its matches; a line without matches with
/// `invert`.
#[derive(Debug, Clone, Default)]
struct Found {
    line: u64,
    start: u64,
    end: u64,
    text: String,
    before: Vec<String>,
    after: Vec<String>,
    matches: Vec<FoundMatch>,
}

/// Hits of one file or input record.
#[derive(Debug, Clone, Default)]
struct Scan {
    hits: Vec<Found>,
    per_pattern: Vec<u64>,
    matches: u64,
    truncated: u64,
    backtracked: u64,
    cut: Vec<(u64, String)>,
}

impl Scan {
    /// Creates the totals for the number of patterns.
    fn new(patterns: usize) -> Self {
        Self {
            per_pattern: vec![0; patterns],
            ..Self::default()
        }
    }

    /// Adds the matches of the found entry to the totals.
    fn push(&mut self, found: Found) {
        for found_match in &found.matches {
            if let Some(count) = self.per_pattern.get_mut(found_match.pattern) {
                *count += 1;
            }
        }
        self.matches += byte_count(found.matches.len());
        self.hits.push(found);
    }

    /// Merges the other totals into these totals.
    fn merge(&mut self, other: Self) {
        for (total, count) in self.per_pattern.iter_mut().zip(other.per_pattern) {
            *total += count;
        }
        self.matches += other.matches;
        self.truncated += other.truncated;
        self.backtracked += other.backtracked;
        self.cut.extend(other.cut);
        self.hits.extend(other.hits);
    }

    /// Finishes the totals with the summary of the scan.
    fn finish(&mut self, summary: &Summary) {
        self.truncated += summary.truncated_lines;
        self.backtracked += summary.backtrack_limit_hits;
    }

    /// Units counted by `max_per_file`: matches with `only_matching`,
    /// otherwise hits.
    fn limited_units(&self, only_matching: bool) -> u64 {
        if only_matching {
            self.matches
        } else {
            byte_count(self.hits.len())
        }
    }
}

/// Searched file or input record.
#[derive(Debug, Clone)]
struct FileResult {
    path: AbsPath,
    etag: String,
    modified_ns: i64,
    scan: Scan,
}

impl FileResult {
    /// Matches, or lines without a match with `invert`.
    fn total(&self, invert: bool) -> u64 {
        if invert {
            byte_count(self.scan.hits.len())
        } else {
            self.scan.matches
        }
    }

    /// Returns the number of patterns that matched.
    fn patterns_matched(&self) -> usize {
        self.scan
            .per_pattern
            .iter()
            .filter(|&&count| count > 0)
            .count()
    }
}

/// What became of one file.
enum FileOutcome {
    Searched(FileResult),
    Binary,
    Denied,
    Vanished,
}

/// Conversion of offsets in the searched text to offsets in the file.
struct Placement<'t> {
    text: &'t str,
    mapper: OffsetMapper,
    numbers: LineNumbers,
}

impl<'t> Placement<'t> {
    /// Creates the view of the text shifted by the offset.
    fn shifted(shift: u64, numbers: LineNumbers) -> Self {
        Self {
            text: "",
            mapper: OffsetMapper::shifted(shift),
            numbers,
        }
    }

    /// Creates the view of the decoded text.
    fn decoded(text: &'t str, mapper: OffsetMapper, numbers: LineNumbers) -> Self {
        Self {
            text,
            mapper,
            numbers,
        }
    }

    /// Maps the line of the searched text, from 1, to the line of the file.
    fn line(&self, line: u64) -> u64 {
        self.numbers.file_line(line)
    }

    /// Maps the offset to the offset in the original bytes.
    fn offset(&mut self, offset: u64) -> u64 {
        self.mapper
            .map(self.text, usize::try_from(offset).unwrap_or(usize::MAX))
    }
}

/// Lexical classes and enclosing symbols of one searched text.
struct CodeView<'c> {
    service: &'c dyn CodeService,
    bytes: &'c [u8],
    language: Option<LanguageId>,
    spans: Option<Vec<ClassifiedSpan>>,
    scope: Scope,
    enclosing: bool,
}

impl CodeView<'_> {
    /// Whether a match starting at `offset` lies in the requested scope.
    fn accepts(&self, offset: u64) -> bool {
        let wanted = match self.scope {
            Scope::Any => return true,
            Scope::Code => SpanClass::Code,
            Scope::Comments => SpanClass::Comment,
            Scope::Strings => SpanClass::String,
        };
        let class = self
            .spans
            .as_deref()
            .map_or(SpanClass::Code, |spans| class_at(spans, offset));
        class == wanted
    }

    /// Returns the symbol that contains the offset.
    fn container(&self, offset: u64, numbers: &LineNumbers) -> Option<MatchContainer> {
        if !self.enclosing {
            return None;
        }
        let language = self.language.as_ref()?;
        let symbol = self
            .service
            .enclosing(self.bytes, language, offset)
            .ok()
            .flatten()?;
        let name = match symbol.container {
            Some(container) => format!("{container}.{}", symbol.name),
            None => symbol.name,
        };
        Some(MatchContainer {
            name,
            kind: symbol_kind(symbol.kind),
            line: numbers.file_line(u64::from(symbol.span.start.line)),
            end_line: Some(numbers.file_line(u64::from(symbol.span.end.line))),
        })
    }
}

/// Returns the class of the span at the offset.
fn class_at(spans: &[ClassifiedSpan], offset: u64) -> SpanClass {
    let index = spans.partition_point(|span| span.bytes.end <= offset);
    spans
        .get(index)
        .filter(|span| span.bytes.contains(offset))
        .map_or(SpanClass::Code, |span| span.class)
}

/// Converts the kind of the symbol into the kind of the record.
fn symbol_kind(kind: SymbolKind) -> record::SymbolKind {
    match kind {
        SymbolKind::Function => record::SymbolKind::Function,
        SymbolKind::Method => record::SymbolKind::Method,
        SymbolKind::Class => record::SymbolKind::Class,
        SymbolKind::Struct => record::SymbolKind::Struct,
        SymbolKind::Interface => record::SymbolKind::Interface,
        SymbolKind::Enum => record::SymbolKind::Enum,
        SymbolKind::Variable => record::SymbolKind::Variable,
        SymbolKind::Constant => record::SymbolKind::Constant,
        SymbolKind::Field => record::SymbolKind::Field,
        SymbolKind::Module => record::SymbolKind::Module,
        SymbolKind::Type => record::SymbolKind::Type,
        SymbolKind::Macro => record::SymbolKind::Macro,
        _ => record::SymbolKind::Other,
    }
}

/// Start offsets of the lines of a text.
struct LineTable<'h> {
    bytes: &'h [u8],
    starts: Vec<usize>,
}

impl<'h> LineTable<'h> {
    /// Creates the index of the lines of the bytes.
    fn new(bytes: &'h [u8]) -> Self {
        let mut starts = vec![0];
        starts.extend(
            bytes
                .iter()
                .enumerate()
                .filter(|(_, byte)| **byte == b'\n')
                .map(|(index, _)| index + 1)
                .filter(|&start| start < bytes.len()),
        );
        Self { bytes, starts }
    }

    /// Returns the number of lines.
    fn count(&self) -> u64 {
        if self.bytes.is_empty() {
            0
        } else {
            byte_count(self.starts.len())
        }
    }

    /// Content of line `no`, from 1, without its line ending.
    fn line(&self, no: u64) -> &'h [u8] {
        let index = usize::try_from(no.saturating_sub(1)).unwrap_or(usize::MAX);
        let Some(&start) = self.starts.get(index) else {
            return &[];
        };
        let end = self
            .starts
            .get(index + 1)
            .map_or(self.bytes.len(), |next| next - 1);
        let line = self.bytes.get(start..end).unwrap_or_default();
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        line.strip_suffix(b"\r").unwrap_or(line)
    }
}

/// Text of a line shortened to `max` characters with a marker of the
/// characters left out; 0 keeps the line whole.
fn shorten(bytes: &[u8], max: usize) -> (String, bool) {
    let text = String::from_utf8_lossy(bytes);
    let total = text.chars().count();
    if max == 0 || total <= max {
        return (text.into_owned(), false);
    }
    let mut shown: String = text.chars().take(max).collect();
    shown.push_str(&format!(" [{} characters omitted]", total - max));
    (shown, true)
}

/// Converts the length to an unsigned number, saturating at the maximum.
fn byte_count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// Counters reported as notable entries when the stream ends.
#[derive(Debug, Default)]
struct Totals {
    binary: AtomicU64,
    denied: AtomicU64,
    truncated: AtomicU64,
    backtracked: AtomicU64,
    cut: Mutex<Vec<nurt_contracts::continuation::CutLine>>,
}

/// State of one execution, shared by the producers of results and records.
struct Run<'a> {
    params: Params,
    matcher: Matcher,
    ctx: &'a ExecCtx,
    totals: Totals,
}

impl Drop for Run<'_> {
    /// Reports the notes about the totals when the value is dropped.
    fn drop(&mut self) {
        let entries = [
            (Notable::BinarySkipped, &self.totals.binary),
            (Notable::PermissionDeniedSkipped, &self.totals.denied),
            (Notable::TruncatedLines, &self.totals.truncated),
            (Notable::RegexBacktracking, &self.totals.backtracked),
        ];
        for (code, count) in entries {
            let count = count.load(Ordering::Relaxed);
            if count > 0 {
                self.ctx.note(counted(code, count));
            }
        }
        let cut = std::mem::take(
            &mut *self
                .totals
                .cut
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        crate::common::continuation::offer_cut_lines(self.ctx, cut);
    }
}

mod scanning;
use self::scanning::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
