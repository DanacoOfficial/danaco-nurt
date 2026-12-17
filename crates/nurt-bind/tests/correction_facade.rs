// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/correction_facade.rs
// Responsibility:   Behaviour of `bind_with_correction` that the corpora do not express.
// Dependencies:     bind_support, nurt_contracts, nurt_correct, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-06
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Behaviour of `bind_with_correction` that the corpora do not express:
//! positions, revisions, the switch, the budget, the store of candidates and
//! the errors of binding without correction.

mod bind_support;

use std::time::Duration;

use bind_support::{catalog, expected_names, linux};
use nurt_bind::{
    BindContext, Outcome, UNCORRECTED_REV, bind, bind_with_correction, offer_candidates,
};
use nurt_contracts::config::Config;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_contracts::spec::Os;
use nurt_correct::candidates::{ManualClock, Store};
use nurt_correct::policy::Class;
use nurt_correct::tables::load_embedded;
use nurt_syntax::parse::{ParseOptions, parse};

fn corrected_with(text: &str, config: &Config, context: &BindContext) -> Result<Outcome, Error> {
    let tables = load_embedded().unwrap();
    bind_with_correction(text, SyntaxVariant::A, catalog(), &tables, config, context)
}

fn corrected(text: &str) -> Result<Outcome, Error> {
    corrected_with(text, &Config::default(), &linux())
}

fn rules(outcome: &Outcome) -> Vec<String> {
    outcome
        .corrections
        .iter()
        .map(|correction| correction.rule.to_string())
        .collect()
}

#[test]
fn accepts_a_valid_program_without_corrections() {
    let outcome = corrected("find \"/srv/app\" glob: \"*.go\" |> first 5").unwrap();
    assert!(outcome.corrections.is_empty());
    assert_eq!(outcome.bound.corr_rev, load_embedded().unwrap().corr_rev());
    assert!(outcome.canonical.starts_with("find \"/srv/app\""));
}

#[test]
fn positions_a_value_correction_at_the_written_value() {
    let outcome = corrected("find \"/srv/app\" |> sort size order: decs").unwrap();
    assert_eq!(rules(&outcome), ["V01"]);
    let correction = &outcome.corrections[0];
    assert_eq!(correction.id, "C1");
    let at = correction.at.unwrap();
    assert_eq!((at.line, at.column, at.length), (1, 37, Some(4)));
    assert_eq!(
        (correction.from.as_str(), correction.to.as_str()),
        ("decs", "desc")
    );
}

#[test]
fn numbers_lexical_and_binding_corrections_by_position() {
    let outcome = corrected("Find \"/srv/app\" |> sotr size order: decs").unwrap();
    assert_eq!(rules(&outcome), ["L03", "L01", "V01"]);
    let ids: Vec<&str> = outcome
        .corrections
        .iter()
        .map(|correction| correction.id.as_str())
        .collect();
    assert_eq!(ids, ["C1", "C2", "C3"]);
}

#[test]
fn binds_as_written_when_correction_is_disabled() {
    let mut config = Config::default();
    config.correction.enabled = false;
    let error = corrected_with("fnid \"/srv/app\"", &config, &linux()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownCommand);
    let outcome = corrected_with("find \"/srv/app\"", &config, &linux()).unwrap();
    assert_eq!(outcome.bound.corr_rev, UNCORRECTED_REV);
}

#[test]
fn rejects_a_program_over_the_budget_with_its_corrected_form() {
    let mut config = Config::default();
    config.correction.max_read = 1;
    let error = corrected_with(
        "find \"/srv/app\" hiden: false |> sort size order: decs",
        &config,
        &linux(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Ambiguous);
    assert_eq!(error.candidates.len(), 1);
    assert!(error.candidates[0].program.contains("hidden: false"));
    assert!(error.candidates[0].program.contains("order: desc"));
}

#[test]
fn offers_the_candidates_of_an_ambiguous_change_for_acceptance() {
    let error = corrected("run [\"make\"] cwd: \"/srv/app\" max_memory: \"512M\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Ambiguous);
    assert_eq!(error.candidates.len(), 2);
    let clock = ManualClock::new();
    let mut store = Store::new(Duration::from_secs(600), &clock);
    let offered = offer_candidates(error, &mut store);
    let reference = offered.candidates[0].reference.clone().unwrap();
    let accepted = store.accept(&reference).unwrap();
    assert_eq!(accepted, offered.candidates[0].program);
    assert!(accepted.contains("max_memory: 0.5gib"), "{accepted}");
}

#[test]
fn asks_before_reading_a_regular_expression_as_a_path_in_a_change() {
    let error = corrected("find /etc/ |> remove").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Ambiguous);
    let outcome = corrected("list /etc/").unwrap();
    assert_eq!(outcome.canonical, "list \"/etc\"");
}

#[test]
fn accepts_an_unquoted_path_in_a_path_place() {
    for (written, canonical) in [
        ("info /tmp", "info \"/tmp\""),
        ("info /tmp/a*.txt", "info \"/tmp/a*.txt\""),
        ("info /home/user/f[1].txt", "info \"/home/user/f[1].txt\""),
        ("list /srv", "list \"/srv\""),
    ] {
        let outcome = corrected(written).unwrap();
        assert_eq!(outcome.canonical, canonical, "{written}");
    }
}

#[test]
fn keeps_the_rule_that_quotes_a_path_of_several_segments() {
    let outcome = corrected("info /srv/app/a.md").unwrap();
    assert_eq!(rules(&outcome), ["L21"]);
    assert_eq!(outcome.canonical, "info \"/srv/app/a.md\"");
}

#[test]
fn keeps_the_diagnostic_of_a_regular_expression_place() {
    let error = corrected("search /tmp \"/etc/hostname\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Lexical);
    let error = corrected("search /a.*b/z \"/etc/hostname\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Lexical);
    let outcome = corrected("search /danaco/ \"/etc/hostname\"").unwrap();
    assert!(outcome.corrections.is_empty());
}

#[test]
fn reports_the_error_of_the_rest_of_the_program_not_of_its_path() {
    let error = corrected("write /tmp/a/b.md \"x\\ny\"\nmode: create").unwrap_err();
    assert_ne!(error.code(), ErrorCode::Lexical, "{error:?}");
}

#[test]
fn does_not_quote_an_unquoted_path_when_correction_is_disabled() {
    let mut config = Config::default();
    config.correction.enabled = false;
    let error = corrected_with("info /tmp", &config, &linux()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Lexical);
}

#[test]
fn reports_a_changing_command_two_edits_away_as_unknown() {
    let error = corrected("decomprse \"/srv/app/a.gz\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownCommand);
    let expected = error.expected.clone().unwrap();
    let names: Vec<&str> = expected
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|name| name.as_str())
        .collect();
    assert!(names.contains(&"decompress"), "{names:?}");
    assert!(names.len() <= 8);
}

#[test]
fn takes_base_from_the_configuration() {
    let mut config = Config::default();
    config.scope.base = Some("/srv/app".to_owned());
    let outcome = corrected_with("find \"./src\"", &config, &linux()).unwrap();
    assert_eq!(rules(&outcome), ["L23"]);
    assert_eq!(outcome.canonical, "find \"/srv/app/src\"");
}

#[test]
fn prints_the_canonical_form_in_the_requested_variant() {
    let tables = load_embedded().unwrap();
    let outcome = bind_with_correction(
        "find path=\"/srv/app\" type=dir",
        SyntaxVariant::C,
        catalog(),
        &tables,
        &Config::default(),
        &BindContext::new(Os::Linux),
    )
    .unwrap();
    assert_eq!(rules(&outcome), ["V01"]);
    assert!(outcome.canonical.contains("type=directory"));
}

#[test]
fn moves_positional_arguments_before_named_ones() {
    let outcome = corrected("find glob: \"*.go\" \"/srv/app\"").unwrap();
    assert_eq!(rules(&outcome), ["L18"]);
    assert_eq!(outcome.canonical, "find \"/srv/app\" glob: \"*.go\"");
}

#[test]
fn a_command_name_after_a_comma_in_select_stays_a_field() {
    // `mount` is a command, but `select` collects any number of fields, so
    // after the comma is removed it is the second field, not a new stage.
    let error = corrected("find \"/srv/app\" |> select name, mount").unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownField, "{error:?}");
    assert_eq!(error.data().found.as_deref(), Some("mount"));
    let outcome = corrected("find \"/srv/app\" |> select name, path").unwrap();
    assert_eq!(rules(&outcome), ["L15"]);
    assert!(
        outcome.canonical.ends_with("select name path"),
        "{}",
        outcome.canonical
    );
}

#[test]
fn an_unknown_parameter_is_not_renamed_to_one_that_cannot_take_its_value() {
    let error = corrected("notebook.cells \"/srv/a.ipynb\" cell: 3").unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownParam, "{error:?}");
    assert_eq!(error.data().found.as_deref(), Some("cell"));
}

#[test]
fn splits_a_stage_at_a_missing_pipe_when_the_program_does_not_bind() {
    let outcome = corrected("find \"/srv/app\" glob: \"*.go\" search /x/").unwrap();
    assert_eq!(rules(&outcome), ["L14"]);
    assert!(
        outcome.canonical.ends_with("|> search /x/"),
        "{}",
        outcome.canonical
    );
}

#[test]
fn reports_an_unknown_field_without_correction() {
    let document = parse(
        "find \"/srv/app\" |> filter colour == \"red\"",
        SyntaxVariant::A,
        &ParseOptions::default(),
    )
    .unwrap();
    let error = bind(&document, catalog(), &linux()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownField);
    let names = expected_names(&error);
    // `expected` lists the closest fields; the message lists every field.
    assert!(!names.is_empty() && names.len() <= 8, "{names:?}");
    let message = &error.error().message;
    assert!(message.contains("path"), "{message}");
}

#[test]
fn keeps_fields_of_unknown_records_unchecked() {
    let document = parse(
        "processes |> select pid name |> filter anything > 1",
        SyntaxVariant::A,
        &ParseOptions::default(),
    )
    .unwrap();
    assert!(bind(&document, catalog(), &linux()).is_ok());
}

#[test]
fn positions_a_value_correction_in_characters_after_multi_byte_text() {
    let outcome = corrected("find \"/srv/é\" |> sort size order: decs").unwrap();
    assert_eq!(rules(&outcome), ["V01"]);
    let at = outcome.corrections[0].at.unwrap();
    assert_eq!((at.line, at.column, at.length), (1, 35, Some(4)));
    assert!(
        outcome.canonical.contains("/srv/é"),
        "{}",
        outcome.canonical
    );
    assert!(outcome.canonical.ends_with("order: desc"));
}

#[test]
fn positions_a_command_correction_in_characters_after_multi_byte_text() {
    let outcome = corrected("find \"/srv/日本語\" |> sotr size").unwrap();
    assert_eq!(rules(&outcome), ["L01"]);
    let at = outcome.corrections[0].at.unwrap();
    assert_eq!((at.line, at.column, at.length), (1, 20, Some(4)));
}

#[test]
fn keeps_multi_byte_paths_unchanged_without_corrections() {
    let outcome = corrected("find \"/srv/ünï/日本語\" glob: \"*.rs\"").unwrap();
    assert!(outcome.corrections.is_empty());
    assert!(outcome.canonical.contains("/srv/ünï/日本語"));
}

#[test]
fn offers_a_misspelt_name_of_a_changing_command_and_does_not_apply_it() {
    for (written, corrected) in [
        ("remvoe \"/srv/app/a.txt\"", "remove \"/srv/app/a.txt\""),
        (
            "mvoe \"/srv/app/a.txt\" to: \"/srv/b.txt\"",
            "move \"/srv/app/a.txt\" to: \"/srv/b.txt\"",
        ),
    ] {
        let error = corrected_with(written, &Config::default(), &linux()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Ambiguous, "{written}");
        let programs: Vec<&str> = error
            .data()
            .candidates
            .iter()
            .map(|candidate| candidate.program.as_str())
            .collect();
        assert_eq!(programs, [corrected], "{written}");
    }
}

#[test]
fn applies_a_misspelt_name_of_a_reading_command() {
    let outcome = corrected("fnid \"/srv/app\" glob: \"*.go\"").unwrap();
    assert_eq!(rules(&outcome), ["L01"]);
    assert_eq!(outcome.canonical, "find \"/srv/app\" glob: \"*.go\"");
}

#[test]
fn applies_a_misspelt_name_of_a_reading_command_in_a_changing_program() {
    let error = corrected("fnid \"/srv/app\" glob: \"*.tmp\" |> remvoe").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Ambiguous);
    assert_eq!(
        error.data().candidates[0].program,
        "find \"/srv/app\" glob: \"*.tmp\"\n|> remove"
    );
}

#[test]
fn reads_a_text_with_unknown_escapes_as_a_regular_expression_in_a_regex_place() {
    let outcome = corrected("search \"\\d+\" \"/srv\"").unwrap();
    assert_eq!(rules(&outcome), ["L24"]);
    assert_eq!(outcome.corrections[0].class, Class::Probable);
    assert_eq!(outcome.canonical, "search /\\d+/ \"/srv\"");
    let at = outcome.corrections[0].at.unwrap();
    assert_eq!((at.line, at.column), (1, 8));
}

#[test]
fn reads_the_text_after_a_match_operator_as_a_regular_expression() {
    let outcome = corrected("find \"/srv\" |> filter name ~ \"\\w+\\.go\"").unwrap();
    assert_eq!(rules(&outcome), ["L24"]);
    assert!(
        outcome.canonical.ends_with("filter name ~ /\\w+\\.go/"),
        "{}",
        outcome.canonical
    );
}

#[test]
fn reports_an_unknown_escape_in_a_text_place_with_the_fixed_program() {
    let error = corrected("write \"/srv/a.txt\" \"a\\d\" mode: append").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Escape);
    assert_eq!(
        error.data().fix,
        ["write \"/srv/a.txt\" r\"a\\d\" mode: append"]
    );
}

#[test]
fn reports_an_unknown_escape_in_a_path_that_is_not_a_windows_path() {
    let error = corrected("list \"/srv/a\\q\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Escape);
    assert_eq!(error.data().fix, ["list r\"/srv/a\\q\""]);
}

#[test]
fn keeps_the_escape_error_when_correction_is_disabled() {
    let mut config = Config::default();
    config.correction.enabled = false;
    let error = corrected_with("search \"\\d+\" \"/srv\"", &config, &linux()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Escape);
}

#[test]
fn reads_a_windows_path_with_control_escapes_as_written() {
    let windows = BindContext::new(Os::Windows);
    let outcome = corrected_with("list \"C:\\temp\\new\"", &Config::default(), &windows).unwrap();
    assert_eq!(rules(&outcome), ["L24", "L19"]);
    assert_eq!(outcome.canonical, "list \"C:/temp/new\"");
}

#[test]
fn reads_a_windows_path_with_unknown_escapes_as_written() {
    let windows = BindContext::new(Os::Windows);
    let outcome = corrected_with("list \"C:\\proj\\data\"", &Config::default(), &windows).unwrap();
    assert_eq!(rules(&outcome), ["L24", "L19"]);
    assert_eq!(outcome.canonical, "list \"C:/proj/data\"");
}

#[test]
fn reads_a_windows_path_as_written_where_the_parameter_is_a_list_of_paths() {
    let windows = BindContext::new(Os::Windows);
    let outcome = corrected_with("read \"C:\\proj\\a.txt\"", &Config::default(), &windows).unwrap();
    assert_eq!(rules(&outcome), ["L24", "L19"]);
    assert_eq!(outcome.canonical, "read \"C:/proj/a.txt\"");

    let two = corrected_with(
        "read \"C:\\proj\\a.txt\" \"C:\\temp\\new.txt\"",
        &Config::default(),
        &windows,
    )
    .unwrap();
    assert_eq!(two.canonical, "read \"C:/proj/a.txt\" \"C:/temp/new.txt\"");

    let error = corrected_with("read \"src\\q.txt\"", &Config::default(), &linux()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Escape);
    assert_eq!(error.data().fix, ["read r\"src\\q.txt\""]);
}

#[test]
fn reads_a_relative_path_with_backslashes_as_written_on_a_windows_host() {
    let windows = BindContext::new(Os::Windows).with_base("C:/proj");
    for (written, canonical) in [
        ("src\\q.txt", "C:/proj/src/q.txt"),
        ("dir\\new.txt", "C:/proj/dir/new.txt"),
        ("sub\\util\\a.txt", "C:/proj/sub/util/a.txt"),
        ("..\\a.txt", "C:/a.txt"),
        ("C:\\users\\me\\util.txt", "C:/users/me/util.txt"),
    ] {
        let program = format!("read \"{written}\"");
        let outcome = corrected_with(&program, &Config::default(), &windows).unwrap();
        assert!(rules(&outcome).contains(&"L24".to_owned()), "{written}");
        assert_eq!(
            outcome.canonical,
            format!("read \"{canonical}\""),
            "{written}"
        );
    }
}

#[test]
fn reads_the_escapes_of_a_text_where_the_parameter_takes_a_text_before_a_path() {
    for context in [BindContext::new(Os::Windows).with_base("C:/proj"), linux()] {
        for program in [
            "net.tcp \"127.0.0.1\" 6379 send: \"PING\\r\\n\" receive: line",
            "run [\"sort\"] stdin: \"b\\na\\n\"",
            "run [\"sort\"] stdin: \"C:\\temp\\new.txt\"",
        ] {
            let outcome = corrected_with(program, &Config::default(), &context).unwrap();
            assert!(
                outcome.corrections.is_empty(),
                "{program}: {:?}",
                rules(&outcome)
            );
        }
        let error = corrected_with(
            "run [\"sort\"] stdin: \"src\\q\"",
            &Config::default(),
            &context,
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::Escape);
    }
}

#[test]
fn keeps_a_doubled_backslash_path_working_on_a_windows_host() {
    let windows = BindContext::new(Os::Windows).with_base("C:/proj");
    let outcome = corrected_with(
        "read \"C:\\\\proj\\\\a.txt\" \"sub\\\\b.txt\"",
        &Config::default(),
        &windows,
    )
    .unwrap();
    assert_eq!(
        outcome.canonical,
        "read \"C:/proj/a.txt\" \"C:/proj/sub/b.txt\""
    );
    assert!(!rules(&outcome).contains(&"L24".to_owned()));
}

#[test]
fn reads_a_windows_path_with_a_u_after_a_backslash() {
    let windows = BindContext::new(Os::Windows);
    let outcome = corrected_with("list \"C:\\users\\me\"", &Config::default(), &windows).unwrap();
    assert_eq!(outcome.canonical, "list \"C:/users/me\"");
    assert!(rules(&outcome).contains(&"L24".to_owned()));
}

#[test]
fn reports_a_u_without_a_brace_in_a_text_place_as_an_unknown_escape() {
    for context in [linux(), BindContext::new(Os::Windows)] {
        let error = corrected_with(
            "write \"/srv/a.txt\" \"a\\u12\" mode: append",
            &Config::default(),
            &context,
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::Escape);
        assert_eq!(
            error.data().fix,
            ["write \"/srv/a.txt\" r\"a\\u12\" mode: append"]
        );
    }
}

#[test]
fn keeps_a_malformed_unicode_escape_an_error_on_every_host() {
    for context in [linux(), BindContext::new(Os::Windows)] {
        let error =
            corrected_with("list \"C:\\x\\u{D800}\"", &Config::default(), &context).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Escape);
    }
}

#[test]
fn keeps_the_escape_error_of_a_path_with_backslashes_on_a_host_that_is_not_windows() {
    let error = corrected("list \"src\\q\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Escape);
    assert_eq!(error.data().fix, ["list r\"src\\q\""]);
}

#[test]
fn reads_a_path_that_starts_with_the_parent_directory_as_a_windows_path() {
    let windows = BindContext::new(Os::Windows).with_base("C:/proj/sub");
    let outcome = corrected_with("read \"..\\a.txt\"", &Config::default(), &windows).unwrap();
    let found = rules(&outcome);
    assert_eq!(found[..2], ["L24", "L19"], "{found:?}");
    assert_eq!(outcome.canonical, "read \"C:/proj/a.txt\"");
}

#[test]
fn offers_the_path_of_a_changing_program_with_escapes_instead_of_applying_it() {
    let windows = BindContext::new(Os::Windows);
    let error = corrected_with(
        "write \"C:\\temp\\new.txt\" \"x\" mode: overwrite",
        &Config::default(),
        &windows,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Ambiguous);
    assert_eq!(
        error.data().candidates[0].program,
        "write \"C:/temp/new.txt\" \"x\" mode: overwrite"
    );
}

#[test]
fn keeps_valid_escapes_and_an_escaped_backslash_as_written() {
    let outcome = corrected("write \"/srv/a.txt\" \"a\\tb\\n\" mode: overwrite").unwrap();
    assert!(outcome.corrections.is_empty());
    let outcome = corrected("search \"a\\\\d\" \"/srv\"").unwrap();
    assert!(outcome.corrections.is_empty());
    let outcome = corrected("list \"/srv/a\\nb\"").unwrap();
    assert!(outcome.corrections.is_empty());
}

#[test]
fn reads_an_unknown_escape_together_with_a_lexical_correction() {
    let outcome = corrected("Search \"\\d+\" /srv/app").unwrap();
    let found = rules(&outcome);
    assert!(found.contains(&"L03".to_owned()), "{found:?}");
    assert!(found.contains(&"L24".to_owned()), "{found:?}");
    assert_eq!(outcome.canonical, "search /\\d+/ \"/srv/app\"");
}

#[test]
fn reads_a_regex_text_of_a_filter_as_the_one_reading_in_a_changing_program() {
    for (written, pattern) in [
        (
            "find \"/srv/app\" |> filter name ~ \"^(a|b)\\d+\\.log$\" |> remove",
            "/^(a|b)\\d+\\.log$/",
        ),
        (
            "find \"/srv/app\" |> filter name !~ \"[a-z]+\\.tmp\" |> remove",
            "/[a-z]+\\.tmp/",
        ),
        (
            "lines \"/srv/a.log\" |> filter text ~ \"^\\s*(#|$)\" |> remove",
            "/^\\s*(#|$)/",
        ),
    ] {
        let outcome = corrected(written).unwrap_or_else(|error| panic!("{written}: {error:?}"));
        assert_eq!(rules(&outcome), ["L24"], "{written}");
        assert!(outcome.corrections[0].alternatives.is_empty(), "{written}");
        assert!(outcome.canonical.contains(pattern), "{}", outcome.canonical);
    }
    let read = corrected("find \"/srv/app\" |> filter name ~ \"\\d+\"").unwrap();
    assert!(read.corrections[0].alternatives.is_empty());
}

#[test]
fn offers_only_programs_that_run_when_a_regex_text_has_a_second_reading() {
    let error = corrected("replace \"\\d+\" \"N\" in: [\"/srv/a.txt\"]").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Ambiguous);
    assert_eq!(error.candidates.len(), 2);
    for candidate in &error.candidates {
        let outcome = corrected(&candidate.program)
            .unwrap_or_else(|error| panic!("{}: {error:?}", candidate.program));
        assert!(outcome.corrections.is_empty(), "{}", candidate.program);
    }
}

#[test]
fn positions_every_correction_in_the_text_as_written() {
    let outcome = corrected("cat /srv/a.log | grep ERROR").unwrap();
    let column = |from: &str| {
        outcome
            .corrections
            .iter()
            .find(|correction| correction.from == from)
            .and_then(|correction| correction.at)
            .map(|at| at.column)
    };
    assert_eq!(column("grep"), Some(18));
    assert_eq!(column("|"), Some(16));
}

#[test]
fn reads_a_long_flag_with_a_value_as_a_named_argument() {
    let outcome = corrected("list \"/srv/app\" --depth=2").unwrap();
    assert_eq!(rules(&outcome), ["L16"]);
    assert_eq!(outcome.canonical, "list \"/srv/app\" depth: 2");
}

#[test]
fn a_synonym_with_arguments_adds_them_unless_the_stage_gives_them() {
    let outcome = corrected("ls \"/srv/app\"").unwrap();
    assert_eq!(outcome.canonical, "list \"/srv/app\" hidden: false");
    assert_eq!(outcome.corrections[0].to, "list \"/srv/app\" hidden: false");
    let given = corrected("ls \"/srv/app\" hidden: true").unwrap();
    assert_eq!(given.canonical, "list \"/srv/app\" hidden: true");
    let plain = corrected("list \"/srv/app\"").unwrap();
    assert!(plain.corrections.is_empty());
}

#[test]
fn drops_a_short_flag_without_a_parameter_in_the_fix() {
    let error = corrected("remove \"/srv/build\" -rf").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
    assert_eq!(error.data().fix, ["remove \"/srv/build\""]);
}

#[test]
fn reads_literals_of_expressions_and_functions_with_the_type_rules() {
    for (written, rule, canonical) in [
        (
            "find \"/srv\" |> filter size > 10 megabytes",
            "T01",
            "filter size > 10mb",
        ),
        (
            "find \"/srv\" |> filter modified > ago(2 days)",
            "T03",
            "ago(2d)",
        ),
        ("list \"/srv\" depth: 2.0", "T05", "depth: 2"),
        ("read \"/srv/a.txt\" lines: 10-20", "T06", "lines: 10..20"),
        ("read \"/srv/a.txt\" lines: 10:20", "T06", "lines: 10..20"),
        ("find \"/srv\" |> assert count: >=40", "T06", "count: 40.."),
        ("find \"/srv\" |> filter name ~ \"test\"", "T07", "~ /test/"),
        (
            "find \"/srv\" |> filter modified > last week",
            "T08",
            "ago(7d)",
        ),
    ] {
        let outcome = corrected(written).unwrap_or_else(|error| panic!("{written}: {error:?}"));
        assert_eq!(rules(&outcome), [rule], "{written}");
        assert!(
            outcome.canonical.contains(canonical),
            "{}",
            outcome.canonical
        );
    }
}

#[test]
fn gives_whole_programs_as_alternatives_of_a_probable_correction() {
    let outcome = corrected("find \"/srv\" |> filter size > 10M").unwrap();
    assert_eq!(
        outcome.corrections[0].alternatives,
        ["find \"/srv\"\n|> filter size > 10mb"]
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl

/// Covers the case: relative paths resolved against `base` are the
/// documented use of `base` and do not exhaust the budget of a change.
#[test]
fn relative_paths_under_base_do_not_count_against_the_budget() {
    let mut context = linux();
    context.base = Some("/srv/app".to_owned());
    let outcome = corrected_with(
        "copy \"a.txt\" \"b.txt\" \"c.txt\" \"d.txt\" \"e.txt\" \"out\"",
        &Config::default(),
        &context,
    )
    .unwrap();
    assert!(
        rules(&outcome).iter().all(|rule| rule == "L23"),
        "{:?}",
        rules(&outcome)
    );
    assert_eq!(rules(&outcome).len(), 6);
}
