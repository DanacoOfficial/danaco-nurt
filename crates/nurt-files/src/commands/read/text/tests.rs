// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::read::text::tests
// Responsibility:   Tests of text.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::record::CellType;
use nurt_contracts::services::{
    ByteRange, ClassifiedSpan, CodeService, DocFormatId, DocFormatInfo, DocService,
    FunctionMetrics, LanguageInfo, SerializeOptions, Services, SymbolReference, SyntaxIssue,
    SyntaxMatch, SyntaxPattern, SyntaxToken, TextPosition, TextSpan,
};
use nurt_contracts::stage::Limits;
use nurt_contracts::value::Range;
use nurt_testkit::ctx::TestContext;
use nurt_text::codec::Codec;

use nurt_testkit::vfs::test_path;

use super::super::cache::MemoryReadCache;
use super::*;

/// Parses the absolute path for the tests.
fn abs(text: &str) -> AbsPath {
    test_path(text).unwrap()
}

/// Creates the context with a file for the tests.
fn with_file(path: &str, content: &[u8]) -> (TestContext, AbsPath) {
    let test = TestContext::new();
    let path = abs(path);
    test.fs().write_file(&path, content).unwrap();
    (test, path)
}

/// Creates the text source of the path for the tests.
fn text_source(test: &TestContext, path: &AbsPath) -> TextSource {
    match load(&test.ctx(), path, EncodingParam::Auto).unwrap() {
        Loaded::Text(source) => *source,
        Loaded::Binary => panic!("text expected"),
    }
}

/// Reads the path with the context and returns its records for the tests.
fn read_with(
    test: &TestContext,
    ctx: &ExecCtx,
    path: &AbsPath,
    selector: &Selector,
    options: &ReadOptions,
) -> Result<Vec<Record>> {
    let cache = MemoryReadCache::default();
    read_source(ctx, &cache, &text_source(test, path), selector, options)
}

/// Converts the records into contents for the tests.
fn contents(records: Vec<Record>) -> Vec<Content> {
    records
        .into_iter()
        .map(|record| Content::try_from(record).unwrap())
        .collect()
}

/// Returns the single content of the records for the tests.
fn one(records: Vec<Record>) -> Content {
    let mut list = contents(records);
    assert_eq!(list.len(), 1);
    list.remove(0)
}

/// Creates the selector of the line ranges for the tests.
fn lines_selector(ranges: &[(i64, i64)]) -> Selector {
    Selector::Lines(
        ranges
            .iter()
            .map(|&(start, end)| Range::new(Some(start), Some(end)).unwrap())
            .collect(),
    )
}

/// Returns the text with the numbered lines for the tests.
fn numbered(count: u64) -> String {
    (1..=count).map(|line| format!("line {line}\n")).collect()
}

/// Covers the case: whole text carries metadata and a hashed etag.
#[test]
fn whole_text_carries_metadata_and_a_hashed_etag() {
    let (test, path) = with_file("/data/a.txt", b"one\ntwo\n");
    let content = one(read_with(
        &test,
        &test.ctx(),
        &path,
        &Selector::Whole,
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(content.text, "one\ntwo\n");
    assert_eq!(content.lines, 2);
    assert_eq!(content.total_lines, Some(2));
    assert_eq!(content.size, Size::from_bytes(8));
    assert_eq!(content.encoding, "utf-8");
    assert!(!content.bom);
    assert_eq!(content.line_ending, record::LineEnding::Lf);
    assert_eq!(content.range, None);
    let etag = parse_etag(&content.etag).unwrap();
    assert_eq!(etag.hash, Some(content_hash(b"one\ntwo\n")));
}

/// Covers the case: empty files have no lines.
#[test]
fn empty_files_have_no_lines() {
    let (test, path) = with_file("/data/empty.txt", b"");
    let ctx = test.ctx();
    let whole = one(read_with(
        &test,
        &ctx,
        &path,
        &Selector::Whole,
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(
        (whole.text.as_str(), whole.lines, whole.total_lines),
        ("", 0, Some(0))
    );
    let last = one(read_with(
        &test,
        &ctx,
        &path,
        &Selector::Last(3),
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(last.lines, 0);
    assert_eq!(last.ranges, Some(Vec::new()));
}

/// Covers the case: a missing final line feed is kept.
#[test]
fn a_missing_final_line_feed_is_kept() {
    let (test, path) = with_file("/data/a.txt", b"a\nb\nc");
    let ctx = test.ctx();
    let last = one(read_with(
        &test,
        &ctx,
        &path,
        &Selector::Last(2),
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(last.text, "b\nc");
    assert_eq!(last.range, Some(Range::new(Some(2), Some(3)).unwrap()));
    let all = one(read_with(
        &test,
        &ctx,
        &path,
        &Selector::Last(10),
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(all.text, "a\nb\nc");
    assert_eq!(all.total_lines, Some(3));
}

/// Covers the case: several ranges are reported as ranges.
#[test]
fn several_ranges_are_reported_as_ranges() {
    let text = numbered(20);
    let (test, path) = with_file("/data/a.txt", text.as_bytes());
    let selector = lines_selector(&[(10, 12), (2, 3), (11, 14)]);
    let content = one(read_with(
        &test,
        &test.ctx(),
        &path,
        &selector,
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(
        content.text,
        "line 10\nline 11\nline 12\nline 13\nline 14\nline 2\nline 3\n"
    );
    assert_eq!(content.lines, 7);
    assert_eq!(
        content.ranges,
        Some(vec![
            Range::new(Some(10), Some(14)).unwrap(),
            Range::new(Some(2), Some(3)).unwrap()
        ])
    );
    assert_eq!(content.range, None);
}

/// Covers the case: the last line of a file without a final line feed, read
/// before another range, stays a line of its own.
#[test]
fn the_last_line_read_before_another_range_stays_a_line() {
    let (test, path) = with_file("/data/a.txt", b"one\r\ntwo\r\nthree");
    let selector = lines_selector(&[(3, 3), (1, 1)]);
    let plain = one(read_with(
        &test,
        &test.ctx(),
        &path,
        &selector,
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(plain.text, "three\r\none\r\n");
    assert_eq!(plain.lines, 2);
    let numbered = one(read_with(
        &test,
        &test.ctx(),
        &path,
        &selector,
        &ReadOptions {
            line_numbers: true,
            ..ReadOptions::default()
        },
    )
    .unwrap());
    assert_eq!(
        numbered.text,
        format!("3{NUMBER_SEPARATOR}three\r\n1{NUMBER_SEPARATOR}one\r\n")
    );
}

/// Covers the case: line numbers are aligned and crlf is kept.
#[test]
fn line_numbers_are_aligned_and_crlf_is_kept() {
    let (test, path) = with_file(
        "/data/a.txt",
        b"a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\ni\r\nj\r\n",
    );
    let options = ReadOptions {
        line_numbers: true,
        ..ReadOptions::default()
    };
    let content = one(read_with(
        &test,
        &test.ctx(),
        &path,
        &lines_selector(&[(9, 10)]),
        &options,
    )
    .unwrap());
    assert_eq!(content.text, " 9  i\r\n10  j\r\n");
    assert_eq!(content.line_ending, record::LineEnding::Crlf);
}

/// Covers the case: long lines are shortened and noted.
#[test]
fn long_lines_are_shortened_and_noted() {
    let (test, path) = with_file("/data/a.txt", b"short\n0123456789abcdef\n");
    let ctx = test.ctx();
    let options = ReadOptions {
        max_line: Some(10),
        ..ReadOptions::default()
    };
    let content = one(read_with(&test, &ctx, &path, &Selector::Whole, &options).unwrap());
    assert_eq!(content.text, "short\n0123456789 [6 characters omitted]\n");
    assert_eq!(content.truncated, Some(true));
    let notes = ctx.take_notes();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].code, Notable::TruncatedLines);
    assert_eq!(notes[0].count, Some(1));
}

/// Covers the case: header view has no text.
#[test]
fn header_view_has_no_text() {
    let (test, path) = with_file("/data/a.txt", b"a\nb\n");
    let options = ReadOptions {
        view: View::Header,
        ..ReadOptions::default()
    };
    let content = one(read_with(&test, &test.ctx(), &path, &Selector::Whole, &options).unwrap());
    assert_eq!(content.text, "");
    assert_eq!(content.total_lines, Some(2));
    assert_eq!(content.view.as_deref(), Some("header"));
    assert!(!content.etag.is_empty());
}

/// Covers the case: legacy encodings and byte order marks are decoded.
#[test]
fn legacy_encodings_and_byte_order_marks_are_decoded() {
    let (test, path) = with_file("/data/pl.txt", b"\xbf\xf3\xb3ty \x9cwierszcz\r\n");
    let content = one(read_with(
        &test,
        &test.ctx(),
        &path,
        &Selector::Whole,
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(content.text, "\u{17c}\u{f3}\u{142}ty \u{15b}wierszcz\r\n");
    assert_eq!(content.encoding, "windows-1250");
    let (test, path) = with_file("/data/bom.txt", b"\xef\xbb\xbfx\n");
    let content = one(read_with(
        &test,
        &test.ctx(),
        &path,
        &Selector::Whole,
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(content.text, "x\n");
    assert!(content.bom);
}

/// Covers the case: a named encoding that does not decode fails with its position.
#[test]
fn a_named_encoding_that_does_not_decode_fails_with_its_position() {
    let (test, path) = with_file("/data/a.txt", b"ok \xff\n");
    let error = load(&test.ctx(), &path, EncodingParam::Codec(Codec::Utf8)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Encoding);
    assert!(error.location.is_some());
}

/// Covers the case: binary content is recognised.
#[test]
fn binary_content_is_recognised() {
    let (test, path) = with_file("/data/a.bin", b"\x7fELF\x00\x01\x02\x00");
    assert!(matches!(
        load(&test.ctx(), &path, EncodingParam::Auto).unwrap(),
        Loaded::Binary
    ));
}

/// Covers the case: directories and large text are rejected.
#[test]
fn directories_and_large_text_are_rejected() {
    let (test, path) = with_file("/data/a.txt", b"0123456789\n");
    let error = load(&test.ctx(), &abs("/data"), EncodingParam::Auto).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("not_file"));
    let ctx = test
        .builder()
        .limits(Limits {
            max_file_bytes_text: 4,
            ..Limits::default()
        })
        .build();
    let error = load(&ctx, &path, EncodingParam::Auto).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Limit);
    test.fs()
        .write_file(&path, b"\x00\x01\x02\x03\x00\x00\x00\x00\x00\x00")
        .unwrap();
    assert!(matches!(
        load(&ctx, &path, EncodingParam::Auto).unwrap(),
        Loaded::Binary
    ));
}

/// Covers the case: tags accept etags hashes and hash prefixes.
#[test]
fn tags_accept_etags_hashes_and_hash_prefixes() {
    let (test, path) = with_file("/data/a.txt", b"x\n");
    let source = text_source(&test, &path);
    let current = source.etag();
    let digits = hash_digits(&source.hash);
    assert!(
        TagMatch::parse(&etag_text(&current))
            .unwrap()
            .matches(&current)
    );
    assert!(
        TagMatch::parse(&source.hash.to_string())
            .unwrap()
            .matches(&current)
    );
    assert!(
        TagMatch::parse(&digits[..8].to_uppercase())
            .unwrap()
            .matches(&current)
    );
    assert!(!TagMatch::parse("00000000").unwrap().matches(&current));
    for wrong in ["1a2b3c", "not-an-etag", "zzzzzzzzz"] {
        let error = TagMatch::parse(wrong).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }
}

/// Covers the case: unchanged files are returned without text.
#[test]
fn unchanged_files_are_returned_without_text() {
    let (test, path) = with_file("/data/a.txt", b"a\nb\n");
    let source = text_source(&test, &path);
    let options = ReadOptions {
        unchanged_since: Some(TagMatch::Hash(hash_digits(&source.hash)[..12].to_owned())),
        ..ReadOptions::default()
    };
    let content = one(read_with(&test, &test.ctx(), &path, &Selector::Whole, &options).unwrap());
    assert_eq!(content.unchanged, Some(true));
    assert_eq!(content.text, "");
    assert_eq!(content.total_lines, Some(2));
    test.fs().write_file(&path, b"a\nB\n").unwrap();
    let changed = one(read_with(&test, &test.ctx(), &path, &Selector::Whole, &options).unwrap());
    assert_eq!(changed.unchanged, None);
    assert_eq!(changed.text, "a\nB\n");
}

/// Covers the case: known files are skipped.
#[test]
fn known_files_are_skipped() {
    let (test, path) = with_file("/data/a.txt", b"a\n");
    let source = text_source(&test, &path);
    let options = ReadOptions {
        known: vec![(path.clone(), TagMatch::Etag(source.etag()))],
        ..ReadOptions::default()
    };
    assert!(
        read_with(&test, &test.ctx(), &path, &Selector::Whole, &options)
            .unwrap()
            .is_empty()
    );
}

/// Covers the case: since returns the difference against the cached version.
#[test]
fn since_returns_the_difference_against_the_cached_version() {
    let (test, path) = with_file("/data/a.txt", b"one\ntwo\nthree\n");
    let ctx = test.ctx();
    let cache = MemoryReadCache::default();
    let first = text_source(&test, &path);
    one(read_source(
        &ctx,
        &cache,
        &first,
        &Selector::Whole,
        &ReadOptions::default(),
    )
    .unwrap());
    test.fs().write_file(&path, b"one\n2\nthree\n").unwrap();
    let options = ReadOptions {
        since: Some(TagMatch::Hash(hash_digits(&first.hash)[..8].to_owned())),
        ..ReadOptions::default()
    };
    let second = text_source(&test, &path);
    let content = one(read_source(&ctx, &cache, &second, &Selector::Whole, &options).unwrap());
    assert_eq!(content.text, "");
    assert_eq!(content.unchanged, None);
    let hunks = content.diff.unwrap();
    assert_eq!(hunks.len(), 1);
    assert_eq!(hunks[0].lines, [" one", "-two", "+2", " three"]);
    assert_eq!(
        hunks[0].id.as_deref(),
        Some(format!("{}#1", path.to_language_string()).as_str())
    );
    let again = TagMatch::Hash(hash_digits(&second.hash));
    let same = one(read_source(
        &ctx,
        &cache,
        &second,
        &Selector::Whole,
        &ReadOptions {
            since: Some(again),
            ..ReadOptions::default()
        },
    )
    .unwrap());
    assert_eq!(same.diff, Some(Vec::new()));
    assert_eq!(same.unchanged, Some(true));
}

/// Covers the case: since without a cached version returns the content.
#[test]
fn since_without_a_cached_version_returns_the_content() {
    let (test, path) = with_file("/data/a.txt", b"a\n");
    let options = ReadOptions {
        since: Some(TagMatch::Hash("0123456789".to_owned())),
        ..ReadOptions::default()
    };
    let content = one(read_with(&test, &test.ctx(), &path, &Selector::Whole, &options).unwrap());
    assert_eq!(content.since_missing, Some(true));
    assert_eq!(content.text, "a\n");
}

/// Covers the case: cached versions expire.
#[test]
fn cached_versions_expire() {
    let (test, path) = with_file("/data/a.txt", b"a\n");
    let ctx = test.ctx();
    let cache = MemoryReadCache::new(1024, Duration::from_secs(60));
    let source = text_source(&test, &path);
    read_source(
        &ctx,
        &cache,
        &source,
        &Selector::Whole,
        &ReadOptions::default(),
    )
    .unwrap();
    test.clock().advance(Duration::from_secs(61));
    let options = ReadOptions {
        since: Some(TagMatch::Etag(source.etag())),
        ..ReadOptions::default()
    };
    let content = one(read_source(&ctx, &cache, &source, &Selector::Whole, &options).unwrap());
    assert_eq!(content.since_missing, Some(true));
}

const RUST: &str = "fn alpha() {\n    1\n}\nfn beta() {}\nfn beta() {}\n";

/// Code service that knows `.rs` files and finds every `fn name(` line;
/// a function that does not end on its line ends at the next `}` line.
struct LineCode;

/// Creates the position of the line and the column for the tests.
fn position(line: usize, column: usize) -> TextPosition {
    TextPosition {
        line: u32::try_from(line).unwrap(),
        column: u32::try_from(column).unwrap(),
    }
}

/// Returns the functions found in the text for the tests.
fn functions(text: &str) -> Vec<SymbolInfo> {
    let lines: Vec<&str> = text.lines().collect();
    let mut symbols = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix("fn ") else {
            continue;
        };
        let name = rest.split('(').next().unwrap().to_owned();
        let end = if line.ends_with("{}") {
            position(index + 1, line.len() + 1)
        } else {
            let close = (index..lines.len()).find(|&i| lines[i] == "}").unwrap();
            position(close + 2, 1)
        };
        let start = position(index + 1, 1);
        let span = TextSpan {
            bytes: ByteRange::new(0, 0),
            start,
            end,
        };
        symbols.push(SymbolInfo {
            name,
            kind: services::SymbolKind::Function,
            container: None,
            depth: 0,
            span,
            name_span: span,
            signature: Some(line.trim_end_matches(['{', '}', ' ']).to_owned()),
            exported: None,
        });
    }
    symbols
}

/// Returns the error of an operation that the fake does not support.
fn unused<T>() -> Result<T> {
    Err(Error::new(
        ErrorCode::Unsupported,
        "not used by these tests",
    ))
}

impl CodeService for LineCode {
    /// Returns no languages.
    fn languages(&self) -> Vec<LanguageInfo> {
        Vec::new()
    }
    /// Detects the language of the path for the tests.
    fn language_of(&self, path: Option<&Path>, _bytes: &[u8]) -> Option<LanguageId> {
        path.filter(|path| path.extension().is_some_and(|e| e == "rs"))
            .map(|_| LanguageId::new("rust").unwrap())
    }
    /// Returns the outline of the bytes for the tests.
    fn outline(
        &self,
        bytes: &[u8],
        _language: &LanguageId,
        _depth: Option<u32>,
    ) -> Result<Vec<SymbolInfo>> {
        Ok(functions(std::str::from_utf8(bytes).unwrap()))
    }
    /// Finds the symbols of the bytes for the tests.
    fn find_symbol(
        &self,
        bytes: &[u8],
        _language: &LanguageId,
        name: &str,
    ) -> Result<Vec<SymbolInfo>> {
        Ok(functions(std::str::from_utf8(bytes).unwrap())
            .into_iter()
            .filter(|symbol| symbol.name == name)
            .collect())
    }
    /// Reports that the fake does not support finding the enclosing symbol.
    fn enclosing(
        &self,
        _bytes: &[u8],
        _language: &LanguageId,
        _offset: u64,
    ) -> Result<Option<SymbolInfo>> {
        unused()
    }
    /// Reports that the fake does not classify spans.
    fn classify_spans(&self, _bytes: &[u8], _language: &LanguageId) -> Result<Vec<ClassifiedSpan>> {
        unused()
    }
    /// Reports that the fake does not check syntax.
    fn check_syntax(&self, _bytes: &[u8], _language: &LanguageId) -> Result<Vec<SyntaxIssue>> {
        unused()
    }
    /// Reports that the fake does not compile patterns.
    fn compile_pattern(
        &self,
        _pattern: &str,
        _language: &LanguageId,
    ) -> Result<Box<dyn SyntaxPattern>> {
        unused()
    }
    /// Reports that the fake does not search syntax.
    fn syntax_search(
        &self,
        _bytes: &[u8],
        _pattern: &dyn SyntaxPattern,
    ) -> Result<Vec<SyntaxMatch>> {
        unused()
    }
    /// Reports that the fake does not render templates.
    fn render_template(&self, _found: &SyntaxMatch, _template: &str) -> Result<String> {
        unused()
    }
    /// Reports that the fake does not return references.
    fn references(
        &self,
        _bytes: &[u8],
        _language: &LanguageId,
        _name: &str,
    ) -> Result<Vec<SymbolReference>> {
        unused()
    }
    /// Reports that the fake does not compute function metrics.
    fn function_metrics(
        &self,
        _bytes: &[u8],
        _language: &LanguageId,
    ) -> Result<Vec<FunctionMetrics>> {
        unused()
    }
    /// Reports that the fake does not return tokens.
    fn tokens(&self, _bytes: &[u8], _language: &LanguageId) -> Result<Vec<SyntaxToken>> {
        unused()
    }
}

/// Document service that knows `.json` files and the key `name`.
struct NameDoc;

impl DocService for NameDoc {
    /// Returns no formats.
    fn formats(&self) -> Vec<DocFormatInfo> {
        Vec::new()
    }
    /// Detects the format of the path for the tests.
    fn detect_format(&self, path: Option<&Path>, _bytes: &[u8]) -> Option<DocFormatId> {
        path.filter(|path| path.extension().is_some_and(|e| e == "json"))
            .map(|_| DocFormatId::JSON)
    }
    /// Returns the keys of the document for the tests.
    fn read_keys(
        &self,
        _bytes: &[u8],
        _format: &DocFormatId,
        key: &KeyPath,
        _depth: Option<u32>,
    ) -> Result<Vec<DocItem>> {
        if key.to_string() != "name" {
            return Ok(Vec::new());
        }
        Ok(vec![DocItem {
            key: key.clone(),
            value: Value::Text("nurt".to_owned()),
            span: Some(TextSpan {
                bytes: ByteRange::new(12, 18),
                start: position(2, 11),
                end: position(2, 17),
            }),
            comment: None,
            document: None,
            anchor: None,
            alias_of: None,
            tag: None,
        }])
    }
    /// Reports that the fake does not check the syntax of documents.
    fn check_syntax(&self, _bytes: &[u8], _format: &DocFormatId) -> Result<Vec<SyntaxIssue>> {
        Ok(Vec::new())
    }
    /// Reports that the fake does not serialize records.
    fn serialize_records(
        &self,
        _records: &[Record],
        _format: &DocFormatId,
        _options: &SerializeOptions,
    ) -> Result<Vec<u8>> {
        unused()
    }
}

/// Creates the context with the services and a file for the tests.
fn with_services(path: &str, content: &[u8]) -> (TestContext, AbsPath) {
    let test = TestContext::new().with_services(
        Services::new()
            .with_code(Arc::new(LineCode))
            .with_doc(Arc::new(NameDoc)),
    );
    let path = abs(path);
    test.fs().write_file(&path, content).unwrap();
    (test, path)
}

/// Covers the case: symbols select their definition.
#[test]
fn symbols_select_their_definition() {
    let (test, path) = with_services("/src/lib.rs", RUST.as_bytes());
    let content = one(read_with(
        &test,
        &test.ctx(),
        &path,
        &Selector::Symbol("alpha".to_owned()),
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(content.text, "fn alpha() {\n    1\n}\n");
    assert_eq!(content.range, Some(Range::new(Some(1), Some(3)).unwrap()));
    let symbols = content.symbols.unwrap();
    assert_eq!(symbols[0].name, "alpha");
    assert_eq!((symbols[0].line, symbols[0].end_line), (1, 3));
    assert_eq!(symbols[0].source, SymbolSource::Syntax);
}

/// Covers the case: missing and ambiguous symbols fail.
#[test]
fn missing_and_ambiguous_symbols_fail() {
    let (test, path) = with_services("/src/lib.rs", RUST.as_bytes());
    let ctx = test.ctx();
    let missing = read_with(
        &test,
        &ctx,
        &path,
        &Selector::Symbol("gamma".to_owned()),
        &ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(missing.code(), ErrorCode::SymbolNotFound);
    let ambiguous = read_with(
        &test,
        &ctx,
        &path,
        &Selector::Symbol("beta".to_owned()),
        &ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(ambiguous.code(), ErrorCode::SymbolAmbiguous);
    assert_eq!(
        ambiguous.expected,
        Some(serde_json::json!(["beta", "beta"]))
    );
    let (test, path) = with_services("/src/notes.txt", b"fn x() {}\n");
    let unsupported = read_with(
        &test,
        &test.ctx(),
        &path,
        &Selector::Symbol("x".to_owned()),
        &ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(unsupported.code(), ErrorCode::UnsupportedLanguage);
}

/// Covers the case: outline views list the symbols.
#[test]
fn outline_views_list_the_symbols() {
    let (test, path) = with_services("/src/lib.rs", RUST.as_bytes());
    let ctx = test.ctx();
    let view = |view: View| ReadOptions {
        view,
        ..ReadOptions::default()
    };
    let outline =
        one(read_with(&test, &ctx, &path, &Selector::Whole, &view(View::Outline)).unwrap());
    assert_eq!(outline.text, "fn alpha()\nfn beta()\nfn beta()\n");
    assert_eq!(outline.symbols.as_ref().map(Vec::len), Some(3));
    assert_eq!(outline.view.as_deref(), Some("outline"));
    let symbols =
        one(read_with(&test, &ctx, &path, &Selector::Whole, &view(View::Symbols)).unwrap());
    assert_eq!(symbols.text, "");
    assert_eq!(symbols.symbols.as_ref().map(Vec::len), Some(3));
    let first = one(read_with(
        &test,
        &ctx,
        &path,
        &lines_selector(&[(4, 4)]),
        &view(View::OutlineFirst),
    )
    .unwrap());
    assert_eq!(first.text, "fn beta() {}\n");
    assert_eq!(first.symbols.as_ref().map(Vec::len), Some(3));
    assert_eq!(first.view.as_deref(), Some("outline_first"));
}

/// Covers the case: views fall back to the text without code analysis.
#[test]
fn views_fall_back_to_the_text_without_code_analysis() {
    let test = TestContext::new().with_services(Services::new());
    let path = abs("/src/lib.rs");
    test.fs().write_file(&path, RUST.as_bytes()).unwrap();
    let ctx = test.ctx();
    let options = ReadOptions {
        view: View::Outline,
        ..ReadOptions::default()
    };
    let content = one(read_with(&test, &ctx, &path, &Selector::Whole, &options).unwrap());
    assert_eq!(content.text, RUST);
    assert_eq!(content.symbols, None);
    let symbol = one(read_with(
        &test,
        &ctx,
        &path,
        &Selector::Symbol("alpha".to_owned()),
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(symbol.text, RUST);
    let notes = ctx.take_notes();
    assert_eq!(notes.len(), 2);
    assert!(
        notes
            .iter()
            .all(|note| note.code == Notable::SemanticFallback)
    );
    let (test, path) = with_services("/src/notes.txt", b"plain\n");
    let ctx = test.ctx();
    let plain = one(read_with(&test, &ctx, &path, &Selector::Whole, &options).unwrap());
    assert_eq!(plain.text, "plain\n");
    assert_eq!(ctx.take_notes()[0].detail.as_deref(), Some(NO_GRAMMAR));
}

/// Covers the case: keys give item records.
#[test]
fn keys_give_item_records() {
    let (test, path) = with_services("/data/package.json", b"{\n  \"name\": \"nurt\"\n}\n");
    let ctx = test.ctx();
    let key = Selector::Key(KeyPath::parse("name").unwrap());
    let records = read_with(&test, &ctx, &path, &key, &ReadOptions::default()).unwrap();
    assert_eq!(records.len(), 1);
    let item = Item::try_from(records[0].clone()).unwrap();
    assert_eq!(item.key, "name");
    assert_eq!(item.format, "json");
    assert_eq!(item.value, Value::Text("nurt".to_owned()));
    assert_eq!(item.value_type, ValueType::Text);
    assert_eq!(
        (item.line, item.column, item.start),
        (Some(2), Some(11), Some(12))
    );
    let missing = Selector::Key(KeyPath::parse("version").unwrap());
    let error = read_with(&test, &ctx, &path, &missing, &ReadOptions::default()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::KeyNotFound);
    let (test, path) = with_services("/data/notes.txt", b"name = x\n");
    let error = read_with(&test, &test.ctx(), &path, &key, &ReadOptions::default()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Unsupported);
}

/// Covers the case: keys fall back to the text without document analysis.
#[test]
fn keys_fall_back_to_the_text_without_document_analysis() {
    let test = TestContext::new().with_services(Services::new());
    let path = abs("/data/a.json");
    test.fs().write_file(&path, b"{}\n").unwrap();
    let ctx = test.ctx();
    let key = Selector::Key(KeyPath::parse("name").unwrap());
    let content = one(read_with(&test, &ctx, &path, &key, &ReadOptions::default()).unwrap());
    assert_eq!(content.text, "{}\n");
    assert_eq!(ctx.take_notes()[0].detail.as_deref(), Some(NO_DOC_SERVICE));
}

const NOTEBOOK: &str = r##"{"cells": [
 {"cell_type": "markdown", "id": "intro", "metadata": {}, "source": "# Title"},
 {"cell_type": "code", "id": "calc", "execution_count": 1, "metadata": {}, "outputs": [], "source": ["x = 1\n", "x + 1"]}
], "metadata": {}, "nbformat": 4, "nbformat_minor": 5}
"##;

/// Covers the case: notebooks are read as cells.
#[test]
fn notebooks_are_read_as_cells() {
    let (test, path) = with_file("/nb/a.ipynb", NOTEBOOK.as_bytes());
    let ctx = test.ctx();
    let whole = one(read_with(
        &test,
        &ctx,
        &path,
        &Selector::Whole,
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(whole.text, "# Title\nx = 1\nx + 1\n");
    let cells = whole.cells.unwrap();
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[1].cell_type, CellType::Code);
    assert_eq!(cells[1].id.as_deref(), Some("calc"));
    let by_id = one(read_with(
        &test,
        &ctx,
        &path,
        &Selector::Cell(CellRef::Id("calc".to_owned())),
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(by_id.text, "x = 1\nx + 1\n");
    let by_index = one(read_with(
        &test,
        &ctx,
        &path,
        &Selector::Cell(CellRef::Index(0)),
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(by_index.cells.unwrap()[0].source, "# Title");
    let missing = read_with(
        &test,
        &ctx,
        &path,
        &Selector::Cell(CellRef::Index(5)),
        &ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(missing.code(), ErrorCode::OutOfRange);
    assert_eq!(missing.actual, Some(serde_json::json!(2)));
    let unknown_id = read_with(
        &test,
        &ctx,
        &path,
        &Selector::Cell(CellRef::Id("absent".to_owned())),
        &ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(unknown_id.code(), ErrorCode::KeyNotFound);
}

/// Covers the case: lines beyond the end are out of range.
#[test]
fn lines_beyond_the_end_are_out_of_range() {
    let (test, path) = with_file("/data/a.txt", b"a\nb\nc\n");
    let ctx = test.ctx();
    let error = read_with(
        &test,
        &ctx,
        &path,
        &lines_selector(&[(4, 9)]),
        &ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::OutOfRange);
    let clipped = one(read_with(
        &test,
        &ctx,
        &path,
        &lines_selector(&[(2, 9)]),
        &ReadOptions::default(),
    )
    .unwrap());
    assert_eq!(clipped.text, "b\nc\n");
}

/// Covers the case: cells need a notebook.
#[test]
fn cells_need_a_notebook() {
    let (test, path) = with_file("/nb/a.txt", b"text\n");
    let error = read_with(
        &test,
        &test.ctx(),
        &path,
        &Selector::Cell(CellRef::Index(0)),
        &ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    let (test, path) = with_file("/nb/broken.ipynb", b"{\"cells\": 1}");
    let error = read_with(
        &test,
        &test.ctx(),
        &path,
        &Selector::Whole,
        &ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Format);
}

/// Covers the case: views combine only with line selectors.
#[test]
fn views_combine_only_with_line_selectors() {
    let lines = lines_selector(&[(1, 2)]);
    assert!(View::Full.combines_with(&lines));
    assert!(View::OutlineFirst.combines_with(&lines));
    assert!(!View::OutlineFirst.combines_with(&Selector::Symbol("a".to_owned())));
    assert!(!View::Header.combines_with(&lines));
    assert!(View::Header.combines_with(&Selector::Whole));
    for name in View::NAMES {
        assert_eq!(View::parse(name).map(View::as_str), Some(name));
    }
    assert_eq!(View::parse("tree"), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
