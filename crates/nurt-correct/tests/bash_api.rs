// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_api.rs
// Responsibility:   Interface of the bash translation: detection, the POSIX lexer, script mode, assumptions and the translation table as data.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Interface of the bash translation: detection, the POSIX lexer, script
//! mode, assumptions and the translation table as data.

use nurt_contracts::error::ErrorCode;
use nurt_correct::bash::{
    Assumption, BashTable, Mode, Operator, PosixTokenKind, RedirectOp, TranslateContext, detect,
    lex, translate, translate_with, translate_with_table,
};

const BASH_TABLE: &str = include_str!("../tables/bash.toml");
const HABITS_TABLE: &str = include_str!("../tables/habits_bash.toml");

/// Script mode without `base` and without known `let` names.
const SCRIPT: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Script,
};

#[test]
fn detection_separates_habits_from_nurt_programs() {
    assert!(detect("find /a -name \"*.go\""));
    assert!(detect("cd /srv/app && make"));
    assert!(detect("awk '{print $1}' /a"));
    assert!(!detect("find \"/a\" glob: \"*.go\""));
    assert!(!detect("cat /a/b"));
    assert!(detect("make && make install"));
    assert!(!detect("echo 'unterminated"));
}

#[test]
fn lexer_reports_operators_redirections_and_here_documents() {
    let tokens = lex("cat <<'EOF' > /a/f && ls\nx\nEOF\n").expect("valid input");
    let here_doc = tokens.iter().find_map(|token| match &token.kind {
        PosixTokenKind::Redirect(redirect) if redirect.op == RedirectOp::HereDoc => {
            redirect.here_doc.clone()
        }
        _ => None,
    });
    let here_doc = here_doc.expect("a here-document");
    assert_eq!(here_doc.body, "x\n");
    assert!(here_doc.quoted);
    assert!(
        tokens
            .iter()
            .any(|token| token.kind == PosixTokenKind::Operator(Operator::And))
    );
    assert!(lex("echo \"open").is_err());
}

#[test]
fn live_translation_ignores_nurt_programs_and_hides_errors() {
    assert!(translate("remove \"/srv/app/build\"").is_none());
    assert!(translate("usermod -aG docker,wheel deploy").is_none());
    let error = translate_with(
        "usermod -aG docker,wheel deploy",
        &TranslateContext::default(),
    )
    .expect("a bash habit")
    .expect_err("two groups at once have no translation");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn the_correction_of_a_pipe_shows_its_sign_and_not_the_command_again() {
    let translation = translate_with("cat \"/srv/a.txt\" | wc -l", &TranslateContext::default())
        .expect("a bash habit")
        .expect("a translation");
    let shown: Vec<(String, &str, &str)> = translation
        .rules
        .iter()
        .map(|rule| (rule.rule.to_string(), rule.from.as_str(), rule.to.as_str()))
        .collect();
    // The command after the sign is the correction of its own rule; the rule
    // of the pipe names the sign, in the order of the commands.
    assert_eq!(
        shown.iter().map(|rule| rule.0.as_str()).collect::<Vec<_>>(),
        ["B10", "B12", "B24"]
    );
    assert_eq!((shown[1].1, shown[1].2), ("wc -l", "count"));
    assert_eq!((shown[2].1, shown[2].2), ("|", "|>"));
    let pipe = translation.rules[2].at.as_ref().expect("a position");
    assert_eq!((pipe.line, pipe.column, pipe.length), (1, 18, Some(1)));
}

#[test]
fn script_mode_translates_every_statement_and_names_the_stop_rule() {
    let input = "mkdir -p /srv/out\ncp -a /srv/in/a.csv /srv/out/";
    let translation = translate_with(input, &SCRIPT)
        .expect("a script")
        .expect("a translation");
    assert_eq!(
        translation.text(),
        "create \"/srv/out\" type: directory\ncopy \"/srv/in/a.csv\" into: \"/srv/out\""
    );
    assert_eq!(translation.assumptions.len(), 1);
    assert_eq!(translation.assumptions[0].rule, "B22");
}

#[test]
fn script_mode_drops_the_strict_mode_of_the_shell_and_names_the_stop_rule() {
    for strict in [
        "set -e",
        "set -eu",
        "set -euo pipefail",
        "set -e -u -o pipefail",
    ] {
        let input = format!("{strict}\nmkdir -p /srv/out");
        let translation = translate_with(&input, &SCRIPT)
            .expect("a script")
            .expect("a translation");
        assert_eq!(
            translation.text(),
            "create \"/srv/out\" type: directory",
            "{strict}"
        );
        assert!(translation.assumptions.iter().any(|a| a.rule == "B22"));
    }
    for other in ["set -x", "set -o noclobber", "set -eo", "set -e foo", "set"] {
        let input = format!("{other}\nmkdir -p /srv/out");
        let outcome = translate_with(&input, &SCRIPT).expect("a script");
        let text = outcome
            .ok()
            .map(|translation| translation.text().to_owned());
        assert_ne!(
            text.as_deref(),
            Some("create \"/srv/out\" type: directory"),
            "{other}"
        );
    }
}

#[test]
fn script_mode_accepts_a_strict_mode_line_that_stands_alone() {
    for strict in [
        "set -e",
        "set -u",
        "set -o pipefail",
        "set -eu",
        "set -euo pipefail",
        "set -e -u -o pipefail",
    ] {
        let translation = translate_with(strict, &SCRIPT)
            .expect("a script")
            .unwrap_or_else(|error| panic!("{strict}: {error:?}"));
        assert_eq!(translation.text(), "", "{strict}");
        assert!(
            translation.assumptions.iter().any(|a| a.rule == "B22"),
            "{strict}"
        );
    }
    for other in ["set -x", "set -o noclobber", "set -eo", "set -e foo", "set"] {
        let error = translate_with(other, &SCRIPT)
            .expect("a script")
            .expect_err(other);
        assert_eq!(error.code(), ErrorCode::Uncorrectable, "{other}");
    }
}

#[test]
fn a_strict_mode_line_alone_is_no_program_outside_a_script() {
    let outcome = translate_with("set -euo pipefail", &TranslateContext::default());
    assert!(outcome.is_none_or(|result| result.is_err()));
}

#[test]
fn script_mode_keeps_the_directory_of_cd_for_later_lines() {
    let input = "cd /srv/app\nmake\nmake install";
    let translation = translate_with(input, &SCRIPT)
        .expect("a script")
        .expect("a translation");
    assert_eq!(
        translation.text(),
        "run [\"make\"] cwd: \"/srv/app\"\nrun [\"make\", \"install\"] cwd: \"/srv/app\""
    );
}

#[test]
fn script_mode_applies_probable_translations_with_alternatives() {
    let input = "sed -i 's/a+b/c/' /srv/x.txt";
    let translation = translate_with(input, &SCRIPT)
        .expect("a script")
        .expect("a translation");
    assert_eq!(
        translation.text(),
        "replace /^(.*?)(a\\+b)/ \"${1}c\" in: [\"/srv/x.txt\"]"
    );
    assert_eq!(translation.alternatives.len(), 1);
    assert_eq!(translation.rules[0].alternatives.len(), 1);
}

#[test]
fn a_program_runs_where_the_call_runs() {
    let context = TranslateContext {
        base: Some("/srv/app"),
        lets: &[],
        functions: &[],
        mode: Mode::Script,
    };
    let translation = translate_with("go build ./...", &context)
        .expect("a script")
        .expect("a translation");
    assert_eq!(translation.text(), "run [\"go\", \"build\", \"./...\"]");
}

#[test]
fn probable_translations_name_their_assumption() {
    let translation = translate("grep -rl \"oldName(\" /srv/app/src").expect("a translation");
    assert_eq!(
        translation.assumptions,
        vec![Assumption {
            rule: "B15".to_owned(),
            text: "the pattern is read as literal text".to_owned()
        }]
    );
}

#[test]
fn flag_mappings_are_data_of_the_table() {
    let original = "{ flags = [\"-i\", \"--ignore-case\"], args = \"case_sensitive: false\" }";
    assert!(BASH_TABLE.contains(original));
    let changed = BASH_TABLE.replace(
        original,
        "{ flags = [\"-i\", \"--ignore-case\"], args = \"whole_word: true\" }",
    );
    let table = BashTable::parse(&changed, HABITS_TABLE).expect("a valid table");
    let context = TranslateContext::default();
    let input = "grep -i error /srv/a.log";
    let embedded = translate_with(input, &context)
        .expect("a habit")
        .expect("a translation");
    let modified = translate_with_table(input, &context, &table)
        .expect("a habit")
        .expect("a translation");
    assert_eq!(
        embedded.text(),
        "search /error/ \"/srv/a.log\" case_sensitive: false"
    );
    assert_eq!(
        modified.text(),
        "search /error/ \"/srv/a.log\" whole_word: true"
    );
}

#[test]
fn habit_words_are_data_of_the_table() {
    let habits = HABITS_TABLE.replacen("\"sleep\", ", "", 1);
    let table = BashTable::parse(BASH_TABLE, &habits).expect("a valid table");
    let context = TranslateContext::default();
    assert!(translate_with_table("sleep 10 &", &context, &table).is_none());
    assert!(translate_with("sleep 10 &", &context).is_some());
}

#[test]
fn invalid_tables_are_rejected() {
    assert!(
        BashTable::parse(
            "format = \"other\"\ntable = \"bash\"\nsummary = \"s\"\n",
            HABITS_TABLE
        )
        .is_err()
    );
    let unknown = format!("unknown_key = 1\n{BASH_TABLE}");
    assert!(BashTable::parse(&unknown, HABITS_TABLE).is_err());
}

/// The reaction of a live translation without `base` and `let` names: the
/// canonical text, the error code, or `unchanged` for a Nurt program.
fn live_reaction(input: &str) -> String {
    match translate_with(input, &TranslateContext::default()) {
        None => "unchanged".to_owned(),
        Some(Ok(translation)) => translation.text(),
        Some(Err(error)) => error.code().as_str().to_owned(),
    }
}

fn assert_reactions(cases: &[(&str, &str)]) -> bool {
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|(input, expected)| {
            let actual = live_reaction(input);
            (actual != *expected)
                .then(|| format!("{input:?}\n  expected {expected:?}\n  actual   {actual:?}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} failing cases:\n{}",
        failures.len(),
        failures.join("\n")
    );
    true
}

#[test]
fn redirections_without_an_equivalent_are_uncorrectable() {
    assert!(assert_reactions(&[
        ("ls -l /srv >&2", "E_UNCORRECTABLE"),
        ("ls -l /srv 3> /srv/out.txt", "E_UNCORRECTABLE"),
        ("ls /srv | wc -l < /srv/a.txt", "E_UNCORRECTABLE"),
        ("rm -f /srv/a > /srv/log.txt", "E_UNCORRECTABLE"),
        ("wc -l <<EOF\nx\nEOF\n", "E_UNCORRECTABLE"),
        ("ls -l /srv &> /dev/null", "E_UNCORRECTABLE"),
    ]));
}

#[test]
fn redirections_with_an_equivalent_are_translated() {
    assert!(assert_reactions(&[
        ("wc -l < /srv/a.txt", "lines \"/srv/a.txt\"\n|> count"),
        (
            "ls -l /srv &> /srv/out.txt",
            "write \"/srv/out.txt\" from: (list \"/srv\" hidden: false |> select [mode, owner, group, size, modified, name]) mode: overwrite",
        ),
    ]));
}

#[test]
fn a_byte_order_mark_is_not_part_of_the_first_word() {
    assert_reactions(&[
        ("\u{feff}rm -f /srv/a.txt", "remove \"/srv/a.txt\""),
        (
            "\u{feff}ls -l /srv",
            "list \"/srv\" hidden: false\n|> select [mode, owner, group, size, modified, name]",
        ),
    ]);
    assert!(detect("\u{feff}rm -f /srv/a.txt"));
}

#[test]
fn a_long_listing_selects_the_mode_the_owner_and_the_group() {
    assert!(assert_reactions(&[
        (
            "ls -la /srv",
            "list \"/srv\"\n|> select [mode, owner, group, size, modified, name]",
        ),
        (
            "ls -l /srv",
            "list \"/srv\" hidden: false\n|> select [mode, owner, group, size, modified, name]",
        ),
        ("ls -a /srv", "list \"/srv\""),
    ]));
}

#[test]
fn a_pipe_that_carries_standard_error_is_uncorrectable() {
    assert!(assert_reactions(&[(
        "ls -l /srv |& wc -l",
        "E_UNCORRECTABLE"
    )]));
}
#[test]
fn flags_and_operands_outside_the_entry_are_uncorrectable() {
    assert!(assert_reactions(&[
        ("rm -f", "E_UNCORRECTABLE"),
        ("head -n", "E_UNCORRECTABLE"),
        ("ls --frobnicate /srv", "E_UNCORRECTABLE"),
        ("cat /srv/a | mkdir -p", "E_UNCORRECTABLE"),
        ("rm /srv/**.tmp", "E_UNCORRECTABLE"),
        ("rm *.tmp", "E_PATH_RELATIVE"),
        ("tail -n +5 /srv/a.txt", "E_UNCORRECTABLE"),
        ("tail -n 5 /srv/a.txt", "read \"/srv/a.txt\" last: 5"),
        (
            "rm -f /srv/{a,b}.tmp",
            "remove \"/srv/a.tmp\" \"/srv/b.tmp\"",
        ),
        (
            "rm -f /srv/a{1..3}.tmp",
            "remove \"/srv/a1.tmp\" \"/srv/a2.tmp\" \"/srv/a3.tmp\"",
        ),
        ("rm -f '/srv/{a,b}.tmp'", "remove \"/srv/{a,b}.tmp\""),
        ("curl -H 'X' https://a.example.com/x", "E_UNCORRECTABLE"),
        ("service nginx > /dev/null", "E_UNCORRECTABLE"),
        ("service nginx frobnicate > /dev/null", "E_UNCORRECTABLE"),
        ("git -C", "E_UNCORRECTABLE"),
        ("git -C /srv/app commit -m \"$MSG\"", "E_UNCORRECTABLE"),
    ]));
}

#[test]
fn long_flags_name_parameters_of_the_target_command() {
    assert!(assert_reactions(&[
        ("rm -f -- /srv/-a", "remove \"/srv/-a\""),
        (
            "head --lines=5 /srv/a.txt",
            "read \"/srv/a.txt\" lines: ..5",
        ),
        ("ls --depth=2 /srv", "list \"/srv\" hidden: false depth: 2"),
        ("ls --hidden=true /srv", "list \"/srv\" hidden: true"),
        (
            "ls --type=file /srv",
            "list \"/srv\" hidden: false type: file",
        ),
        (
            "ls --sort='a b' /srv",
            "list \"/srv\" hidden: false sort: \"a b\"",
        ),
        ("ls --hidden /srv", "list \"/srv\" hidden: true"),
        ("ls --dep /srv", "E_UNCORRECTABLE"),
        ("ls --depth /srv", "E_UNCORRECTABLE"),
    ]));
}

#[test]
fn patterns_archives_and_git_programs_are_translated() {
    assert!(assert_reactions(&[
        (
            "rm /*.tmp",
            "find \"/\" glob: \"*.tmp\" depth: 1 hidden: false\n|> remove on_missing: error",
        ),
        (
            "rm /srv/'a*'*.tmp",
            "find \"/srv\" glob: \"a[*]*.tmp\" depth: 1 hidden: false\n|> remove on_missing: error",
        ),
        (
            "zip -r /srv/a.zip /srv/x",
            "find \"/srv/x\" type: any\n|> archive.create \"/srv/a.zip\" format: zip base: \"/\"",
        ),
        (
            "git -C /srv/app frobnicate --x",
            "run [\"git\", \"frobnicate\", \"--x\"] cwd: \"/srv/app\"",
        ),
    ]));
}

#[test]
fn text_without_a_file_is_evaluated_and_unsupported_formats_are_uncorrectable() {
    assert!(assert_reactions(&[
        ("echo -n hello", "evaluate \"hello\""),
        ("printf > /srv/a.txt", "E_UNCORRECTABLE"),
        ("printf '%d' 5 > /srv/a.txt", "E_UNCORRECTABLE"),
        ("printf 'a' b > /srv/a.txt", "E_UNCORRECTABLE"),
    ]));
}

#[test]
fn du_without_summary_lists_the_sizes_of_the_subdirectories() {
    let text = |input: &str| {
        translate_with(input, &SCRIPT)
            .expect("a bash habit")
            .expect("a translation")
            .text()
    };
    assert_eq!(
        text("du -h /srv/app"),
        "list \"/srv/app\" depth: 1 type: directory view: sizes"
    );
    assert_eq!(
        text("du /srv/app"),
        "list \"/srv/app\" depth: 1 type: directory view: sizes"
    );
    assert_eq!(
        text("du -sh /srv/app"),
        "find \"/srv/app\"\n|> summarize size"
    );
}

#[test]
fn df_with_a_path_is_disks_of_that_path() {
    let text = |input: &str| {
        translate_with(input, &SCRIPT)
            .expect("a bash habit")
            .expect("a translation")
            .text()
    };
    assert_eq!(text("df -h"), "disks");
    assert_eq!(text("df -h /home/user"), "disks \"/home/user\"");
    assert_eq!(text("df /srv/app"), "disks \"/srv/app\"");
}

#[test]
fn command_substitutions_assigned_to_a_name_become_results() {
    let text = |input: &str| {
        translate_with(input, &SCRIPT)
            .expect("a bash habit")
            .expect("a translation")
            .text()
    };
    assert_eq!(
        text("FILES=$(find /srv/app -name \"*.go\")"),
        "let files = find \"/srv/app\" glob: \"**/*.go\" type: any"
    );
    assert_eq!(text("NOW=$(date)"), "let now = evaluate now()");
    assert_eq!(
        text("FILES=$(find /srv/app -name \"*.go\")\nwc -l $FILES"),
        "let files = find \"/srv/app\" glob: \"**/*.go\" type: any\nlines @files\n|> count"
    );
    for input in [
        "X=$(rm /a)",
        "X=$(date) Y=$(date)",
        "Bad-Name=$(date)",
        "X=$(date)\nX=$(date)",
    ] {
        assert!(
            matches!(translate_with(input, &SCRIPT), Some(Err(_))),
            "{input}"
        );
    }
}

#[test]
fn text_without_a_file_is_the_value_of_evaluate() {
    let text = |input: &str| {
        translate_with(input, &SCRIPT)
            .expect("a bash habit")
            .expect("a translation")
            .text()
    };
    assert_eq!(text("echo \"hello\""), "evaluate \"hello\"");
    assert_eq!(text("printf \"%s\\n\" \"hello\""), "evaluate \"hello\"");
    assert_eq!(text("echo -n abc"), "evaluate \"abc\"");
}

#[test]
fn text_written_to_a_file_keeps_its_bytes() {
    assert!(assert_reactions(&[
        (
            "echo -E 'a\\tb' > /srv/f.txt",
            "write \"/srv/f.txt\" r\"a\\tb\n\" mode: overwrite",
        ),
        (
            "printf '100%%\\n' > /srv/a.txt",
            "write \"/srv/a.txt\" \"100%\\n\" mode: overwrite",
        ),
    ]));
}

#[test]
fn the_type_tests_compare_with_the_name_of_the_type_as_text() {
    assert!(assert_reactions(&[
        (
            "test -f /srv/a",
            "info \"/srv/a\"\n|> assert all: type == \"file\"",
        ),
        (
            "[ -d /srv/a ]",
            "info \"/srv/a\"\n|> assert all: type == \"directory\"",
        ),
        (
            "[ -L /srv/a ]",
            "info \"/srv/a\"\n|> assert all: type == \"link\"",
        ),
    ]));
}

#[test]
fn tests_outside_the_table_are_uncorrectable() {
    assert!(assert_reactions(&[
        ("[ -f /srv/a", "E_UNCORRECTABLE"),
        ("[ -f ]", "E_UNCORRECTABLE"),
        ("[ -q /srv/a ]", "E_UNCORRECTABLE"),
        ("[ -d /srv/a ] && make", "E_UNCORRECTABLE"),
        (
            "[ ! -f /srv/a ]",
            "info \"/srv/a\"\n|> assert all: not type == \"file\"",
        ),
    ]));
}

#[test]
fn substitutions_of_several_or_changing_commands_are_uncorrectable() {
    assert!(assert_reactions(&[
        ("cat $(ls /srv; ls /tmp)", "E_UNCORRECTABLE"),
        ("cat $(ls /srv && ls /tmp)", "E_UNCORRECTABLE"),
        ("cat $(rm -f /srv/a)", "E_UNCORRECTABLE"),
    ]));
}

#[test]
fn entries_reach_commands_through_xargs_tee_and_at() {
    assert!(assert_reactions(&[
        ("find /srv -name '*.tmp' | xargs -n 1 rm", "E_AMBIGUOUS"),
        ("find /srv -name '*.tmp' | xargs mv", "E_UNCORRECTABLE"),
        ("cat /srv/a.txt | xargs rm -f", "E_UNCORRECTABLE"),
        ("find /srv -name '*.tmp' | xargs", "E_UNCORRECTABLE"),
        ("find /srv -name '*.go' | xargs wc -l", "E_AMBIGUOUS"),
        ("find /srv -name '*.go' | xargs gofmt -l", "E_AMBIGUOUS"),
        (
            "cd /srv && find /srv -name '*.go' | xargs gofmt -l",
            "E_AMBIGUOUS",
        ),
        ("ls -l /srv | tee -x /srv/out.txt", "E_UNCORRECTABLE"),
        ("ls -l /srv | tee /srv/a /srv/b", "E_UNCORRECTABLE"),
        ("at 10:00 rm -f /srv/a", "E_UNCORRECTABLE"),
        ("at 2026-12-01T10:00 > /dev/null", "E_UNCORRECTABLE"),
    ]));
}

#[test]
fn sed_scripts_outside_the_interpreter_are_uncorrectable() {
    assert!(assert_reactions(&[
        ("ls /srv | sed -n 1p", "E_UNCORRECTABLE"),
        ("sed -i", "E_UNCORRECTABLE"),
        ("sed -i 's/a/b/'", "E_UNCORRECTABLE"),
        ("sed -i \"$X\" /srv/f", "E_UNCORRECTABLE"),
        ("sed -i 's/a/b/w' /srv/f", "E_UNCORRECTABLE"),
        ("sed -E -i 's/a(/b/' /srv/f", "E_UNCORRECTABLE"),
        ("sed -n 1p /srv/a /srv/b", "E_UNCORRECTABLE"),
        ("sed '1p' /srv/a", "E_UNCORRECTABLE"),
    ]));
}

#[test]
fn sed_scripts_with_flags_and_addresses_are_translated() {
    assert!(assert_reactions(&[
        ("sed -n 5p /srv/a", "read \"/srv/a\" lines: 5"),
        ("sed -i '/a(/d' /srv/f", "E_AMBIGUOUS"),
        (
            "sed -i 's/a/b/gI' /srv/f",
            "replace /a/ \"b\" in: [\"/srv/f\"] case_sensitive: false",
        ),
        (
            "sed -E -i 's/a+/b/' /srv/f",
            "replace /^(.*?)(a+)/ \"${1}b\" in: [\"/srv/f\"]",
        ),
        (
            "sed -i -e 's/a/b/' /srv/f",
            "replace /^(.*?)(a)/ \"${1}b\" in: [\"/srv/f\"]",
        ),
    ]));
}

#[test]
fn find_predicates_outside_the_table_are_uncorrectable() {
    assert!(assert_reactions(&[
        ("ls /srv | find /srv -type f", "E_UNCORRECTABLE"),
        ("find /srv /tmp -name '*.go'", "E_UNCORRECTABLE"),
        ("find /srv -name", "E_UNCORRECTABLE"),
        ("find /srv -exec rm {}", "E_UNCORRECTABLE"),
        ("find /srv -exec rm \\;", "E_UNCORRECTABLE"),
        ("find /srv -exec cp {} /backup \\;", "E_UNCORRECTABLE"),
        ("find /srv -name 'a/b'", "E_UNCORRECTABLE"),
        ("find /srv -type q", "E_UNCORRECTABLE"),
        (
            "find /srv -mmin -5",
            "find \"/srv\" type: any\n|> filter modified > ago(5m)",
        ),
    ]));
}

#[test]
fn grep_patterns_and_operands_follow_the_dialect() {
    assert!(assert_reactions(&[
        ("grep -E 'a(' /srv/a", "E_UNCORRECTABLE"),
        ("ls /srv | grep -i a /srv/b", "E_UNCORRECTABLE"),
        ("grep -i a", "E_UNCORRECTABLE"),
        ("grep -i", "E_UNCORRECTABLE"),
        ("grep -e a -e b /srv/a", "E_UNCORRECTABLE"),
        ("grep -r foo", "E_PATH_RELATIVE"),
        (
            "grep -r --include '*.go' foo /srv",
            "search /foo/ \"/srv\" glob: \"**/*.go\"",
        ),
        ("grep -e foo /srv/a", "search /foo/ \"/srv/a\""),
        ("grep -P '\\d+' /srv/a", "search /\\d+/ \"/srv/a\""),
    ]));
}

#[test]
fn export_alone_sets_the_environment_of_the_session() {
    assert!(assert_reactions(&[
        ("export FOO=bar", "session env: {\"FOO\": \"bar\"}"),
        (
            "export A=1 B=two",
            "session env: {\"A\": \"1\", \"B\": \"two\"}",
        ),
    ]));
}

#[test]
fn double_dash_ends_the_options_of_file_commands() {
    assert!(assert_reactions(&[
        ("rm -- /srv/a", "remove \"/srv/a\" on_missing: error"),
        ("rm -f -- /srv/-a", "remove \"/srv/-a\""),
        (
            "mkdir -- /srv/-d",
            "create \"/srv/-d\" type: directory parents: false",
        ),
        (
            "touch -- /srv/-t",
            "create \"/srv/-t\" type: file on_exists: touch",
        ),
        ("cat -- /srv/-c", "read \"/srv/-c\""),
        (
            "cp -- /srv/a /srv/b",
            "copy \"/srv/a\" to: \"/srv/b\" preserve: false",
        ),
        ("mv -- /srv/a /srv/b", "move \"/srv/a\" to: \"/srv/b\""),
    ]));
}

#[test]
fn read_loops_become_each_over_lines() {
    let text = |input: &str| {
        translate_with(input, &SCRIPT)
            .expect("a bash habit")
            .expect("a translation")
            .text()
    };
    assert_eq!(
        text("while read line; do gzip \"$line\"; done < /srv/a.txt"),
        "each (lines \"/srv/a.txt\") as line {\n    compress @line.text keep: false\n}"
    );
    assert_eq!(
        text("while IFS= read -r l; do rm -f \"$l\"; done < /srv/a.txt"),
        "each (lines \"/srv/a.txt\") as l {\n    remove @l.text\n}"
    );
    assert_eq!(
        text("cat /srv/a.txt | while read x; do rm -f \"$x\"; done"),
        "each (lines \"/srv/a.txt\") as x {\n    remove @x.text\n}"
    );
    for input in [
        "while read line; do gzip \"$line\"; done",
        "ps aux | while read x; do gzip \"$x\"; done",
    ] {
        let error = translate_with(input, &SCRIPT)
            .expect("a bash habit")
            .expect_err("no translation");
        assert!(
            error.message.contains("each (lines"),
            "{input}: {}",
            error.message
        );
    }
}

#[test]
fn a_substitution_inside_text_names_the_let_form() {
    assert_reactions(&[("echo \"version: $(cat /srv/VERSION)\"", "E_UNCORRECTABLE")]);
    let error = translate_with("echo \"version: $(cat /srv/VERSION)\"", &SCRIPT)
        .expect("a bash habit")
        .expect_err("no translation");
    assert!(error.message.contains("let name"), "{}", error.message);
}

#[test]
fn following_a_file_names_the_job_form() {
    for input in [
        "tail -f /srv/a.log",
        "tail -n 5 -F /srv/a.log",
        "tail --follow /srv/a.log",
    ] {
        let error = translate_with(input, &SCRIPT)
            .expect("a bash habit")
            .expect_err("no translation");
        assert!(
            error.message.contains("background: true") && error.message.contains("jobs"),
            "{input}: {}",
            error.message
        );
    }
}

#[test]
fn grep_after_curl_filters_the_page() {
    assert!(assert_reactions(&[
        (
            "curl https://example.com/a | grep foo",
            "http.request \"https://example.com/a\" follow_redirects: false find: /foo/ find_context: 0",
        ),
        (
            "curl -s https://example.com/a | grep -i foo",
            "http.request \"https://example.com/a\" follow_redirects: false find: /foo/i find_context: 0",
        ),
    ]));
}

#[test]
fn shell_constructs_without_an_equivalent_are_uncorrectable() {
    assert!(assert_reactions(&[
        ("export FOO && make", "E_UNCORRECTABLE"),
        ("! grep -q a /srv/a", "unchanged"),
        (
            "cd /srv/app && for f in *; do echo $f; done",
            "E_UNCORRECTABLE",
        ),
        ("env A=1 > /dev/null", "E_UNCORRECTABLE"),
        ("head -n x /srv/a", "E_UNCORRECTABLE"),
        ("timeout 5x make", "E_UNCORRECTABLE"),
    ]));
}

#[test]
fn the_shared_loader_reads_the_bash_tables() {
    let tables = nurt_correct::tables::load_embedded().expect("valid tables");
    let bash = tables.table("bash").expect("the bash table");
    assert_eq!(
        bash.entries().len(),
        BASH_TABLE.matches("[[entry]]").count()
    );
    assert!(
        bash.entries()
            .iter()
            .all(|entry| entry.rule.to_string().starts_with('B'))
    );
    assert!(tables.habits().any(|word| word == "rm"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
