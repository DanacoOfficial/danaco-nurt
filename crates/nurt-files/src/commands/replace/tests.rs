// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::replace::tests
// Responsibility:   Tests of replace.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::any::Any;
use std::path::Path;

use nurt_contracts::log::LogStore;
use nurt_contracts::services::{
    ByteRange, ClassifiedSpan, FunctionMetrics, LanguageInfo, ReferenceRole, Services, SymbolInfo,
    SymbolReference, SyntaxIssue, SyntaxMatch, SyntaxPattern, SyntaxToken, TextPosition, TextSpan,
};
use nurt_contracts::stage::ArgValue;
use nurt_contracts::value::Record;
use nurt_testkit::ctx::TestContext;
use nurt_testkit::fixtures::begin_request;

use super::*;
use crate::commands::edit::fixture::{abs, with_file};

/// Creates a text value for the tests.
fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

/// Builds the arguments of the replace command for the tests.
fn args(pattern: Value, with: &str, extra: &[(&str, Value)]) -> BoundArgs {
    let mut args = BoundArgs::new(COMMAND)
        .with(PATTERN, ArgValue::Value(pattern), false)
        .with(WITH, ArgValue::Value(text(with)), false);
    for (name, value) in extra {
        args.insert(*name, ArgValue::Value(value.clone()), false);
    }
    args
}

/// Builds the argument that lists the paths for the tests.
fn in_paths(paths: &[&AbsPath]) -> (&'static str, Value) {
    (
        IN,
        Value::List(
            paths
                .iter()
                .map(|path| Value::Path(path.to_language_string()))
                .collect(),
        ),
    )
}

/// Creates a regular expression value for the tests.
fn regex(pattern: &str) -> Value {
    Value::Regex(value::Regex::new(pattern, "").unwrap())
}

/// Plans the replacement for the tests.
fn plan(test: &TestContext, args: &BoundArgs, input: StageInput<'_>) -> Result<EffectPlan> {
    let ctx = test.ctx();
    Replace.plan(args, input, &ctx)
}

/// Plans the replacement, applies its edits in a log transaction and returns the outcome of the effect.
fn run(test: &TestContext, args: &BoundArgs) -> Result<EffectOutcome<'static>> {
    let ctx = test.ctx();
    let plan = Replace.plan(args, StageInput::none(), &ctx)?;
    let mut tx = test.log().begin(begin_request(COMMAND));
    let outcome = apply_edits(plan, tx.as_mut(), &ctx)?;
    tx.commit()?;
    Ok(EffectOutcome {
        output: nurt_contracts::stage::StageOutput::none(),
        changes: outcome.changes,
        notable: outcome.notable,
        irreversible: outcome.irreversible,
        detached: outcome.detached,
    })
}

/// Code service for `.rs` files: `//` comments to the end of the line,
/// `"…"` strings, references and structural matches of whole words.
struct WordCode;

#[derive(Debug)]
struct WordPattern {
    language: LanguageId,
    source: String,
}

impl SyntaxPattern for WordPattern {
    /// Returns the language of the pattern.
    fn language(&self) -> &LanguageId {
        &self.language
    }

    /// Returns the source of the pattern.
    fn source(&self) -> &str {
        &self.source
    }

    /// Returns no metavariables.
    fn metavariables(&self) -> Vec<String> {
        Vec::new()
    }

    /// Returns the pattern as a dynamic value.
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Creates the span from the offsets for the tests.
fn span(start: usize, end: usize) -> TextSpan {
    let position = TextPosition { line: 1, column: 1 };
    TextSpan {
        bytes: ByteRange::new(start as u64, end as u64),
        start: position,
        end: position,
    }
}

/// Returns the offsets of the words of the name in the text for the tests.
fn words(text: &str, name: &str) -> Vec<usize> {
    fuzzy_match::find(
        text,
        name,
        &MatchOptions {
            whitespace: Whitespace::Exact,
            case_sensitive: true,
            whole_word: true,
        },
    )
    .unwrap()
    .iter()
    .map(|found| found.start)
    .collect()
}

/// Returns the error of an operation that the fake does not support.
fn unsupported<T>() -> Result<T> {
    Err(Error::new(
        ErrorCode::UnsupportedLanguage,
        "not in the test grammar",
    ))
}

impl CodeService for WordCode {
    /// Returns no languages.
    fn languages(&self) -> Vec<LanguageInfo> {
        Vec::new()
    }

    /// Detects the language of the path for the tests.
    fn language_of(&self, path: Option<&Path>, _bytes: &[u8]) -> Option<LanguageId> {
        path.filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .and_then(|_| LanguageId::new("rust").ok())
    }

    /// Reports that the fake does not return an outline.
    fn outline(&self, _: &[u8], _: &LanguageId, _: Option<u32>) -> Result<Vec<SymbolInfo>> {
        unsupported()
    }

    /// Reports that the fake does not find symbols.
    fn find_symbol(&self, _: &[u8], _: &LanguageId, _: &str) -> Result<Vec<SymbolInfo>> {
        unsupported()
    }

    /// Reports that the fake does not find the enclosing symbol.
    fn enclosing(&self, _: &[u8], _: &LanguageId, _: u64) -> Result<Option<SymbolInfo>> {
        unsupported()
    }

    /// Classifies the spans of the bytes for the tests.
    fn classify_spans(&self, bytes: &[u8], _: &LanguageId) -> Result<Vec<ClassifiedSpan>> {
        let text = std::str::from_utf8(bytes).unwrap_or_default();
        let mut spans = Vec::new();
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            if rest.starts_with("//") {
                let end = rest.find('\n').map_or(text.len(), |offset| at + offset);
                spans.push(ClassifiedSpan {
                    bytes: ByteRange::new(at as u64, end as u64),
                    class: SpanClass::Comment,
                });
                at = end;
            } else if let Some(quoted) = rest.strip_prefix('"') {
                let end = quoted
                    .find('"')
                    .map_or(text.len(), |offset| at + offset + 2);
                spans.push(ClassifiedSpan {
                    bytes: ByteRange::new(at as u64, end as u64),
                    class: SpanClass::String,
                });
                at = end;
            } else {
                at += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        Ok(spans)
    }

    /// Reports that the fake does not check syntax.
    fn check_syntax(&self, _: &[u8], _: &LanguageId) -> Result<Vec<SyntaxIssue>> {
        Ok(Vec::new())
    }

    /// Compiles the pattern for the tests.
    fn compile_pattern(
        &self,
        pattern: &str,
        language: &LanguageId,
    ) -> Result<Box<dyn SyntaxPattern>> {
        Ok(Box::new(WordPattern {
            language: language.clone(),
            source: pattern.to_owned(),
        }))
    }

    /// Searches the bytes with the pattern for the tests.
    fn syntax_search(&self, bytes: &[u8], pattern: &dyn SyntaxPattern) -> Result<Vec<SyntaxMatch>> {
        let text = std::str::from_utf8(bytes).unwrap_or_default();
        Ok(words(text, pattern.source())
            .into_iter()
            .map(|start| SyntaxMatch {
                span: span(start, start + pattern.source().len()),
                node_kind: "identifier".to_owned(),
                text: pattern.source().to_owned(),
                captures: Vec::new(),
            })
            .collect())
    }

    /// Renders the template for the match for the tests.
    fn render_template(&self, found: &SyntaxMatch, template: &str) -> Result<String> {
        Ok(template.replace("$X", &found.text))
    }

    /// Returns the references found in the bytes for the tests.
    fn references(&self, bytes: &[u8], _: &LanguageId, name: &str) -> Result<Vec<SymbolReference>> {
        let text = std::str::from_utf8(bytes).unwrap_or_default();
        Ok(words(text, name)
            .into_iter()
            .map(|start| SymbolReference {
                span: span(start, start + name.len()),
                role: ReferenceRole::Usage,
                class: SpanClass::Code,
                container: None,
                line_text: String::new(),
            })
            .collect())
    }

    /// Reports that the fake does not compute function metrics.
    fn function_metrics(&self, _: &[u8], _: &LanguageId) -> Result<Vec<FunctionMetrics>> {
        unsupported()
    }

    /// Reports that the fake does not return tokens.
    fn tokens(&self, _: &[u8], _: &LanguageId) -> Result<Vec<SyntaxToken>> {
        unsupported()
    }
}

/// Creates the context with the grammar services for the tests.
fn with_grammar() -> TestContext {
    TestContext::new().with_services(Services::new().with_code(Arc::new(WordCode)))
}

/// Covers the case: several replacements without expect are stated and noted.
#[test]
fn several_replacements_without_expect_are_stated_and_noted() {
    let (test, path) = with_file("/data/a.txt", b"foo bar foo\n");
    let open = args(text("foo"), "X", &[in_paths(&[&path])]);
    let planned = plan(&test, &open, StageInput::none()).unwrap();
    assert_eq!(planned.changes[0].replacements, Some(2));
    let noted = planned
        .notable
        .iter()
        .find(|entry| entry.code == Notable::ManyPerFile)
        .expect("a note for several replacements without `expect`");
    assert_eq!(noted.count, Some(2));
    let expected = path.to_language_string();
    assert_eq!(noted.path.as_deref(), Some(expected.as_str()));
    assert!(noted.detail.as_deref().unwrap().contains("expect: 1"));

    let one = args(text("bar"), "X", &[in_paths(&[&path])]);
    let single = plan(&test, &one, StageInput::none()).unwrap();
    assert!(
        single
            .notable
            .iter()
            .all(|entry| entry.code != Notable::ManyPerFile)
    );

    let checked = args(
        text("foo"),
        "X",
        &[in_paths(&[&path]), (EXPECT, Value::Int(2))],
    );
    let required = plan(&test, &checked, StageInput::none()).unwrap();
    assert!(
        required
            .notable
            .iter()
            .all(|entry| entry.code != Notable::ManyPerFile)
    );
    let wrong = args(
        text("foo"),
        "X",
        &[in_paths(&[&path]), (EXPECT, Value::Int(1))],
    );
    let error = run(&test, &wrong).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Assert);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"foo bar foo\n");
}

/// Covers the case: literal replacement keeps the style of the file.
#[test]
fn literal_replacement_keeps_the_style_of_the_file() {
    let (test, path) = with_file("/data/a.txt", b"fn main() {\r\n\tlet a = 1;\r\n}\r\n");
    let given = args(
        text("    let a = 1;"),
        "    let a = 2;\n    let b = 3;",
        &[in_paths(&[&path])],
    );
    let outcome = run(&test, &given).unwrap();
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        b"fn main() {\r\n\tlet a = 2;\r\n\tlet b = 3;\r\n}\r\n"
    );
    assert_eq!(outcome.changes[0].replacements, Some(1));
}

/// Covers the case: regular expressions expand groups and respect lines.
#[test]
fn regular_expressions_expand_groups_and_respect_lines() {
    let (test, path) = with_file("/data/a.txt", b"a=1\nb=22\nc=x\n");
    let given = args(
        regex(r"(?<key>\w)=(\d+)"),
        "${key}:$2$$",
        &[in_paths(&[&path])],
    );
    run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"a:1$\nb:22$\nc=x\n");

    let (test, path) = with_file("/data/b.txt", b"x\ny\n");
    let single = args(regex(r"x\sy"), "z", &[in_paths(&[&path])]);
    let plan = plan(&test, &single, StageInput::none()).unwrap();
    assert!(plan.changes.is_empty());
    assert_eq!(plan.notable[0].code, Notable::NothingMatched);
    let across = args(
        regex(r"x\sy"),
        "z",
        &[in_paths(&[&path]), (MULTILINE, Value::Bool(true))],
    );
    run(&test, &across).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"z\n");
}

/// Covers the case: literal mode and template false insert text as written.
#[test]
fn literal_mode_and_template_false_insert_text_as_written() {
    let (test, path) = with_file("/data/a.txt", b"a.b a+b\n");
    let literal = args(
        regex("a.b"),
        "$1",
        &[
            in_paths(&[&path]),
            (MODE, Value::Enum("literal".to_owned())),
        ],
    );
    run(&test, &literal).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"$1 a+b\n");
    let plain = args(
        text(r"a\+b"),
        "$0",
        &[
            in_paths(&[&path]),
            (MODE, Value::Enum("regex".to_owned())),
            (TEMPLATE, Value::Bool(false)),
        ],
    );
    run(&test, &plain).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"$1 $0\n");
}

/// Covers the case: invalid templates and patterns fail before reading.
#[test]
fn invalid_templates_and_patterns_fail_before_reading() {
    let broken_template = args(regex(r"(\w)"), "$2", &[]);
    let error = Options::from_args(&broken_template).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Regex);
    let broken_regex = args(regex("a("), "b", &[]);
    assert_eq!(
        Options::from_args(&broken_regex).unwrap_err().code(),
        ErrorCode::Regex
    );
    let empty = args(text(""), "b", &[]);
    assert_eq!(
        Options::from_args(&empty).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let syntax_regex = args(regex("a"), "b", &[(MODE, Value::Enum("syntax".to_owned()))]);
    assert_eq!(
        Options::from_args(&syntax_regex).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
    let wrong = args(Value::Int(1), "b", &[]);
    assert_eq!(
        Options::from_args(&wrong).unwrap_err().code(),
        ErrorCode::Type
    );
    let unknown = args(text("a"), "b", &[(SCOPE, Value::Enum("docs".to_owned()))]);
    assert_eq!(
        Options::from_args(&unknown).unwrap_err().code(),
        ErrorCode::UnknownValue
    );
    let no_with = BoundArgs::new(COMMAND).with(PATTERN, ArgValue::Value(text("a")), false);
    assert_eq!(
        Options::from_args(&no_with).unwrap_err().code(),
        ErrorCode::MissingParam
    );
}

/// Covers the case: occurrence selects one match in every file.
#[test]
fn occurrence_selects_one_match_in_every_file() {
    let (test, first) = with_file("/data/a.txt", b"x x x\n");
    let second = abs("/data/b.txt");
    test.fs().write_file(&second, b"x\n").unwrap();
    let given = args(
        text("x"),
        "y",
        &[in_paths(&[&first, &second]), (OCCURRENCE, Value::Int(2))],
    );
    let outcome = run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&first).unwrap(), b"x y x\n");
    assert_eq!(test.fs().read_file(&second).unwrap(), b"x\n");
    assert_eq!(outcome.changes.len(), 1);
}

/// Covers the case: one replacement in each of several files is not noted as
/// many per file.
#[test]
fn one_replacement_in_each_file_is_not_noted_as_many_per_file() {
    let (test, first) = with_file("/data/a.txt", b"x\n");
    let second = abs("/data/b.txt");
    test.fs().write_file(&second, b"x\n").unwrap();
    let given = args(text("x"), "y", &[in_paths(&[&first, &second])]);
    let planned = plan(&test, &given, StageInput::none()).unwrap();
    assert_eq!(planned.changes.len(), 2);
    assert!(
        planned
            .notable
            .iter()
            .all(|entry| entry.code != Notable::ManyPerFile)
    );
    test.fs().write_file(&second, b"x x\n").unwrap();
    let several = plan(&test, &given, StageInput::none()).unwrap();
    let noted = several
        .notable
        .iter()
        .find(|entry| entry.code == Notable::ManyPerFile)
        .expect("a note when one file holds several replacements");
    assert_eq!(noted.count, Some(3));
}

/// Covers the case: expect counts matches of all files.
#[test]
fn expect_counts_matches_of_all_files() {
    let (test, first) = with_file("/data/a.txt", b"x\n");
    let second = abs("/data/b.txt");
    test.fs().write_file(&second, b"x x\n").unwrap();
    let given = args(
        text("x"),
        "y",
        &[in_paths(&[&first, &second]), (EXPECT, Value::Int(2))],
    );
    let error = plan(&test, &given, StageInput::none()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Assert);
    assert_eq!(error.actual, Some(Json::from(3)));
    assert_eq!(error.sample.len(), 3);
    let exact = args(
        text("x"),
        "y",
        &[
            in_paths(&[&first, &second]),
            (EXPECT, Value::Range(Range::new(Some(3), None).unwrap())),
        ],
    );
    run(&test, &exact).unwrap();
    assert_eq!(test.fs().read_file(&second).unwrap(), b"y y\n");
}

/// Covers the case: on missing error reports the nearest fragments.
#[test]
fn on_missing_error_reports_the_nearest_fragments() {
    let (test, path) = with_file("/data/a.txt", b"let total = price * count;\n");
    let given = args(
        text("let total = price * amount;"),
        "x",
        &[
            in_paths(&[&path]),
            (params::ON_MISSING, Value::Enum("error".to_owned())),
        ],
    );
    let error = plan(&test, &given, StageInput::none()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NoMatch);
    assert_eq!(error.sample.len(), 1);
    assert!(error.sample[0].ends_with(":1: let total = price * count;"));
    let beyond = args(
        text("total"),
        "x",
        &[
            in_paths(&[&path]),
            (OCCURRENCE, Value::Int(2)),
            (params::ON_MISSING, Value::Enum("error".to_owned())),
        ],
    );
    let error = plan(&test, &beyond, StageInput::none()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::OutOfRange);
    assert!(error.message.contains("occurrence 2"));
    assert_eq!(error.expected, Some(Json::from(2)));
    assert_eq!(error.actual, Some(Json::from(1)));
}

/// Covers the case: directories are walked with glob and file type.
#[test]
fn directories_are_walked_with_glob_and_file_type() {
    let test = TestContext::new();
    for (path, content) in [
        ("/src/a.rs", "old\n"),
        ("/src/b.txt", "old\n"),
        ("/src/deep/c.rs", "old\n"),
        ("/src/.hidden.rs", "old\n"),
    ] {
        test.fs()
            .write_file(&abs(path), content.as_bytes())
            .unwrap();
    }
    test.fs()
        .write_file(&abs("/src/blob.rs"), b"old\x00\x01\x02")
        .unwrap();
    let root = abs("/src");
    let given = args(
        text("old"),
        "new",
        &[
            in_paths(&[&root]),
            (FILE_TYPE, Value::List(vec![text("RS")])),
            (params::HIDDEN, Value::Bool(false)),
        ],
    );
    let outcome = run(&test, &given).unwrap();
    assert_eq!(outcome.changes.len(), 2);
    assert_eq!(test.fs().read_file(&abs("/src/a.rs")).unwrap(), b"new\n");
    assert_eq!(
        test.fs().read_file(&abs("/src/deep/c.rs")).unwrap(),
        b"new\n"
    );
    assert_eq!(test.fs().read_file(&abs("/src/b.txt")).unwrap(), b"old\n");
    assert_eq!(
        test.fs().read_file(&abs("/src/.hidden.rs")).unwrap(),
        b"old\n"
    );
    let globbed = args(
        text("old"),
        "new",
        &[in_paths(&[&root]), (GLOB, Value::Glob("*.txt".to_owned()))],
    );
    let plan = plan(&test, &globbed, StageInput::none()).unwrap();
    assert_eq!(plan.changes.len(), 1);
    assert!(plan.changes[0].path.as_str().ends_with("b.txt"));
}

/// Covers the case: binary files are skipped or treated as text.
#[test]
fn binary_files_are_skipped_or_treated_as_text() {
    let (test, path) = with_file("/data/blob.bin", b"\x7fELF\x00old\x00");
    let given = args(text("old"), "new", &[in_paths(&[&path])]);
    let plan = plan(&test, &given, StageInput::none()).unwrap();
    assert!(plan.changes.is_empty());
    assert!(
        plan.notable
            .iter()
            .any(|entry| entry.code == Notable::BinaryTarget)
    );
    let as_text = args(
        text("old"),
        "new",
        &[in_paths(&[&path]), (BINARY, Value::Enum("text".to_owned()))],
    );
    run(&test, &as_text).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"\x7fELF\x00new\x00");
}

/// Covers the case: scope limits matches to comments strings or code.
#[test]
fn scope_limits_matches_to_comments_strings_or_code() {
    let test = with_grammar();
    let path = abs("/src/main.rs");
    let source = "let old = 1; // old value\nprint(\"old\");\n";
    for (scope, expected) in [
        ("code", "let new = 1; // old value\nprint(\"old\");\n"),
        ("comments", "let old = 1; // new value\nprint(\"old\");\n"),
        ("strings", "let old = 1; // old value\nprint(\"new\");\n"),
    ] {
        test.fs().write_file(&path, source.as_bytes()).unwrap();
        let given = args(
            text("old"),
            "new",
            &[in_paths(&[&path]), (SCOPE, Value::Enum(scope.to_owned()))],
        );
        run(&test, &given).unwrap();
        assert_eq!(
            test.fs().read_file(&path).unwrap(),
            expected.as_bytes(),
            "{scope}"
        );
    }
    let plain = abs("/src/notes.txt");
    test.fs().write_file(&plain, b"old\n").unwrap();
    let unknown = args(
        text("old"),
        "new",
        &[in_paths(&[&plain]), (SCOPE, Value::Enum("code".to_owned()))],
    );
    let error = plan(&test, &unknown, StageInput::none()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnsupportedLanguage);
}

/// Covers the case: check references reports occurrences left.
#[test]
fn check_references_reports_occurrences_left() {
    let test = with_grammar();
    let path = abs("/src/main.rs");
    test.fs()
        .write_file(&path, b"fn old() {}\nold();\n// old\n")
        .unwrap();
    let given = args(
        text("old"),
        "new",
        &[
            in_paths(&[&path]),
            (OCCURRENCE, Value::Int(1)),
            (CHECK_REFERENCES, Value::Bool(true)),
        ],
    );
    let plan = plan(&test, &given, StageInput::none()).unwrap();
    let left = plan
        .notable
        .iter()
        .find(|entry| entry.code == Notable::ReferencesLeft)
        .unwrap();
    assert_eq!(left.count, Some(2));
    assert_eq!(
        left.detail.as_deref(),
        Some(format!("{path}:2, {path}:3").as_str())
    );

    let (plain, text_path) = with_file("/data/a.txt", b"old old\n");
    let textual = args(
        text("old"),
        "older",
        &[
            in_paths(&[&text_path]),
            (CHECK_REFERENCES, Value::Bool(true)),
        ],
    );
    let plan = self::plan(&plain, &textual, StageInput::none()).unwrap();
    assert!(
        plan.notable
            .iter()
            .all(|entry| entry.code != Notable::ReferencesLeft)
    );
}

/// Covers the case: syntax mode replaces structural matches.
#[test]
fn syntax_mode_replaces_structural_matches() {
    let test = with_grammar();
    let path = abs("/src/main.rs");
    test.fs()
        .write_file(&path, b"call(x);\nrecall(x);\n")
        .unwrap();
    let given = args(
        text("call"),
        "wrapped($X)",
        &[in_paths(&[&path]), (MODE, Value::Enum("syntax".to_owned()))],
    );
    run(&test, &given).unwrap();
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        b"wrapped(call)(x);\nrecall(x);\n"
    );
    let (bare, other) = with_file("/data/a.txt", b"call\n");
    let unsupported = args(
        text("call"),
        "x",
        &[
            in_paths(&[&other]),
            (MODE, Value::Enum("syntax".to_owned())),
        ],
    );
    let error = self::plan(&bare, &unsupported, StageInput::none()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnsupportedLanguage);
}

/// Creates the record of a line for the tests.
fn line_record(path: &AbsPath, no: u64, line: &str) -> Record {
    Record::from(record::Line {
        path: value::Path::new(path.to_language_string()),
        no,
        text: line.to_owned(),
        ..record::Line::default()
    })
}

/// Checks that line records limit the replacement to their lines.
#[test]
fn line_records_limit_the_replacement_to_their_lines() {
    let (test, path) = with_file("/data/a.txt", b"a\na\na\n");
    let given = args(text("a"), "b", &[]);
    let records = vec![line_record(&path, 2, "a"), line_record(&path, 3, "a")];
    let ctx = test.ctx();
    let plan = Replace
        .plan(
            &given,
            StageInput::records(RecordStream::from_records(records)),
            &ctx,
        )
        .unwrap();
    let mut tx = test.log().begin(begin_request(COMMAND));
    apply_edits(plan, tx.as_mut(), &ctx).unwrap();
    tx.commit().unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"a\nb\nb\n");
}

/// Covers the case: content records with a range limit the replacement.
#[test]
fn content_records_with_a_range_limit_the_replacement() {
    let (test, path) = with_file("/data/a.txt", b"a\na\na\na\n");
    let record = Record::from(record::Content {
        path: value::Path::new(path.to_language_string()),
        range: Some(Range::new(Some(2), Some(3)).unwrap()),
        ..record::Content::default()
    });
    let given = args(text("a"), "b", &[]);
    let plan = plan(
        &test,
        &given,
        StageInput::records(RecordStream::once(record)),
    )
    .unwrap();
    assert_eq!(plan.changes[0].replacements, Some(2));
    let whole = Record::from(record::Content {
        path: value::Path::new(path.to_language_string()),
        ..record::Content::default()
    });
    let plan = self::plan(
        &test,
        &given,
        StageInput::records(RecordStream::once(whole)),
    )
    .unwrap();
    assert_eq!(plan.changes[0].replacements, Some(4));
}

/// Checks that match records are replaced with their groups.
#[test]
fn match_records_are_replaced_with_their_groups() {
    let (test, path) = with_file("/data/a.txt", b"key=1\nname=ann\n");
    let found = record::Match {
        path: value::Path::new(path.to_language_string()),
        no: 2,
        column: 1,
        start: 6,
        end: 14,
        text: "name=ann".to_owned(),
        groups: Some(vec![
            Some("name=ann".to_owned()),
            Some("name".to_owned()),
            None,
        ]),
        named: Some(
            [("value".to_owned(), Some("ann".to_owned()))]
                .into_iter()
                .collect(),
        ),
        ..record::Match::default()
    };
    let given = BoundArgs::new(COMMAND).with(WITH, ArgValue::Value(text("$1:${value}$2")), false);
    let plan = plan(
        &test,
        &given,
        StageInput::records(RecordStream::once(Record::from(found.clone()))),
    )
    .unwrap();
    let ctx = test.ctx();
    let mut tx = test.log().begin(begin_request(COMMAND));
    apply_edits(plan, tx.as_mut(), &ctx).unwrap();
    tx.commit().unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"key=1\nname:ann\n");

    let moved = record::Match {
        text: "other".to_owned(),
        ..found
    };
    let error = self::plan(
        &test,
        &given,
        StageInput::records(RecordStream::once(Record::from(moved))),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
}

/// Covers the case: a record of a line replaces every match of the line.
#[test]
fn the_further_matches_of_a_line_record_are_replaced_too() {
    let (test, path) = with_file("/data/a.txt", b"see v1/a and v2/b\n");
    let found = record::Match {
        path: value::Path::new(path.to_language_string()),
        no: 1,
        column: 5,
        text: "v1/".to_owned(),
        groups: Some(vec![Some("v1/".to_owned()), Some("1".to_owned())]),
        others: Some(vec![record::MatchPart {
            column: 14,
            text: "v2/".to_owned(),
            groups: Some(vec![Some("v2/".to_owned()), Some("2".to_owned())]),
            named: None,
        }]),
        ..record::Match::default()
    };
    let given = BoundArgs::new(COMMAND).with(WITH, ArgValue::Value(text("w$1/")), false);
    let plan = plan(
        &test,
        &given,
        StageInput::records(RecordStream::once(Record::from(found))),
    )
    .unwrap();
    assert_eq!(plan.changes[0].replacements, Some(2));
    let ctx = test.ctx();
    let mut tx = test.log().begin(begin_request(COMMAND));
    apply_edits(plan, tx.as_mut(), &ctx).unwrap();
    tx.commit().unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"see w1/a and w2/b\n");
}

/// Covers the case: records of other kinds are rejected.
#[test]
fn records_of_other_kinds_are_rejected() {
    let (test, path) = with_file("/data/a.txt", b"a\n");
    let entry = Record::new(RecordKind::Row).with("path", Value::Path(path.to_language_string()));
    let given = args(text("a"), "b", &[]);
    let error = plan(
        &test,
        &given,
        StageInput::records(RecordStream::once(entry)),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    let mixed = vec![
        line_record(&path, 1, "a"),
        Record::from(record::Match {
            path: value::Path::new(path.to_language_string()),
            no: 1,
            column: 1,
            text: "a".to_owned(),
            ..record::Match::default()
        }),
    ];
    let error = plan(
        &test,
        &given,
        StageInput::records(RecordStream::from_records(mixed)),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
}

/// Covers the case: line positions map to offsets.
#[test]
fn line_positions_map_to_offsets() {
    let text = "ab\nc\u{105}d\n";
    let lines = LineStarts::new(text);
    assert_eq!(lines.offset(text, 1, 1), Some(0));
    assert_eq!(lines.offset(text, 2, 2), Some(4));
    assert_eq!(lines.offset(text, 2, 3), Some(6));
    assert_eq!(lines.offset(text, 2, 4), Some(7));
    assert_eq!(lines.offset(text, 2, 5), None);
    assert_eq!(lines.offset(text, 9, 1), None);
    assert_eq!(lines.offset(text, 1, 0), None);
    assert_eq!(lines.line_of(3), 2);
    let hit = lines.hit(text, 0..4, String::new());
    assert_eq!((hit.line, hit.end_line, hit.column), (1, 2, 1));
}

/// Covers the case: helpers follow the text style.
#[test]
fn helpers_follow_the_text_style() {
    assert_eq!(line_ending_of("a\r\nb\r\nc\n"), "\r\n");
    assert_eq!(line_ending_of("a\nb\r\n"), "\n");
    assert_eq!(to_line_ending("a\nb\r\n", "\r\n"), "a\r\nb\r\n");
    assert!(at_word_boundaries("a foo b", &(2..5)));
    assert!(!at_word_boundaries("afoo b", &(1..4)));
    assert!(is_identifier("old_name"));
    assert!(!is_identifier("old name"));
    assert!(!is_identifier("1st"));
    assert!(has_file_type(&abs("/a/b.Go"), &["go".to_owned()]));
    assert!(!has_file_type(&abs("/a/Makefile"), &["go".to_owned()]));
    assert!(has_file_type(&abs("/a/Makefile"), &[]));
    let (out, spans, count) = splice(
        "abcdef",
        &[
            Hit {
                start: 1,
                end: 3,
                line: 1,
                end_line: 1,
                column: 2,
                replacement: "X".to_owned(),
            },
            Hit {
                start: 2,
                end: 4,
                line: 1,
                end_line: 1,
                column: 3,
                replacement: "Y".to_owned(),
            },
        ],
    );
    assert_eq!((out.as_str(), count), ("aXdef", 1));
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0], 1..2);
}

/// Covers the case: static check reports paths and rejects bad patterns.
#[test]
fn static_check_reports_paths_and_rejects_bad_patterns() {
    let given = args(text("a"), "b", &[(IN, Value::Path("/data".to_owned()))]);
    assert_eq!(static_info(&given).unwrap().paths, ["/data"]);
    let listed = args(
        text("a"),
        "b",
        &[(IN, Value::List(vec![text("/x"), text("/y")]))],
    );
    assert_eq!(static_info(&listed).unwrap().paths, ["/x", "/y"]);
    let broken = args(regex("("), "b", &[]);
    assert_eq!(static_info(&broken).unwrap_err().code(), ErrorCode::Regex);
}

/// Covers the case: nearest fragments are collected only when a missing pattern is an error.
#[test]
fn nearest_fragments_are_collected_only_when_a_missing_pattern_is_an_error() {
    let (test, path) = with_file("/data/a.txt", b"let total = price * count;\n");
    let ctx = test.ctx();
    let target = Target {
        path: path.clone(),
        origin: Origin::Named,
        etag: None,
        work: Work::Pattern(Region::Whole),
    };
    let skipping = args(
        text("let total = price * amount;"),
        "x",
        &[in_paths(&[&path])],
    );
    let options = Options::from_args(&skipping).unwrap();
    let mut run = Run::new(&options, 1);
    run.file(&ctx, &target, None).unwrap();
    assert!(run.nearest.is_empty());

    let failing = args(
        text("let total = price * amount;"),
        "x",
        &[
            in_paths(&[&path]),
            (params::ON_MISSING, Value::Enum("error".to_owned())),
        ],
    );
    let options = Options::from_args(&failing).unwrap();
    let mut run = Run::new(&options, 1);
    run.file(&ctx, &target, None).unwrap();
    assert_eq!(run.nearest.len(), 1);
}

/// Covers the case: line anchors match before carriage returns and replacements keep crlf.
#[test]
fn line_anchors_match_before_carriage_returns_and_replacements_keep_crlf() {
    let (test, path) = with_file("/data/a.txt", b"foo\r\nbar foo\r\n");
    let given = args(regex("foo$"), "baz\nqux", &[in_paths(&[&path])]);
    run(&test, &given).unwrap();
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        b"baz\r\nqux\r\nbar baz\r\nqux\r\n"
    );
}

/// Covers the case: empty regular expression matches are replaced at every position.
#[test]
fn empty_regular_expression_matches_are_replaced_at_every_position() {
    let (test, path) = with_file("/data/a.txt", b"ab");
    let given = args(regex("x*"), "-", &[in_paths(&[&path])]);
    let outcome = run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"-a-b-");
    assert_eq!(outcome.changes[0].replacements, Some(3));
}

/// Covers the case: an empty match never splits a crlf line ending.
#[test]
fn an_empty_match_never_splits_a_crlf_line_ending() {
    let (test, path) = with_file("/data/a.txt", b"a\r\nb\r\n");
    let given = args(regex("x*"), "-", &[in_paths(&[&path])]);
    run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"-a-\r\n-b-\r\n-");
}

/// Covers the case: a search without a match in one file names the file.
#[test]
fn a_search_without_a_match_in_one_file_names_the_file() {
    let (test, path) = with_file("/data/a.txt", b"alpha\n");
    let given = args(text("missing"), "x", &[in_paths(&[&path])]);
    let plan = plan(&test, &given, StageInput::none()).unwrap();
    assert_eq!(plan.notable[0].code, Notable::NothingMatched);
    assert_eq!(
        plan.notable[0].path.as_deref(),
        Some(path.to_language_string().as_str())
    );
    assert_eq!(plan.notable[0].count, None);
}

/// Covers the case: literal replacements insert dollar signs and backslashes as written.
#[test]
fn literal_replacements_insert_dollar_signs_and_backslashes_as_written() {
    let (test, path) = with_file("/data/a.txt", b"a\n");
    let given = args(text("a"), r"$1\d$$", &[in_paths(&[&path])]);
    run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"$1\\d$$\n");
}

/// Covers the case: look ahead patterns use the backtracking engine.
#[test]
fn look_ahead_patterns_use_the_backtracking_engine() {
    let (test, path) = with_file("/data/a.txt", b"foobar foobaz\n");
    let given = args(regex("foo(?=bar)"), "X", &[in_paths(&[&path])]);
    run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"Xbar foobaz\n");
}

/// Covers the case: whole word and case insensitive options apply to regular expressions.
#[test]
fn whole_word_and_case_insensitive_options_apply_to_regular_expressions() {
    let (test, path) = with_file("/data/a.txt", b"Cat concat cat\n");
    let given = args(
        regex("cat"),
        "dog",
        &[
            in_paths(&[&path]),
            (WHOLE_WORD, Value::Bool(true)),
            (CASE_SENSITIVE, Value::Bool(false)),
        ],
    );
    run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"dog concat dog\n");
}

/// Covers the case: if match with another tag fails with stale before any change.
#[test]
fn if_match_with_another_tag_fails_with_stale_before_any_change() {
    let (test, path) = with_file("/data/a.txt", b"old\n");
    let ctx = test.ctx();
    let file = read_text(&ctx, &path, EncodingParam::Auto).unwrap();
    let mut tag = file.etag();
    tag.size += 1;
    let given = args(
        text("old"),
        "new",
        &[
            in_paths(&[&path]),
            (
                params::IF_MATCH,
                Value::Text(crate::common::etag::etag_text(&tag)),
            ),
        ],
    );
    let error = plan(&test, &given, StageInput::none()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"old\n");
}

/// Content record that `read` gives for the path, with the tag of the path
/// as `read` reports it.
fn read_record(ctx: &ExecCtx, path: &AbsPath) -> Record {
    use nurt_contracts::stage::{ReadStage, StageData};
    let given = BoundArgs::new("read").with(
        "path",
        ArgValue::Value(Value::Path(path.to_language_string())),
        false,
    );
    let read = crate::commands::read::Read::default();
    let output = read.execute(&given, StageInput::none(), ctx).unwrap();
    let StageData::Records(stream) = output.data else {
        panic!("read gives records");
    };
    let mut records: Vec<Record> = stream.collect::<Result<_>>().unwrap();
    assert_eq!(records.len(), 1);
    records.remove(0)
}

/// Checks that the tag `read` gives for a link is accepted by `if_match`
/// and as the tag of an input record: the file the link names is changed
/// and the link stays a link.
#[test]
fn the_tag_read_gives_for_a_link_is_accepted() {
    let (test, real) = with_file("/data/real.txt", b"old\n");
    let link = abs("/data/link.txt");
    test.fs().symlink("real.txt", &link).unwrap();
    let ctx = test.ctx();
    let record = read_record(&ctx, &link);
    let tag = record::Content::try_from(record.clone()).unwrap().etag;
    let given = args(
        text("old"),
        "mid",
        &[in_paths(&[&link]), (params::IF_MATCH, Value::Text(tag))],
    );
    run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&real).unwrap(), b"mid\n");

    let record = read_record(&ctx, &link);
    let piped = args(text("mid"), "new", &[]);
    let plan = plan(
        &test,
        &piped,
        StageInput::records(RecordStream::once(record)),
    )
    .unwrap();
    let mut tx = test.log().begin(begin_request(COMMAND));
    apply_edits(plan, tx.as_mut(), &ctx).unwrap();
    tx.commit().unwrap();
    assert_eq!(test.fs().read_file(&real).unwrap(), b"new\n");
    let entry = nurt_contracts::fs::Fs::metadata(test.fs().as_ref(), &link, Follow::NoFollow);
    assert_eq!(entry.unwrap().kind, FileKind::Symlink);
}

/// Covers the case: replacement keeps the byte order mark and a missing final line break.
#[test]
fn replacement_keeps_the_byte_order_mark_and_a_missing_final_line_break() {
    let (test, path) = with_file("/data/a.txt", b"\xef\xbb\xbfold line");
    let given = args(text("old"), "new", &[in_paths(&[&path])]);
    run(&test, &given).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"\xef\xbb\xbfnew line");
}

/// Checks that match records locate columns in characters not bytes.
#[test]
fn match_records_locate_columns_in_characters_not_bytes() {
    let (test, path) = with_file("/data/a.txt", "\u{17c}\u{f3}\u{142}w x\n".as_bytes());
    let found = record::Match {
        path: value::Path::new(path.to_language_string()),
        no: 1,
        column: 6,
        start: 8,
        end: 9,
        text: "x".to_owned(),
        ..record::Match::default()
    };
    let given = BoundArgs::new(COMMAND).with(WITH, ArgValue::Value(text("y")), false);
    let plan = plan(
        &test,
        &given,
        StageInput::records(RecordStream::once(Record::from(found))),
    )
    .unwrap();
    let ctx = test.ctx();
    let mut tx = test.log().begin(begin_request(COMMAND));
    apply_edits(plan, tx.as_mut(), &ctx).unwrap();
    tx.commit().unwrap();
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        "\u{17c}\u{f3}\u{142}w y\n".as_bytes()
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
