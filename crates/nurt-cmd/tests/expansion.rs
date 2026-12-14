// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/tests/expansion.rs
// Responsibility:   Percent expansion, environment and encodings through the public interface, with the case tables.
// Dependencies:     nurt_cmd, serde, tempfile, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Percent expansion, environment and encodings through the public
//! interface, and the case tables `tests/cmd/units/modifiers.toml` and
//! `tests/cmd/units/percent.toml`.

#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by unwrapping"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use nurt_cmd::encoding::{decode, encode, is_supported};
use nurt_cmd::env::{
    DynamicVariables, Environment, EnvironmentError, NoDynamicVariables, SystemDynamicVariables,
};
use nurt_cmd::expand::modifiers::{
    ATTRIBUTE_ARCHIVE, ATTRIBUTE_DIRECTORY, ATTRIBUTE_HIDDEN, ATTRIBUTE_READONLY, ATTRIBUTE_SYSTEM,
    FileTime, PathQuery,
};
use nurt_cmd::expand::paths::{SystemPathQuery, VirtualPathQuery};
use nurt_cmd::expand::{
    ExpansionContext, ExpansionError, ExpansionMode, expand_percent, substitute, substring,
};
use nurt_cmd::limits::{MAX_LINE_LENGTH, MAX_VARIABLE_LENGTH, utf16_length};
use serde::Deserialize;

/// One file of the in-memory tree of a table case.
#[derive(Debug, Deserialize)]
struct FileSpec {
    path: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    attributes: String,
    #[serde(default)]
    time: Option<String>,
    #[serde(default)]
    short: Option<String>,
}

/// One case of a table.
#[derive(Debug, Deserialize)]
struct Case {
    id: String,
    input: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    files: Vec<FileSpec>,
    #[serde(default)]
    drives: BTreeMap<String, String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    extensions: Option<bool>,
    expected: String,
}

#[derive(Debug, Deserialize)]
struct Suite {
    case: Vec<Case>,
}

fn load(table: &str) -> Vec<Case> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("cmd")
        .join("units")
        .join(table);
    let text = std::fs::read_to_string(&path).expect("the table can be read");
    toml::from_str::<Suite>(&text)
        .expect("the table is valid TOML of cases")
        .case
}

fn attribute_bits(letters: &str) -> u32 {
    letters.chars().fold(0, |bits, letter| {
        bits | match letter {
            'a' => ATTRIBUTE_ARCHIVE,
            'r' => ATTRIBUTE_READONLY,
            'h' => ATTRIBUTE_HIDDEN,
            's' => ATTRIBUTE_SYSTEM,
            'd' => ATTRIBUTE_DIRECTORY,
            other => unreachable!("unknown attribute letter {other}"),
        }
    })
}

fn parse_time(text: &str) -> FileTime {
    let (date, clock) = text.split_once(' ').unwrap();
    let date: Vec<u16> = date.split('-').map(|part| part.parse().unwrap()).collect();
    let clock: Vec<u8> = clock.split(':').map(|part| part.parse().unwrap()).collect();
    FileTime {
        year: date[0],
        month: u8::try_from(date[1]).unwrap(),
        day: u8::try_from(date[2]).unwrap(),
        hour: clock[0],
        minute: clock[1],
    }
}

fn build_paths(case: &Case) -> VirtualPathQuery {
    let mut paths = VirtualPathQuery::new(case.cwd.as_deref().unwrap_or("C:\\work"));
    for (drive, directory) in &case.drives {
        paths.set_drive_directory(drive.chars().next().unwrap(), directory);
    }
    for file in &case.files {
        let time = file
            .time
            .as_deref()
            .map_or_else(|| parse_time("2026-01-01 00:00"), parse_time);
        let bits = attribute_bits(&file.attributes);
        if bits & ATTRIBUTE_DIRECTORY != 0 {
            paths.add_directory(&file.path, time);
        } else {
            paths.add_file(&file.path, file.size, bits, time);
        }
        if let Some(short) = &file.short {
            paths.set_short_name(&file.path, short);
        }
    }
    paths
}

fn run_case(case: &Case) -> Result<String, ExpansionError> {
    let environment = Environment::from_pairs(case.env.iter());
    let paths = build_paths(case);
    let all_arguments = case
        .args
        .iter()
        .skip(1)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let mut context = ExpansionContext::batch(&environment, &NoDynamicVariables, &paths)
        .with_arguments(&case.args, &all_arguments)
        .with_extensions(case.extensions.unwrap_or(true));
    if case.mode.as_deref() == Some("interactive") {
        context.mode = ExpansionMode::Interactive;
    }
    expand_percent(&case.input, &context)
}

fn run_table(table: &str) -> (usize, Vec<String>) {
    let cases = load(table);
    let mut seen = BTreeSet::new();
    let mut failures = Vec::new();
    for case in &cases {
        if !seen.insert(case.id.clone()) {
            failures.push(format!("{}: duplicate id", case.id));
        }
        match run_case(case) {
            Ok(actual) if actual == case.expected => {}
            Ok(actual) => failures.push(format!(
                "{}: input {:?} expected {:?} actual {:?}",
                case.id, case.input, case.expected, actual
            )),
            Err(error) => failures.push(format!(
                "{}: input {:?} failed: {error}",
                case.id, case.input
            )),
        }
    }
    (cases.len(), failures)
}

#[test]
fn the_modifier_table_has_the_expected_results() {
    let (count, failures) = run_table("modifiers.toml");
    assert!(count >= 120, "only {count} modifier cases");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_percent_table_has_the_expected_results() {
    let (count, failures) = run_table("percent.toml");
    assert!(count >= 60, "only {count} percent cases");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn batch_expand(line: &str, pairs: &[(&str, &str)]) -> String {
    let environment = Environment::from_pairs(pairs.iter().copied());
    let paths = VirtualPathQuery::new("C:\\work");
    let context = ExpansionContext::batch(&environment, &NoDynamicVariables, &paths);
    expand_percent(line, &context).unwrap()
}

fn interactive_expand(line: &str, pairs: &[(&str, &str)]) -> String {
    let environment = Environment::from_pairs(pairs.iter().copied());
    let paths = VirtualPathQuery::new("C:\\work");
    let context = ExpansionContext::interactive(&environment, &NoDynamicVariables, &paths);
    expand_percent(line, &context).unwrap()
}

#[test]
fn doubled_percent_signs_collapse_only_in_a_batch_file() {
    assert_eq!(batch_expand("100%%", &[]), "100%");
    assert_eq!(interactive_expand("100%%", &[]), "100%%");
}

#[test]
fn an_unpaired_percent_sign_is_removed_only_in_a_batch_file() {
    assert_eq!(batch_expand("a%b", &[]), "ab");
    assert_eq!(interactive_expand("a%b", &[]), "a%b");
}

#[test]
fn undefined_variables_are_empty_in_a_batch_file_and_kept_when_interactive() {
    assert_eq!(batch_expand("[%nothing%]", &[]), "[]");
    assert_eq!(interactive_expand("[%nothing%]", &[]), "[%nothing%]");
    assert_eq!(interactive_expand("[%x%]", &[("x", "1")]), "[1]");
}

#[test]
fn an_expanded_value_is_not_scanned_again() {
    assert_eq!(batch_expand("%x%", &[("x", "%y%"), ("y", "1")]), "%y%");
    assert_eq!(batch_expand("%x%", &[("x", "%%")]), "%%");
}

#[test]
fn variable_names_are_matched_without_regard_to_case() {
    assert_eq!(
        batch_expand("%PATH%|%path%|%Path%", &[("Path", "p")]),
        "p|p|p"
    );
}

#[test]
fn a_percent_sign_never_pairs_across_the_lines_of_a_block() {
    assert_eq!(batch_expand("echo %a\n%b%", &[("b", "B")]), "echo a\nB");
    assert_eq!(
        batch_expand("(\necho %x%\n)", &[("x", "1")]),
        "(\necho 1\n)"
    );
}

#[test]
fn arguments_come_from_the_frame() {
    let environment = Environment::new();
    let paths = VirtualPathQuery::new("C:\\work");
    let arguments = vec!["run.bat".to_owned(), "one".to_owned(), "two".to_owned()];
    let context = ExpansionContext::batch(&environment, &NoDynamicVariables, &paths)
        .with_arguments(&arguments, "one two");
    let expand = |line: &str| expand_percent(line, &context).unwrap();
    assert_eq!(expand("%0|%1|%2|%3"), "run.bat|one|two|");
    assert_eq!(expand("%*"), "one two");
    assert_eq!(expand("%10"), "one0");
    assert_eq!(expand("%~nx0"), "run.bat");
    let interactive = ExpansionContext::interactive(&environment, &NoDynamicVariables, &paths)
        .with_arguments(&arguments, "one two");
    assert_eq!(expand_percent("%1 %*", &interactive).unwrap(), "%1 %*");
}

#[test]
fn without_command_extensions_only_plain_references_work() {
    let environment = Environment::from_pairs([("s", "abcdef")]);
    let paths = VirtualPathQuery::new("C:\\work");
    let context =
        ExpansionContext::batch(&environment, &NoDynamicVariables, &paths).with_extensions(false);
    assert_eq!(expand_percent("%s%", &context).unwrap(), "abcdef");
    assert_eq!(expand_percent("[%s:~1,2%]", &context).unwrap(), "[]");
    assert_eq!(expand_percent("[%s:b=x%]", &context).unwrap(), "[]");
}

#[test]
fn a_line_of_exactly_the_limit_is_accepted_and_a_longer_one_is_refused() {
    let environment = Environment::new();
    let paths = VirtualPathQuery::new("C:\\work");
    let context = ExpansionContext::batch(&environment, &NoDynamicVariables, &paths);
    let at_limit = "a".repeat(MAX_LINE_LENGTH);
    assert_eq!(expand_percent(&at_limit, &context).unwrap(), at_limit);
    let over_limit = "a".repeat(MAX_LINE_LENGTH + 1);
    assert_eq!(
        expand_percent(&over_limit, &context),
        Err(ExpansionError::LineTooLong)
    );
}

#[test]
fn the_limit_applies_after_expansion_and_to_each_line_of_a_block() {
    let long = "b".repeat(5000);
    let environment = Environment::from_pairs([("v", long.as_str())]);
    let paths = VirtualPathQuery::new("C:\\work");
    let context = ExpansionContext::batch(&environment, &NoDynamicVariables, &paths);
    assert_eq!(
        expand_percent("%v%%v%", &context),
        Err(ExpansionError::LineTooLong)
    );
    assert_eq!(expand_percent("%v%\n%v%", &context).unwrap().len(), 10_001);
    assert_eq!(
        ExpansionError::LineTooLong.to_string(),
        "The input line is too long."
    );
}

#[test]
fn dynamic_variables_apply_while_no_variable_of_that_name_is_stored() {
    let mut dynamic = SystemDynamicVariables::new();
    dynamic.set_error_level(3);
    dynamic.set_command_line("cmd /c x");
    let paths = VirtualPathQuery::new("C:\\work");
    let mut environment = Environment::new();
    let context = ExpansionContext::batch(&environment, &dynamic, &paths);
    assert_eq!(
        expand_percent(
            "%ERRORLEVEL%|%errorlevel%|%CMDEXTVERSION%|%CMDCMDLINE%",
            &context
        )
        .unwrap(),
        "3|3|2|cmd /c x"
    );
    environment.set("ErrorLevel", "9").unwrap();
    let context = ExpansionContext::batch(&environment, &dynamic, &paths);
    assert_eq!(expand_percent("%ERRORLEVEL%", &context).unwrap(), "9");
}

#[test]
fn random_stays_in_its_range_and_varies() {
    let dynamic = SystemDynamicVariables::new();
    let values: Vec<u32> = (0..50)
        .map(|_| dynamic.value("RANDOM").unwrap().parse().unwrap())
        .collect();
    assert!(values.iter().all(|value| *value <= 32767));
    assert!(values.iter().collect::<BTreeSet<_>>().len() > 1);
}

#[test]
fn date_and_time_have_the_shape_of_cmd() {
    let dynamic = SystemDynamicVariables::new();
    let date = dynamic.value("DATE").unwrap();
    assert_eq!(date.len(), 14, "{date}");
    let time = dynamic.value("TIME").unwrap();
    assert_eq!(time.len(), 11, "{time}");
    assert!(time.contains(':') && time.contains('.'));
    assert!(dynamic.value("NOT_DYNAMIC").is_none());
}

#[test]
fn the_environment_keeps_the_first_spelling_and_sorts_alphabetically() {
    let mut environment = Environment::new();
    environment.set("Path", "a").unwrap();
    environment.set("alpha", "1").unwrap();
    environment.set("PATH", "b").unwrap();
    environment.set("Zeta", "z").unwrap();
    let listing: Vec<(&str, &str)> = environment.iter().collect();
    assert_eq!(listing, [("alpha", "1"), ("Path", "b"), ("Zeta", "z")]);
    assert_eq!(environment.spelling("path"), Some("Path"));
    assert!(environment.contains("ZETA"));
}

#[test]
fn setting_an_empty_value_removes_the_variable() {
    let mut environment = Environment::from_pairs([("a", "1"), ("b", "2")]);
    environment.set("A", "").unwrap();
    assert!(!environment.contains("a"));
    assert_eq!(environment.len(), 1);
    assert!(environment.remove("b"));
    assert!(!environment.remove("b"));
    assert!(environment.is_empty());
}

#[test]
fn invalid_names_and_long_values_are_rejected() {
    let mut environment = Environment::new();
    assert_eq!(environment.set("", "x"), Err(EnvironmentError::EmptyName));
    assert_eq!(
        environment.set("a=b", "x"),
        Err(EnvironmentError::InvalidName)
    );
    let value = "v".repeat(MAX_VARIABLE_LENGTH + 1);
    assert_eq!(
        environment.set("big", &value),
        Err(EnvironmentError::ValueTooLong)
    );
    let value = "v".repeat(MAX_VARIABLE_LENGTH);
    assert_eq!(environment.set("big", &value), Ok(()));
    assert_eq!(
        utf16_length(environment.get("big").unwrap()),
        MAX_VARIABLE_LENGTH
    );
}

#[test]
fn hidden_variables_are_stored_but_not_listed() {
    let mut environment = Environment::new();
    environment.set_drive_directory('c', "C:\\work");
    environment.set_exit_code(-1);
    environment.set("visible", "1").unwrap();
    assert_eq!(environment.drive_directory('C'), Some("C:\\work"));
    assert_eq!(environment.get("=C:"), Some("C:\\work"));
    assert_eq!(environment.get("=ExitCode"), Some("FFFFFFFF"));
    let names: Vec<&str> = environment.visible().map(|(name, _)| name).collect();
    assert_eq!(names, ["visible"]);
    assert_eq!(environment.len(), 3);
    environment.set_exit_code(65);
    assert_eq!(environment.get("=ExitCodeAscii"), Some("A"));
}

#[test]
fn a_prefix_lists_the_variables_that_start_with_it() {
    let environment = Environment::from_pairs([("Path", "1"), ("PATHEXT", "2"), ("Other", "3")]);
    let listing = environment.with_prefix("pat");
    assert_eq!(listing, [("Path", "1"), ("PATHEXT", "2")]);
}

#[test]
fn the_environment_is_cloned_for_setlocal() {
    let mut environment = Environment::from_pairs([("a", "1")]);
    let saved = environment.clone();
    environment.set("a", "2").unwrap();
    assert_eq!(saved.get("a"), Some("1"));
    assert_ne!(saved, environment);
}

#[test]
fn substring_and_substitute_follow_the_rules_of_cmd() {
    assert_eq!(substring("abcdef", "0,1").as_deref(), Some("a"));
    assert_eq!(substring("abcdef", "-3,2").as_deref(), Some("de"));
    assert_eq!(substring("abcdef", "9").as_deref(), Some(""));
    assert_eq!(substring("abcdef", "1,").as_deref(), None);
    assert_eq!(substring("abcdef", "a,1").as_deref(), None);
    assert_eq!(substitute("aXbxc", "x=-").as_deref(), Some("a-b-c"));
    assert_eq!(substitute("abc", "=x").as_deref(), Some("abc"));
    assert_eq!(substitute("abc", "no equals sign"), None);
}

#[test]
fn the_system_path_query_reads_the_real_file_system() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("sample.txt");
    std::fs::write(&file, b"12345").unwrap();
    let name = file.to_string_lossy().into_owned();
    let query = SystemPathQuery;
    assert_eq!(query.size(&name), Some(5));
    assert!(query.exists(&name));
    assert!(query.modified(&name).is_some());
    let attributes = query.attributes(&name).unwrap();
    assert_eq!(attributes & ATTRIBUTE_DIRECTORY, 0);
    let folder = directory.path().to_string_lossy().into_owned();
    assert_ne!(query.attributes(&folder).unwrap() & ATTRIBUTE_DIRECTORY, 0);
    assert_eq!(query.size(&folder), Some(0));
    assert!(!query.exists(&format!("{name}.missing")));
}

#[test]
fn code_pages_round_trip_the_letters_of_central_europe() {
    let text = "\u{105}\u{107}\u{119}\u{142}\u{144}\u{f3}\u{15b}\u{17a}\u{17c}";
    for page in [852_u16, 1250, 65001] {
        assert!(is_supported(page));
        assert_eq!(decode(&encode(text, page), page), text, "page {page}");
    }
    assert_eq!(encode("\u{105}", 852), [0xA5]);
    assert_eq!(encode("\u{105}", 1250), [0xB9]);
    assert_eq!(encode("\u{105}", 437), b"?");
}

#[test]
fn a_byte_order_mark_is_skipped_only_for_utf8() {
    assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a'], 65001), "a");
    assert_eq!(
        decode(&[0xEF, 0xBB, 0xBF, b'a'], 437),
        "\u{2229}\u{2557}\u{2510}a"
    );
    assert_eq!(decode(b"abc", 850), "abc");
    assert_eq!(decode(&[0xD5], 1250), "\u{150}");
}

#[test]
fn an_unsupported_code_page_is_read_as_windows_1252() {
    assert!(!is_supported(1));
    assert_eq!(decode(&[0xE9], 1), "\u{e9}");
    assert_eq!(encode("\u{e9}", 1), [0xE9]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
