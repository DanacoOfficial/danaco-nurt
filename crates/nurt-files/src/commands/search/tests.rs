// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::search::tests
// Responsibility:   Tests of search.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::services::ByteRange;

use super::*;

/// Creates the result of the file with the number of matches for the tests.
fn file(path: &str, matches: u64, hits: usize) -> FileResult {
    let found = Found {
        matches: vec![FoundMatch::default()],
        ..Found::default()
    };
    FileResult {
        path: nurt_testkit::vfs::test_path(path).unwrap(),
        etag: String::new(),
        modified_ns: 0,
        scan: Scan {
            hits: vec![found; hits],
            per_pattern: vec![matches],
            matches,
            ..Scan::default()
        },
    }
}

/// Creates the run with the output for the tests.
fn run_with(output: Output, adaptive: bool, ctx: &ExecCtx) -> Run<'_> {
    let args = BoundArgs::new(COMMAND).with(
        PATTERN,
        nurt_contracts::stage::ArgValue::Value(Value::Text("x".to_owned())),
        false,
    );
    let mut params = Params::read(&args, ctx).unwrap();
    params.output = output;
    params.adaptive = adaptive;
    let matcher = Matcher::new(&params).unwrap();
    Run::new(params, matcher, ctx)
}

/// Covers the case: a prefix ends at a whole character.
#[test]
fn a_prefix_ends_at_a_whole_character() {
    let euro = "a\u{20ac}".as_bytes();
    assert_eq!(whole_characters(&euro[..2]), b"a");
    assert_eq!(whole_characters(&euro[..3]), b"a");
    assert_eq!(whole_characters(euro), euro);
    assert_eq!(whole_characters(b"a\xFFb"), b"a\xFFb");
    assert_eq!(whole_characters(b""), b"");
}

/// Covers the case: a utf16 prefix ends at a whole character.
#[test]
fn a_utf16_prefix_ends_at_a_whole_character() {
    let le: Vec<u8> = [0xFEFF_u16, 0x61, 0xD83D, 0xDE00]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(whole_characters(&le[..le.len() - 2]), &le[..4]);
    assert_eq!(whole_characters(&le[..le.len() - 3]), &le[..4]);
    assert_eq!(whole_characters(&le), &le[..]);
    let be: Vec<u8> = [0xFEFF_u16, 0x61, 0xD83D, 0xDE00]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect();
    assert_eq!(whole_characters(&be[..be.len() - 2]), &be[..4]);
}

/// Covers the case: tolerant literals become regular expressions.
#[test]
fn tolerant_literals_become_regular_expressions() {
    assert_eq!(tolerant_regex("a b", Whitespace::Exact), "a b");
    assert_eq!(
        tolerant_regex("x = 1  ", Whitespace::Trailing),
        "x = 1[ \\t]*"
    );
    assert_eq!(
        tolerant_regex("  call()  ", Whitespace::Indent),
        "[ \\t]*call\\(\\)[ \\t]*"
    );
    assert_eq!(
        tolerant_regex(" a   b ", Whitespace::Normalize),
        "[ \\t]*a[ \\t]+b[ \\t]*"
    );
    assert_eq!(
        tolerant_regex("a\r\nb", Whitespace::Indent),
        "[ \\t]*a[ \\t]*\\r?\\n[ \\t]*b[ \\t]*"
    );
}

/// Covers the case: escaping covers every special character.
#[test]
fn escaping_covers_every_special_character() {
    assert_eq!(escape("a.b*c"), "a\\.b\\*c");
    assert_eq!(
        escape("[x]{1}^$|?+()#&-~\\"),
        "\\[x\\]\\{1\\}\\^\\$\\|\\?\\+\\(\\)\\#\\&\\-\\~\\\\"
    );
    assert_eq!(escape("\u{17c}\u{f3}\u{142}w"), "\u{17c}\u{f3}\u{142}w");
}

/// Covers the case: line table returns lines without endings.
#[test]
fn line_table_returns_lines_without_endings() {
    let table = LineTable::new(b"one\r\ntwo\nthree\n");
    assert_eq!(table.count(), 3);
    assert_eq!(table.line(1), b"one");
    assert_eq!(table.line(2), b"two");
    assert_eq!(table.line(3), b"three");
    assert_eq!(table.line(4), b"");
    assert_eq!(LineTable::new(b"").count(), 0);
    assert_eq!(LineTable::new(b"last").line(1), b"last");
}

/// Covers the case: long lines are shortened with a marker.
#[test]
fn long_lines_are_shortened_with_a_marker() {
    assert_eq!(shorten(b"abcdef", 0), ("abcdef".to_owned(), false));
    assert_eq!(shorten(b"abcdef", 6), ("abcdef".to_owned(), false));
    assert_eq!(
        shorten(b"abcdef", 4),
        ("abcd [2 characters omitted]".to_owned(), true)
    );
}

/// Covers the case: spans classify offsets.
#[test]
fn spans_classify_offsets() {
    let spans = [
        ClassifiedSpan {
            bytes: ByteRange::new(2, 5),
            class: SpanClass::Comment,
        },
        ClassifiedSpan {
            bytes: ByteRange::new(8, 10),
            class: SpanClass::String,
        },
    ];
    assert_eq!(class_at(&spans, 0), SpanClass::Code);
    assert_eq!(class_at(&spans, 2), SpanClass::Comment);
    assert_eq!(class_at(&spans, 5), SpanClass::Code);
    assert_eq!(class_at(&spans, 9), SpanClass::String);
    assert_eq!(class_at(&spans, 10), SpanClass::Code);
}

/// Covers the case: adaptive selection shows the largest files that fit.
#[test]
fn adaptive_selection_shows_the_largest_files_that_fit() {
    let test = nurt_testkit::ctx::TestContext::new();
    let ctx = test.ctx();
    let run = run_with(Output::Matches, true, &ctx);
    let files = [file("/a", 2, 2), file("/b", 6, 6), file("/c", 3, 3)];
    assert_eq!(run.adaptive_selection(&files, 20), [true, true, true]);
    assert_eq!(run.adaptive_selection(&files, 8), [false, true, false]);
    assert_eq!(run.adaptive_selection(&files, 5), [false, false, true]);
    assert_eq!(run.adaptive_selection(&files, 2), [false, false, false]);
}

/// Covers the case: sorting by count and rank is stable.
#[test]
fn sorting_by_count_and_rank_is_stable() {
    let test = nurt_testkit::ctx::TestContext::new();
    let ctx = test.ctx();
    let mut run = run_with(Output::Matches, false, &ctx);
    let names = |files: &[FileResult]| -> Vec<AbsPath> {
        files.iter().map(|file| file.path.clone()).collect()
    };
    let abs = |text: &str| nurt_testkit::vfs::test_path(text).unwrap();
    let mut files = vec![file("/a", 1, 1), file("/b", 3, 3), file("/c", 3, 3)];
    run.params.sort = SortKey::Count;
    run.sort(&mut files);
    assert_eq!(names(&files), [abs("/b"), abs("/c"), abs("/a")]);
    let mut ranked = vec![file("/x/y/deep", 2, 2), file("/top", 2, 2)];
    run.params.sort = SortKey::Rank;
    run.sort(&mut ranked);
    assert_eq!(names(&ranked), [abs("/top"), abs("/x/y/deep")]);
}

/// Covers the case: unmatched output stops at the first match.
#[test]
fn unmatched_output_stops_at_the_first_match() {
    let test = nurt_testkit::ctx::TestContext::new();
    let ctx = test.ctx();
    let args = BoundArgs::new(COMMAND)
        .with(
            PATTERN,
            nurt_contracts::stage::ArgValue::Value(Value::Text("x".to_owned())),
            false,
        )
        .with(
            OUTPUT,
            nurt_contracts::stage::ArgValue::Value(Value::Enum("unmatched".to_owned())),
            false,
        );
    let params = Params::read(&args, &ctx).unwrap();
    assert_eq!(params.options, SearchOptions::new().max_per_file(Some(1)));
}

/// Covers the case: unmatched output with a scope does not stop the searcher at the first hit.
#[test]
fn unmatched_output_with_a_scope_does_not_stop_the_searcher_at_the_first_hit() {
    let test = nurt_testkit::ctx::TestContext::new();
    let ctx = test.ctx();
    let args = BoundArgs::new(COMMAND)
        .with(
            PATTERN,
            nurt_contracts::stage::ArgValue::Value(Value::Text("x".to_owned())),
            false,
        )
        .with(
            OUTPUT,
            nurt_contracts::stage::ArgValue::Value(Value::Enum("unmatched".to_owned())),
            false,
        );
    let mut params = Params::read(&args, &ctx).unwrap();
    params.scope = Scope::Comments;
    assert_eq!(params.search_options(true, false), SearchOptions::new());
}

/// Covers the case: content records with an extreme range start do not overflow.
#[test]
fn content_records_with_an_extreme_range_start_do_not_overflow() {
    let test = nurt_testkit::ctx::TestContext::new();
    let ctx = test.ctx();
    let args = BoundArgs::new(COMMAND).with(
        PATTERN,
        nurt_contracts::stage::ArgValue::Value(Value::Text("x".to_owned())),
        false,
    );
    let params = Params::read(&args, &ctx).unwrap();
    let matcher = Matcher::new(&params).unwrap();
    let run = Run::new(params, matcher, &ctx);
    let path = nurt_testkit::vfs::test_path("/data/a.txt").unwrap();
    let content = Content {
        path: path_field(&path),
        text: "x\n".to_owned(),
        encoding: "utf-8".to_owned(),
        range: Some(nurt_contracts::value::Range::from_start(i64::MIN)),
        ..Content::default()
    };
    let result = run.scan_content(Record::from(content)).unwrap().unwrap();
    assert_eq!(result.scan.hits.len(), 1);
    assert_eq!(result.scan.hits[0].line, 1);
}

/// Covers the case: the matches in a content record of several ranges carry
/// the numbers of the lines in the file, also when the ranges are not in
/// order.
#[test]
fn content_records_of_several_ranges_keep_their_line_numbers() {
    let test = nurt_testkit::ctx::TestContext::new();
    let ctx = test.ctx();
    let args = BoundArgs::new(COMMAND).with(
        PATTERN,
        nurt_contracts::stage::ArgValue::Value(Value::Text("x".to_owned())),
        false,
    );
    let params = Params::read(&args, &ctx).unwrap();
    let matcher = Matcher::new(&params).unwrap();
    let run = Run::new(params, matcher, &ctx);
    let path = nurt_testkit::vfs::test_path("/data/a.txt").unwrap();
    let range = |start, end| nurt_contracts::value::Range::new(Some(start), Some(end)).unwrap();
    let content = Content {
        path: path_field(&path),
        text: "8x
9
3
4x
"
        .to_owned(),
        encoding: "utf-8".to_owned(),
        ranges: Some(vec![range(8, 9), range(3, 4)]),
        ..Content::default()
    };
    let result = run.scan_content(Record::from(content)).unwrap().unwrap();
    let lines: Vec<u64> = result.scan.hits.iter().map(|hit| hit.line).collect();
    assert_eq!(lines, [8, 4]);
    let offsets: Vec<(u64, u64)> = result
        .scan
        .hits
        .iter()
        .flat_map(|hit| &hit.matches)
        .map(|found| (found.start, found.end))
        .collect();
    assert_eq!(offsets, [(1, 2), (8, 9)]);
}

/// Covers the case: legacy encoded files report the byte offsets of every hit.
#[test]
fn legacy_encoded_files_report_the_byte_offsets_of_every_hit() {
    let test = nurt_testkit::ctx::TestContext::new();
    let path = nurt_testkit::vfs::test_path("/data/legacy.txt").unwrap();
    test.fs()
        .write_file(
            &path,
            b"Zielona \xb3\xb9ka i \xbf\xf3\xb3ty \x9cwierszcz\r\nkoniec\r\nkoniec\r\n",
        )
        .unwrap();
    let args = BoundArgs::new(COMMAND)
        .with(
            PATTERN,
            nurt_contracts::stage::ArgValue::Value(Value::Text("koniec".to_owned())),
            false,
        )
        .with(
            PATH,
            nurt_contracts::stage::ArgValue::Value(Value::Path(path.to_language_string())),
            false,
        );
    let ctx = test.ctx();
    let output = Search.execute(&args, StageInput::none(), &ctx).unwrap();
    let nurt_contracts::stage::StageData::Records(stream) = output.data else {
        panic!("records expected");
    };
    let found: Vec<Match> = stream
        .map(|item| Match::try_from(item.unwrap()).unwrap())
        .collect();
    let places: Vec<(u64, u64, u64, u64)> = found
        .iter()
        .map(|found| (found.no, found.column, found.start, found.end))
        .collect();
    assert_eq!(places, [(2, 1, 32, 38), (3, 1, 40, 46)]);
}

/// Covers the case: a link to a file given as a root is searched, in the
/// order of the roots, while a link below a directory is not followed.
#[test]
fn a_link_to_a_file_given_as_a_root_is_searched() {
    let test = nurt_testkit::ctx::TestContext::new();
    let abs = |text: &str| nurt_testkit::vfs::test_path(text).unwrap();
    test.fs()
        .write_file(&abs("/data/real.txt"), b"one\ntwo\n")
        .unwrap();
    test.fs()
        .write_file(&abs("/data/sub/other.txt"), b"two\n")
        .unwrap();
    test.fs()
        .symlink("real.txt", &abs("/data/link.txt"))
        .unwrap();
    test.fs()
        .symlink("../real.txt", &abs("/data/sub/below.txt"))
        .unwrap();
    let roots = ["/data/link.txt", "/data/sub", "/data/real.txt"]
        .into_iter()
        .map(|root| Value::Path(abs(root).to_language_string()))
        .collect();
    let args = BoundArgs::new(COMMAND)
        .with(
            PATTERN,
            nurt_contracts::stage::ArgValue::Value(Value::Text("two".to_owned())),
            false,
        )
        .with(
            PATH,
            nurt_contracts::stage::ArgValue::Value(Value::List(roots)),
            false,
        );
    let ctx = test.ctx();
    let output = Search.execute(&args, StageInput::none(), &ctx).unwrap();
    let nurt_contracts::stage::StageData::Records(stream) = output.data else {
        panic!("records expected");
    };
    let paths: Vec<String> = stream
        .map(|item| {
            Match::try_from(item.unwrap())
                .unwrap()
                .path
                .as_str()
                .to_owned()
        })
        .collect();
    let expected: Vec<String> = ["/data/link.txt", "/data/sub/other.txt", "/data/real.txt"]
        .into_iter()
        .map(|path| abs(path).to_language_string())
        .collect();
    assert_eq!(paths, expected);
}

/// Covers the case: long lines with multibyte characters are shortened by characters.
#[test]
fn long_lines_with_multibyte_characters_are_shortened_by_characters() {
    assert_eq!(
        shorten("\u{17c}\u{f3}\u{142}w".as_bytes(), 2),
        ("\u{17c}\u{f3} [2 characters omitted]".to_owned(), true)
    );
    assert_eq!(
        shorten("\u{17c}\u{f3}".as_bytes(), 2),
        ("\u{17c}\u{f3}".to_owned(), false)
    );
}

/// Covers the case: negative amounts and invalid pattern lists are rejected.
#[test]
fn negative_amounts_and_invalid_pattern_lists_are_rejected() {
    let negative = BoundArgs::new(COMMAND).with(
        CONTEXT,
        nurt_contracts::stage::ArgValue::Value(Value::Int(-1)),
        false,
    );
    assert_eq!(
        amount(&negative, CONTEXT).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let test = nurt_testkit::ctx::TestContext::new();
    let ctx = test.ctx();
    let empty = BoundArgs::new(COMMAND).with(
        PATTERN,
        nurt_contracts::stage::ArgValue::Value(Value::List(Vec::new())),
        false,
    );
    assert_eq!(
        Params::read(&empty, &ctx).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let wrong = BoundArgs::new(COMMAND).with(
        PATTERN,
        nurt_contracts::stage::ArgValue::Value(Value::Int(1)),
        false,
    );
    assert_eq!(
        Params::read(&wrong, &ctx).unwrap_err().code(),
        ErrorCode::Type
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
