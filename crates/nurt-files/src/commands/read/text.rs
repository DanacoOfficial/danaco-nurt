// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::read::text
// Responsibility:   Text content of files for `read`.
// Dependencies:     nurt_contracts, nurt_notebook, nurt_testkit, nurt_text
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text content of files for `read`: loading and decoding, `content`
//! records of selected lines, conditional reads, and the outlines, symbols,
//! document keys and notebook cells served by other command groups.
//!
//! The entity tag of a `content` record carries the SHA-256 hash of the file
//! bytes. `unchanged_since`, `since` and `known` accept such a tag, or the
//! content hash alone, or its first hexadecimal digits (at least
//! [`MIN_HASH_PREFIX`]).

use std::io::Read as _;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, ContentHash, Etag, FileKind, FileMeta, Follow, Fs};
use nurt_contracts::keypath::KeyPath;
use nurt_contracts::record::{self, Cell, Content, Hunk, Item, Symbol, SymbolSource, ValueType};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::services::{
    self, DocItem, LanguageId, LineEnding, SymbolInfo, TextCodecService, TextEncoding,
};
use nurt_contracts::stage::ExecCtx;
use nurt_contracts::value::{self, Record, Size, Value};
use nurt_notebook::{CellData, CellRef};
use nurt_text::codec::decode;
use nurt_text::codec_service::line_ending;
use nurt_text::diff::{self, unified_diff};
use nurt_text::hash::content_hash;

use super::cache::{ReadCache, hash_digits};
use super::select::{self, LineSpan, Lines, Selector};
use crate::common::etag::{etag_text, parse_etag};
use crate::common::notable::at_path;
use crate::common::params::EncodingParam;
use crate::common::path::path_field;
use crate::common::text::{record_line_ending, text_codec};

/// Fewest hexadecimal digits of a content hash accepted in place of an
/// entity tag.
pub(crate) const MIN_HASH_PREFIX: usize = 8;

/// Hexadecimal digits of a SHA-256 hash.
const HASH_DIGITS: usize = 64;

/// Bytes examined to tell text from binary content in a file larger than
/// the text limit.
const DETECTION_PREFIX: u64 = 64 * 1024;

/// Lines of context of the hunks of `since`, as in `diff -u`.
const DIFF_CONTEXT: usize = 3;

/// Separator between a line number and the line with `line_numbers`.
const NUMBER_SEPARATOR: &str = "  ";

/// Indentation of one nesting level in the text of `view: outline`.
const OUTLINE_INDENT: &str = "  ";

/// File name extension of notebooks.
const NOTEBOOK_EXTENSION: &str = "ipynb";

const NO_CODE_SERVICE: &str = "code analysis is not available; the full content is returned";
const NO_GRAMMAR: &str = "no grammar recognises the file; the full content is returned";
const NO_DOC_SERVICE: &str = "document analysis is not available; the full content is returned";

/// View of the content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    /// The text.
    Full,
    /// The symbols of the file as indented text.
    Outline,
    /// The symbols of the file followed by the text.
    OutlineFirst,
    /// The symbols of the file without text.
    Symbols,
    /// Metadata of the file without text.
    Header,
    /// Hexadecimal dump.
    Hex,
}

impl View {
    /// Names of the views, in the order of the catalog.
    pub(crate) const NAMES: [&'static str; 6] = [
        "full",
        "outline",
        "outline_first",
        "symbols",
        "header",
        "hex",
    ];

    /// View named `name`.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "full" => Some(Self::Full),
            "outline" => Some(Self::Outline),
            "outline_first" => Some(Self::OutlineFirst),
            "symbols" => Some(Self::Symbols),
            "header" => Some(Self::Header),
            "hex" => Some(Self::Hex),
            _ => None,
        }
    }

    /// Name of the view.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Outline => "outline",
            Self::OutlineFirst => "outline_first",
            Self::Symbols => "symbols",
            Self::Header => "header",
            Self::Hex => "hex",
        }
    }

    /// Returns `true` when the view can be combined with the selector:
    /// `outline`, `symbols` and `header` describe the whole file, and
    /// `outline_first` takes the selectors of lines.
    pub(crate) fn combines_with(self, selector: &Selector) -> bool {
        match self {
            Self::Full | Self::Hex => true,
            Self::OutlineFirst => matches!(selector, Selector::Whole) || selector.selects_lines(),
            Self::Outline | Self::Symbols | Self::Header => matches!(selector, Selector::Whole),
        }
    }
}

/// Entity tag given to `unchanged_since`, `since` or `known`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TagMatch {
    /// A whole entity tag; its content hash is compared when it has one.
    Etag(Etag),
    /// Leading hexadecimal digits of a content hash, in lower case.
    Hash(String),
    /// The version of the file that this session was given last; only for
    /// `since`.
    Last,
}

/// Value of `since` that names the version delivered to the session last.
const SINCE_LAST: &str = "last";

impl TagMatch {
    /// Reads the value of `since`: `last` or an entity tag, a content hash or
    /// the first digits of one.
    ///
    /// # Errors
    ///
    /// Fails with `E_INVALID_VALUE` for any other text.
    pub(crate) fn parse_since(text: &str) -> Result<Self> {
        if text.trim() == SINCE_LAST {
            Ok(Self::Last)
        } else {
            Self::parse(text)
        }
    }

    /// Reads an entity tag, a content hash or the first digits of one.
    ///
    /// # Errors
    ///
    /// Fails with `E_INVALID_VALUE` for any other text.
    pub(crate) fn parse(text: &str) -> Result<Self> {
        let written = text.trim();
        if let Ok(etag) = parse_etag(written) {
            return Ok(Self::Etag(etag));
        }
        let digits = written.strip_prefix(ContentHash::PREFIX).unwrap_or(written);
        if (MIN_HASH_PREFIX..=HASH_DIGITS).contains(&digits.len())
            && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Ok(Self::Hash(digits.to_ascii_lowercase()));
        }
        Err(Error::new(
            ErrorCode::InvalidValue,
            format!(
                "`{written}` is not an etag: pass the `etag` field of a record read earlier or at least {MIN_HASH_PREFIX} digits of its content hash"
            ),
        )
        .with_problem("etag_syntax")
        .with_found(written))
    }

    /// Returns `true` when the file with the tag `current`, which carries
    /// the content hash, is the version named by this tag.
    pub(crate) fn matches(&self, current: &Etag) -> bool {
        match self {
            Self::Etag(etag) => etag.matches(current),
            Self::Hash(prefix) => current
                .hash
                .as_ref()
                .is_some_and(|hash| hash_digits(hash).starts_with(prefix.as_str())),
            Self::Last => false,
        }
    }

    /// Leading digits of the content hash that the tag names, when it names one.
    fn hash_prefix(&self) -> Option<String> {
        match self {
            Self::Etag(etag) => etag.hash.as_ref().map(hash_digits),
            Self::Hash(prefix) => Some(prefix.clone()),
            Self::Last => None,
        }
    }
}

/// Settings of a `read` call shared by all its targets.
#[derive(Debug, Clone)]
pub(crate) struct ReadOptions {
    /// View.
    pub(crate) view: View,
    /// Lines of context around the matches of `around`.
    pub(crate) context: u64,
    /// Depth of the outline and of the values read at a key.
    pub(crate) depth: Option<u32>,
    /// Encoding.
    pub(crate) encoding: EncodingParam,
    /// Prefix lines with their numbers.
    pub(crate) line_numbers: bool,
    /// Longest line returned, in characters.
    pub(crate) max_line: Option<usize>,
    /// Return no text when the file still has this tag.
    pub(crate) unchanged_since: Option<TagMatch>,
    /// Return the difference since this version.
    pub(crate) since: Option<TagMatch>,
    /// Files skipped while they still have these tags.
    pub(crate) known: Vec<(AbsPath, TagMatch)>,
}

impl Default for ReadOptions {
    /// Creates the default options of the read command.
    fn default() -> Self {
        Self {
            view: View::Full,
            context: select::DEFAULT_CONTEXT,
            depth: None,
            encoding: EncodingParam::Auto,
            line_numbers: false,
            max_line: None,
            unchanged_since: None,
            since: None,
            known: Vec::new(),
        }
    }
}

/// Decoded text of a file.
#[derive(Debug, Clone)]
pub(crate) struct TextSource {
    /// File.
    pub(crate) path: AbsPath,
    /// Metadata of the entry itself, a link in the last component not
    /// followed, as the log observes it.
    pub(crate) meta: FileMeta,
    /// Size of the content in bytes.
    pub(crate) size: u64,
    /// Text without the byte order mark.
    pub(crate) text: String,
    /// Encoding.
    pub(crate) encoding: TextEncoding,
    /// Line endings.
    pub(crate) line_ending: LineEnding,
    /// SHA-256 hash of the file bytes.
    pub(crate) hash: ContentHash,
}

impl TextSource {
    /// Entity tag of the file with its content hash.
    pub(crate) fn etag(&self) -> Etag {
        Etag {
            hash: Some(self.hash),
            ..self.meta.etag()
        }
    }
}

/// Content of a file as loaded.
#[derive(Debug)]
pub(crate) enum Loaded {
    /// Text.
    Text(Box<TextSource>),
    /// Content that is not text in any supported encoding.
    Binary,
}

/// Loads a file as text.
///
/// With [`EncodingParam::Auto`] the encoding is detected and binary content
/// gives [`Loaded::Binary`]; with a named encoding the file is decoded in it.
///
/// # Errors
///
/// Fails with the errors of the file system (`E_NOT_FOUND`,
/// `E_PERMISSION`, `E_IO`), with `E_INVALID_VALUE` for a directory or a
/// special file, with `E_LIMIT` for text above the limit of the context
/// and with `E_ENCODING` when the content is not valid in the encoding.
pub(crate) fn load(ctx: &ExecCtx, path: &AbsPath, encoding: EncodingParam) -> Result<Loaded> {
    let fs = ctx.require_fs()?;
    let followed = fs.metadata(path, Follow::Follow)?;
    if followed.kind != FileKind::File {
        return Err(not_file_error(path, followed.kind));
    }
    let meta = fs.metadata(path, Follow::NoFollow)?;
    let limit = ctx.limits().max_file_bytes_text;
    let (bytes, complete) = read_bounded(fs, path, limit)?;
    let detected = match encoding {
        EncodingParam::Auto => match text_codec(ctx).detect(&bytes).encoding {
            Some(detected) => detected,
            None => return Ok(Loaded::Binary),
        },
        EncodingParam::Codec(codec) => {
            codec.text_encoding(codec.bom().is_some_and(|bom| bytes.starts_with(bom)))
        }
    };
    if !complete {
        return Err(limit_error(path, followed.size, limit));
    }
    let text = decode(&bytes, &detected)
        .map_err(|error| error.into_error(Some(&path.to_language_string())))?;
    Ok(Loaded::Text(Box::new(TextSource {
        path: path.clone(),
        meta,
        size: count(bytes.len()),
        line_ending: line_ending(&bytes, &detected),
        hash: content_hash(&bytes),
        text,
        encoding: detected,
    })))
}

/// Reads the whole file when it is within `limit`, otherwise the first
/// [`DETECTION_PREFIX`] bytes; the flag tells whether the content is whole.
fn read_bounded(fs: &dyn Fs, path: &AbsPath, limit: u64) -> Result<(Vec<u8>, bool)> {
    let mut handle = fs.open_read(path)?;
    let size = handle.meta()?.size;
    let within = size <= limit;
    let wanted = if within {
        limit.saturating_add(1)
    } else {
        DETECTION_PREFIX
    };
    let mut bytes = Vec::new();
    if let Some(mapped) = handle.as_bytes() {
        let end = usize::try_from(wanted)
            .unwrap_or(usize::MAX)
            .min(mapped.len());
        bytes.extend_from_slice(mapped.get(..end).unwrap_or(mapped));
    } else {
        handle
            .by_ref()
            .take(wanted)
            .read_to_end(&mut bytes)
            .map_err(|error| {
                Error::new(ErrorCode::Io, format!("reading `{path}` failed: {error}"))
            })?;
    }
    let complete = within && count(bytes.len()) <= limit;
    Ok((bytes, complete))
}

/// Builds the error of a path that is not a file.
fn not_file_error(path: &AbsPath, kind: FileKind) -> Error {
    let shown = path.to_language_string();
    let what = if kind == FileKind::Directory {
        "a directory"
    } else {
        "a special file"
    };
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{shown}` is {what}, not a file: read files, and list directories with `list`"),
    )
    .with_problem("not_file")
    .with_found(shown)
}

/// Builds the error of a file larger than the limit.
fn limit_error(path: &AbsPath, size: u64, limit: u64) -> Error {
    Error::new(
        ErrorCode::Limit,
        format!(
            "`{path}` has {size} bytes, more than the {limit} bytes read as text: search it with `search` instead"
        ),
    )
    .with_expected(serde_json::json!(limit))
    .with_actual(serde_json::json!(size))
}

/// Records of one text file: `content`, or `item` records for `key`; none
/// when `known` names the current version.
///
/// The text is stored in `cache` for later `since` reads.
///
/// # Errors
///
/// Fails with the errors of the selectors and services: `E_KEY_NOT_FOUND`
/// for a missing section, key or cell, `E_SYMBOL_NOT_FOUND` and
/// `E_SYMBOL_AMBIGUOUS` for symbols, `E_UNSUPPORTED_LANGUAGE`,
/// `E_UNSUPPORTED` and `E_FORMAT` for content the services cannot read.
pub(crate) fn read_source(
    ctx: &ExecCtx,
    cache: &dyn ReadCache,
    source: &TextSource,
    selector: &Selector,
    options: &ReadOptions,
) -> Result<Vec<Record>> {
    let current = source.etag();
    let known = options
        .known
        .iter()
        .any(|(path, tag)| *path == source.path && tag.matches(&current));
    if known {
        return Ok(Vec::new());
    }
    let now = ctx.clock().monotonic();
    let session = ctx.options().session.as_deref().unwrap_or_default();
    let previous = options.since.as_ref().map(|tag| match tag {
        TagMatch::Last => cache.latest(session, &source.path, now),
        other => other
            .hash_prefix()
            .and_then(|prefix| cache.get(&source.path, &prefix, now)),
    });
    cache.put(&source.path, &source.hash, &source.text, now);
    cache.deliver(session, &source.path, &source.hash, now);
    let lines = Lines::new(&source.text);
    if options
        .unchanged_since
        .as_ref()
        .is_some_and(|tag| tag.matches(&current))
    {
        let unchanged = Content {
            unchanged: Some(true),
            total_lines: Some(lines.total()),
            ..base_content(source)
        };
        return Ok(vec![Record::from(unchanged)]);
    }
    match previous {
        Some(Some(old)) => Ok(vec![Record::from(since_content(source, &lines, &old))]),
        Some(None) => select(ctx, source, &lines, selector, options)
            .map(|selected| selected.into_records(true)),
        None => select(ctx, source, &lines, selector, options)
            .map(|selected| selected.into_records(false)),
    }
}

/// Result of a selector.
enum Selected {
    Content(Box<Content>),
    Items(Vec<Item>),
}

impl Selected {
    /// Converts the selection into records.
    fn into_records(self, since_missing: bool) -> Vec<Record> {
        match self {
            Self::Content(mut content) => {
                if since_missing {
                    content.since_missing = Some(true);
                }
                vec![Record::from(*content)]
            }
            Self::Items(items) => items.into_iter().map(Record::from).collect(),
        }
    }
}

/// Selects the part of the text that the selector describes.
fn select(
    ctx: &ExecCtx,
    source: &TextSource,
    lines: &Lines<'_>,
    selector: &Selector,
    options: &ReadOptions,
) -> Result<Selected> {
    let spans = match selector {
        Selector::Whole => return whole_content(ctx, source, lines, options).map(boxed),
        Selector::Cell(cell) => return notebook_content(source, lines, Some(cell)).map(boxed),
        Selector::Key(key) => return key_items(ctx, source, lines, key, options),
        Selector::Symbol(name) => {
            return symbol_content(ctx, source, lines, name, options).map(boxed);
        }
        Selector::Lines(ranges) => select::range_spans(lines, ranges)?,
        Selector::Last(count) => select::last_spans(lines, *count),
        Selector::Around(searcher) => select::around_spans(lines, searcher, options.context),
        Selector::Section(path) => vec![select::section_span(
            lines,
            path,
            &source.path.to_language_string(),
        )?],
    };
    let mut content = lines_content(ctx, source, lines, Some(spans), options);
    if options.view == View::OutlineFirst {
        attach_outline(ctx, source, &mut content, options)?;
    }
    Ok(Selected::Content(Box::new(content)))
}

/// Wraps the content into a selection.
fn boxed(content: Content) -> Selected {
    Selected::Content(Box::new(content))
}

/// Builds the base content record of the source.
fn base_content(source: &TextSource) -> Content {
    Content {
        path: path_field(&source.path),
        raw_path: source.path.raw_bytes(),
        size: Size::from_bytes(source.size),
        etag: etag_text(&source.etag()),
        encoding: source.encoding.label.clone(),
        bom: source.encoding.bom,
        line_ending: record_line_ending(source.line_ending),
        ..Content::default()
    }
}

/// Builds the content of the whole file.
fn whole_content(
    ctx: &ExecCtx,
    source: &TextSource,
    lines: &Lines<'_>,
    options: &ReadOptions,
) -> Result<Content> {
    match options.view {
        View::Header => Ok(Content {
            total_lines: Some(lines.total()),
            view: Some(View::Header.as_str().to_owned()),
            ..base_content(source)
        }),
        View::Outline | View::Symbols => outline_content(ctx, source, lines, options),
        View::OutlineFirst => {
            let mut content = lines_content(ctx, source, lines, None, options);
            attach_outline(ctx, source, &mut content, options)?;
            Ok(content)
        }
        View::Full | View::Hex if is_notebook(&source.path) => {
            notebook_content(source, lines, None)
        }
        View::Full | View::Hex => Ok(lines_content(ctx, source, lines, None, options)),
    }
}

/// Text of the lines of `spans`, with numbers and shortened lines as set in
/// `options`.
struct Rendered {
    text: String,
    lines: u64,
    shortened: u64,
    cut: Vec<(u64, String)>,
}

/// Renders the spans of the lines as text.
fn render(lines: &Lines<'_>, spans: &[LineSpan], options: &ReadOptions) -> Rendered {
    let mut rendered = Rendered {
        text: String::new(),
        lines: 0,
        shortened: 0,
        cut: Vec::new(),
    };
    let width = spans
        .iter()
        .map(|span| span.last.to_string().len())
        .max()
        .unwrap_or(1);
    let mut spans = spans.iter().peekable();
    while let Some(&span) = spans.next() {
        rendered.lines += span.len();
        render_span(&mut rendered, lines, span, width, options);
        // The last line of a text without a final line feed ends without a
        // line ending; a span read after it starts on a line of its own.
        if spans.peek().is_some() && !rendered.text.ends_with('\n') {
            let ending = lines.ending(lines.total().saturating_sub(1));
            rendered
                .text
                .push_str(if ending.is_empty() { "\n" } else { ending });
        }
    }
    rendered
}

/// Renders the lines of one span.
fn render_span(
    rendered: &mut Rendered,
    lines: &Lines<'_>,
    span: LineSpan,
    width: usize,
    options: &ReadOptions,
) {
    if !options.line_numbers && options.max_line.is_none() {
        rendered.text.push_str(lines.slice(span));
    } else {
        for line in span.first..=span.last {
            if options.line_numbers {
                rendered
                    .text
                    .push_str(&format!("{line:>width$}{NUMBER_SEPARATOR}"));
            }
            let content = lines.content(line);
            match options.max_line.and_then(|max| shorten(content, max)) {
                Some(short) => {
                    rendered.text.push_str(&short);
                    rendered.shortened += 1;
                    rendered.cut.push((line, content.to_owned()));
                }
                None => rendered.text.push_str(content),
            }
            rendered.text.push_str(lines.ending(line));
        }
    }
}

/// The line cut after `max` characters with a marker of the characters left
/// out, the marker `search` uses; `None` for a line that is not longer.
fn shorten(line: &str, max: usize) -> Option<String> {
    let total = line.chars().count();
    (total > max).then(|| {
        let kept: String = line.chars().take(max).collect();
        format!("{kept} [{} characters omitted]", total - max)
    })
}

/// Builds the content of the selected lines.
fn lines_content(
    ctx: &ExecCtx,
    source: &TextSource,
    lines: &Lines<'_>,
    spans: Option<Vec<LineSpan>>,
    options: &ReadOptions,
) -> Content {
    let selected: Vec<LineSpan> = spans
        .clone()
        .unwrap_or_else(|| lines.whole().into_iter().collect());
    let rendered = render(lines, &selected, options);
    if rendered.shortened > 0 {
        let path = source.path.to_language_string();
        crate::common::continuation::offer_cut_lines(
            ctx,
            rendered
                .cut
                .iter()
                .map(|(no, text)| nurt_contracts::continuation::CutLine {
                    path: path.clone(),
                    no: *no,
                    text: text.clone(),
                })
                .collect(),
        );
        ctx.note(NotableEntry {
            count: Some(rendered.shortened),
            ..at_path(Notable::TruncatedLines, &source.path)
        });
    }
    let (range, ranges) = match spans.as_deref() {
        None => (None, None),
        Some([single]) => (Some(single.range()), None),
        Some(several) => (
            None,
            Some(several.iter().map(|span| span.range()).collect()),
        ),
    };
    Content {
        text: rendered.text,
        lines: rendered.lines,
        total_lines: Some(lines.total()),
        range,
        ranges,
        truncated: (rendered.shortened > 0).then_some(true),
        ..base_content(source)
    }
}

/// Builds the content that shows the changes since the old text.
fn since_content(source: &TextSource, lines: &Lines<'_>, old: &str) -> Content {
    let path = path_field(&source.path);
    let hunks: Vec<Hunk> = unified_diff(old, &source.text, DIFF_CONTEXT, false)
        .iter()
        .enumerate()
        .map(|(index, hunk)| Hunk {
            raw_path: source.path.raw_bytes(),
            ..hunk_record(&path, index + 1, hunk)
        })
        .collect();
    Content {
        unchanged: hunks.is_empty().then_some(true),
        diff: Some(hunks),
        total_lines: Some(lines.total()),
        ..base_content(source)
    }
}

/// Builds the record of a hunk.
fn hunk_record(path: &value::Path, number: usize, hunk: &diff::Hunk) -> Hunk {
    Hunk {
        path: path.clone(),
        old_start: count(hunk.old_start),
        old_len: count(hunk.old_len),
        new_start: count(hunk.new_start),
        new_len: count(hunk.new_len),
        lines: hunk.prefixed_lines(),
        id: Some(format!("{}#{number}", path.as_str())),
        header: hunk.header.clone(),
        ..Hunk::default()
    }
}

/// Records the note that a fallback was used.
fn note_fallback(ctx: &ExecCtx, path: &AbsPath, detail: &str) {
    ctx.note(NotableEntry {
        detail: Some(detail.to_owned()),
        ..at_path(Notable::SemanticFallback, path)
    });
}

/// Symbols of the file from the code service.
enum Outline {
    Symbols {
        symbols: Vec<SymbolInfo>,
        language: LanguageId,
    },
    Unavailable(&'static str),
}

/// Returns the outline of the source.
fn outline(ctx: &ExecCtx, source: &TextSource, depth: Option<u32>) -> Result<Outline> {
    let Some(code) = ctx.code() else {
        return Ok(Outline::Unavailable(NO_CODE_SERVICE));
    };
    let bytes = source.text.as_bytes();
    let Some(language) = code.language_of(Some(source.path.as_path()), bytes) else {
        return Ok(Outline::Unavailable(NO_GRAMMAR));
    };
    let symbols = code.outline(bytes, &language, depth)?;
    Ok(Outline::Symbols { symbols, language })
}

/// Builds the content that holds the outline.
fn outline_content(
    ctx: &ExecCtx,
    source: &TextSource,
    lines: &Lines<'_>,
    options: &ReadOptions,
) -> Result<Content> {
    let (symbols, language) = match outline(ctx, source, options.depth)? {
        Outline::Symbols { symbols, language } => (symbols, language),
        Outline::Unavailable(reason) => {
            note_fallback(ctx, &source.path, reason);
            return Ok(lines_content(ctx, source, lines, None, options));
        }
    };
    let text = if options.view == View::Outline {
        outline_text(&symbols, options.line_numbers)
    } else {
        String::new()
    };
    let etag = etag_text(&source.etag());
    let records = symbols
        .iter()
        .map(|symbol| symbol_record(source, &language, &etag, symbol))
        .collect();
    Ok(Content {
        lines: Lines::new(&text).total(),
        text,
        total_lines: Some(lines.total()),
        symbols: Some(records),
        view: Some(options.view.as_str().to_owned()),
        ..base_content(source)
    })
}

/// Attaches the outline to the content.
fn attach_outline(
    ctx: &ExecCtx,
    source: &TextSource,
    content: &mut Content,
    options: &ReadOptions,
) -> Result<()> {
    match outline(ctx, source, options.depth)? {
        Outline::Symbols { symbols, language } => {
            let etag = etag_text(&source.etag());
            content.symbols = Some(
                symbols
                    .iter()
                    .map(|symbol| symbol_record(source, &language, &etag, symbol))
                    .collect(),
            );
            content.view = Some(View::OutlineFirst.as_str().to_owned());
        }
        Outline::Unavailable(reason) => note_fallback(ctx, &source.path, reason),
    }
    Ok(())
}

/// One line per symbol, indented by nesting level: the signature, or the
/// kind and the name.
fn outline_text(symbols: &[SymbolInfo], line_numbers: bool) -> String {
    let width = symbols
        .iter()
        .map(|symbol| symbol.span.start.line.to_string().len())
        .max()
        .unwrap_or(1);
    let mut text = String::new();
    for symbol in symbols {
        if line_numbers {
            let line = symbol.span.start.line;
            text.push_str(&format!("{line:>width$}{NUMBER_SEPARATOR}"));
        }
        for _ in 0..symbol.depth {
            text.push_str(OUTLINE_INDENT);
        }
        match &symbol.signature {
            Some(signature) => text.push_str(signature),
            None => text.push_str(&format!(
                "{} {}",
                symbol_kind(symbol.kind).as_str(),
                symbol.name
            )),
        }
        text.push('\n');
    }
    text
}

/// Last line of a symbol: the end position lies after the last character,
/// so a definition that ends with its line feed ends on the line before.
fn last_line(symbol: &SymbolInfo) -> u32 {
    let end = symbol.span.end;
    if end.column == 1 && end.line > symbol.span.start.line {
        end.line - 1
    } else {
        end.line
    }
}

/// Builds the record of a symbol.
fn symbol_record(
    source: &TextSource,
    language: &LanguageId,
    etag: &str,
    symbol: &SymbolInfo,
) -> Symbol {
    Symbol {
        name: symbol.name.clone(),
        kind: symbol_kind(symbol.kind),
        path: path_field(&source.path),
        line: u64::from(symbol.span.start.line),
        column: u64::from(symbol.span.start.column),
        end_line: u64::from(last_line(symbol)),
        language: language.to_string(),
        source: SymbolSource::Syntax,
        etag: etag.to_owned(),
        end_column: Some(u64::from(symbol.span.end.column)),
        container: symbol.container.clone(),
        signature: symbol.signature.clone(),
        text: None,
        exported: symbol.exported,
        references: None,
    }
}

/// Converts the kind of the symbol into the kind of the record.
fn symbol_kind(kind: services::SymbolKind) -> record::SymbolKind {
    match kind {
        services::SymbolKind::Function => record::SymbolKind::Function,
        services::SymbolKind::Method => record::SymbolKind::Method,
        services::SymbolKind::Class => record::SymbolKind::Class,
        services::SymbolKind::Struct => record::SymbolKind::Struct,
        services::SymbolKind::Interface => record::SymbolKind::Interface,
        services::SymbolKind::Enum => record::SymbolKind::Enum,
        services::SymbolKind::Variable => record::SymbolKind::Variable,
        services::SymbolKind::Constant => record::SymbolKind::Constant,
        services::SymbolKind::Field => record::SymbolKind::Field,
        services::SymbolKind::Module => record::SymbolKind::Module,
        services::SymbolKind::Type => record::SymbolKind::Type,
        services::SymbolKind::Macro => record::SymbolKind::Macro,
        _ => record::SymbolKind::Other,
    }
}

/// Builds the content of a symbol.
fn symbol_content(
    ctx: &ExecCtx,
    source: &TextSource,
    lines: &Lines<'_>,
    name: &str,
    options: &ReadOptions,
) -> Result<Content> {
    let Some(code) = ctx.code() else {
        note_fallback(ctx, &source.path, NO_CODE_SERVICE);
        return Ok(lines_content(ctx, source, lines, None, options));
    };
    let bytes = source.text.as_bytes();
    let shown = source.path.to_language_string();
    let language = code
        .language_of(Some(source.path.as_path()), bytes)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::UnsupportedLanguage,
                format!("no grammar recognises `{shown}`: read lines or a section instead"),
            )
        })?;
    let found = code.find_symbol(bytes, &language, name)?;
    let symbol = match found.as_slice() {
        [symbol] => symbol,
        [] => {
            return Err(Error::new(
                ErrorCode::SymbolNotFound,
                format!(
                    "`{shown}` defines no symbol `{name}`: list its symbols with `view: symbols`"
                ),
            )
            .with_found(name));
        }
        several => return Err(ambiguous_symbol(&shown, name, several)),
    };
    let first = u64::from(symbol.span.start.line).max(1);
    let last = u64::from(last_line(symbol)).min(lines.total()).max(first);
    let mut content = lines_content(
        ctx,
        source,
        lines,
        Some(vec![LineSpan::new(first, last)]),
        options,
    );
    let etag = etag_text(&source.etag());
    content.symbols = Some(vec![symbol_record(source, &language, &etag, symbol)]);
    Ok(content)
}

/// Builds the error of a symbol name that matches several symbols.
fn ambiguous_symbol(shown: &str, name: &str, symbols: &[SymbolInfo]) -> Error {
    let candidates: Vec<String> = symbols
        .iter()
        .map(|symbol| match &symbol.container {
            Some(container) => format!("{container}.{}", symbol.name),
            None => symbol.name.clone(),
        })
        .collect();
    let example = candidates.first().cloned().unwrap_or_default();
    Error::new(
        ErrorCode::SymbolAmbiguous,
        format!(
            "`{name}` names {} symbols in `{shown}`: qualify it with its container, such as `{example}`",
            symbols.len()
        ),
    )
    .with_found(name)
    .with_expected(serde_json::json!(candidates))
}

/// Returns the items of the document at the key.
fn key_items(
    ctx: &ExecCtx,
    source: &TextSource,
    lines: &Lines<'_>,
    key: &KeyPath,
    options: &ReadOptions,
) -> Result<Selected> {
    let Some(doc) = ctx.doc() else {
        note_fallback(ctx, &source.path, NO_DOC_SERVICE);
        return Ok(boxed(lines_content(ctx, source, lines, None, options)));
    };
    let bytes = source.text.as_bytes();
    let shown = source.path.to_language_string();
    let format = doc
        .detect_format(Some(source.path.as_path()), bytes)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::Unsupported,
                format!(
                    "`{shown}` is not a structured document of a known format: read lines instead"
                ),
            )
        })?;
    let items = doc.read_keys(bytes, &format, key, options.depth)?;
    if items.is_empty() {
        return Err(Error::new(
            ErrorCode::KeyNotFound,
            format!("`{shown}` has no key `{key}`"),
        )
        .with_found(key.to_string()));
    }
    let path = path_field(&source.path);
    let etag = etag_text(&source.etag());
    Ok(Selected::Items(
        items
            .into_iter()
            .map(|item| item_record(&path, format.as_str(), &etag, item))
            .collect(),
    ))
}

/// Builds the record of an item of the document.
fn item_record(path: &value::Path, format: &str, etag: &str, item: DocItem) -> Item {
    let span = item.span;
    Item {
        path: path.clone(),
        format: format.to_owned(),
        key: item.key.to_string(),
        value_type: value_type(&item.value),
        value: item.value,
        etag: etag.to_owned(),
        line: span.map(|span| u64::from(span.start.line)),
        column: span.map(|span| u64::from(span.start.column)),
        end_line: span.map(|span| u64::from(span.end.line)),
        start: span.map(|span| span.bytes.start),
        end: span.map(|span| span.bytes.end),
        comment: item.comment,
        document: item.document.map(u64::from),
        anchor: item.anchor,
        alias_of: item.alias_of,
        tag: item.tag,
    }
}

/// Returns the type of the value.
fn value_type(value: &Value) -> ValueType {
    match value {
        Value::Null => ValueType::Null,
        Value::Bool(_) => ValueType::Bool,
        Value::Int(_) | Value::BigInt(_) => ValueType::Int,
        Value::Number(_) | Value::Decimal(_) => ValueType::Number,
        Value::List(_) => ValueType::List,
        Value::Map(_) | Value::Record(_) => ValueType::Map,
        Value::Date(_) | Value::Instant(_) => ValueType::Date,
        Value::Bytes(_) => ValueType::Bytes,
        _ => ValueType::Text,
    }
}

/// Reports whether the path is a notebook.
fn is_notebook(path: &AbsPath) -> bool {
    path.as_path()
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(NOTEBOOK_EXTENSION))
}

/// Builds the content of a notebook cell.
fn notebook_content(
    source: &TextSource,
    lines: &Lines<'_>,
    cell: Option<&CellRef>,
) -> Result<Content> {
    let shown = source.path.to_language_string();
    if !is_notebook(&source.path) {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`cell` selects a cell of a notebook, and `{shown}` is not an `.ipynb` file"),
        ));
    }
    let notebook = nurt_notebook::cells_as_content(source.text.as_bytes())
        .map_err(|error| error.to_error())?;
    let total = notebook.cells.len();
    let cells: Vec<CellData> = notebook
        .cells
        .into_iter()
        .filter(|data| cell.is_none_or(|wanted| cell_matches(data, wanted)))
        .collect();
    if let Some(wanted) = cell
        && cells.is_empty()
    {
        let code = match wanted {
            CellRef::Index(_) => ErrorCode::OutOfRange,
            CellRef::Id(_) | CellRef::IndexAndId(..) => ErrorCode::KeyNotFound,
        };
        return Err(Error::new(
            code,
            format!(
                "`{shown}` has no cell {}: the notebook has {total} cells, from index 0",
                describe_cell(wanted)
            ),
        )
        .with_actual(serde_json::json!(total)));
    }
    let mut text = String::new();
    for data in &cells {
        text.push_str(&data.source);
        if !data.source.is_empty() && !data.source.ends_with('\n') {
            text.push('\n');
        }
    }
    let path = path_field(&source.path);
    let etag = etag_text(&source.etag());
    Ok(Content {
        lines: Lines::new(&text).total(),
        text,
        total_lines: Some(lines.total()),
        cells: Some(
            cells
                .into_iter()
                .map(|data| cell_record(&path, &etag, data))
                .collect(),
        ),
        ..base_content(source)
    })
}

/// Reports whether the cell matches the reference.
fn cell_matches(data: &CellData, wanted: &CellRef) -> bool {
    let index_is = |index: i64| i64::try_from(data.index).is_ok_and(|own| own == index);
    let id_is = |id: &str| data.id.as_deref() == Some(id);
    match wanted {
        CellRef::Index(index) => index_is(*index),
        CellRef::Id(id) => id_is(id),
        CellRef::IndexAndId(index, id) => index_is(*index) && id_is(id),
    }
}

/// Describes the cell reference as text.
fn describe_cell(cell: &CellRef) -> String {
    match cell {
        CellRef::Index(index) => format!("at index {index}"),
        CellRef::Id(id) | CellRef::IndexAndId(_, id) => format!("with identifier `{id}`"),
    }
}

/// Builds the record of a cell.
fn cell_record(path: &value::Path, etag: &str, data: CellData) -> Cell {
    Cell {
        path: path.clone(),
        index: count(data.index),
        cell_type: data.cell_type,
        source: data.source,
        etag: etag.to_owned(),
        id: data.id,
        outputs: data
            .outputs
            .map(|outputs| outputs.into_iter().map(Value::from_plain_json).collect()),
        outputs_summary: data.outputs_summary,
        execution_count: data.execution_count,
        metadata: data.metadata.map(|metadata| {
            metadata
                .into_iter()
                .map(|(name, value)| (name, Value::from_plain_json(value)))
                .collect()
        }),
    }
}

/// Converts the length to an unsigned number, saturating at the maximum.
fn count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
